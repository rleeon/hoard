//! The IPC server: handshake, request dispatch and event push.
//!
//! One task per connection, and two halves inside it: the request reader and a
//! single writer fed by a channel. **Everything** going out through one writer is
//! what stops a response and a journal push from interleaving mid-frame.
//!
//! ## What happens when a connection dies (or panics)
//!
//! **That** connection dies and nothing else. The accept loop runs under
//! `supervisor::supervise` (D.12's rule: anything outliving a request runs
//! supervised), and the daemon's panic hook sends any panic to the log, so a
//! connection that dies leaves a trace. *Each connection* is not supervised because
//! restarting the body of a connection whose socket no longer exists means nothing:
//! the client reconnects and, thanks to the journal's cursor, recovers what it
//! missed with no gaps.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result};
use hoard_agent::session::LendError;
use hoard_core::ipc::{
    BackupAllTarget, ClientFrame, DaemonStatus, Hello, IgnoredEntry, IpcError, JournalEntry,
    NotificationSwitches, Payload, Rejected, Reply, Request, ScanNote, ServerFrame, SyncPrefChange,
    SyncPrefs, Welcome, CAP_DETECTION, CAP_NOTICES, CAP_NOTICE_LOG, PROTOCOL_VERSION,
};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{broadcast, mpsc};

use crate::codec::{read_frame, write_frame};
use crate::engine::{self, Engine};
use crate::hold::RestoreHold;
use crate::journal::EventLog;
use crate::notify::{Claim, Delivery, Kind, Notifier, Way};
use crate::transport::Listener;

/// Outbound frames queued per connection. A client that does not read gets cut off
/// when it fills up, rather than growing the daemon's memory.
const OUTBOX: usize = 512;

/// Farewells queued. Only one is ever sent in the process's life; the channel
/// exists to hand it to the live connections, not to accumulate.
const FAREWELL_CHANNEL: usize = 1;

/// The shared state every connection sees.
pub struct Daemon {
    pub version: String,
    pub pid: u32,
    /// This run's identity: the journal's `seq` values are only comparable within
    /// the same epoch.
    pub epoch: String,
    pub started: Instant,
    pub log: Arc<EventLog>,
    pub engine: Engine,
    /// Se dispara con `Request::Shutdown`; `main` lo espera.
    shutdown: tokio::sync::Notify,
    /// Hands the farewell to the live connections when the shutdown is deliberate.
    /// Every connection has a task waiting here that puts the
    /// [`ServerFrame::Goodbye`] into its outbound queue.
    farewell: broadcast::Sender<String>,
    /// The reason, once it has been said. The channel only reaches whoever was
    /// already connected; this reaches **whoever arrives afterwards**, during the
    /// time we take to shut down (the engine sends its last beat over the network, so
    /// it is not instant). Without it, a client connecting in that window would get a
    /// normal greeting, take the earlier farewell as spent and relaunch the service
    /// when it lost the socket: the whole bug all over again.
    said: std::sync::OnceLock<String>,
    /// The automatic update. The daemon does not drive it (that is
    /// [`crate::updater::watch`]), it only shows it and passes on what the clients
    /// ask for.
    pub updater: crate::updater::Updater,
    /// Detection, automatic mode and the catalogue (Slice 8).
    pub detect: Arc<crate::detect::Detect>,
    /// Every notification, and the switches that govern them.
    pub notifier: Arc<Notifier>,
    /// Serialises read-modify-write updates to `prefs.json` across IPC clients.
    prefs_lock: tokio::sync::Mutex<()>,
}

impl Daemon {
    pub fn new(log: Arc<EventLog>, engine: Engine) -> Self {
        Self {
            version: env!("CARGO_PKG_VERSION").to_string(),
            pid: std::process::id(),
            epoch: uuid::Uuid::new_v4().to_string(),
            started: Instant::now(),
            log,
            engine,
            shutdown: tokio::sync::Notify::new(),
            farewell: broadcast::channel(FAREWELL_CHANNEL).0,
            said: std::sync::OnceLock::new(),
            updater: crate::updater::Updater::new(),
            detect: Arc::new(crate::detect::Detect::new()),
            notifier: Arc::new(Notifier::for_this_platform()),
            prefs_lock: tokio::sync::Mutex::new(()),
        }
    }

    pub fn with_notifier(mut self, notifier: Arc<Notifier>) -> Self {
        self.notifier = notifier;
        self
    }

    /// Espera la orden de apagado.
    pub async fn wait_for_shutdown(&self) {
        self.shutdown.notified().await;
    }

    /// Say goodbye to every attached client: **this is a deliberate shutdown**.
    ///
    /// It is sent before the engine is touched, and the caller gives the socket a
    /// moment for it to get out (see `run`). A daemon that really dies never comes
    /// through here, and that is exactly the distinction the client needs in order to
    /// decide whether to relaunch it (ADR 0021 D.17, Slice 4d).
    pub fn say_goodbye(&self, reason: &str) {
        let _ = self.said.set(reason.to_string());
        let listeners = self.farewell.send(reason.to_string()).unwrap_or(0);
        tracing::info!(reason, listeners, "hoardd: saying goodbye to its clients");
    }

    /// The farewell's reason, once said. The handshake consults it: whoever arrives
    /// after the goodbye is answered with the goodbye, not with a greeting that will
    /// be a lie a second later.
    fn farewell_said(&self) -> Option<&str> {
        self.said.get().map(String::as_str)
    }

    fn welcome(&self) -> Welcome {
        Welcome {
            protocol: PROTOCOL_VERSION,
            daemon_version: self.version.clone(),
            pid: self.pid,
            epoch: self.epoch.clone(),
            cursor: self.log.cursor(),
            caps: [CAP_DETECTION, CAP_NOTICES, CAP_NOTICE_LOG]
                .map(String::from)
                .to_vec(),
        }
    }

    async fn status(&self) -> DaemonStatus {
        let mut engine_status = self.engine.status();
        // The slots are the engine's live truth, so they are asked for rather than
        // served from a stored counter that may have fallen behind.
        let slots = engine::slot_status(&self.engine).await;
        if engine_status.running {
            engine_status.watched = slots.len();
        }
        DaemonStatus {
            daemon_version: self.version.clone(),
            protocol: PROTOCOL_VERSION,
            pid: self.pid,
            epoch: self.epoch.clone(),
            uptime_secs: self.started.elapsed().as_secs(),
            cursor: self.log.cursor(),
            // Settled when the service starts, and it does not change while it runs.
            notifications: self.notifier.reaches_the_os(),
            engine: engine_status,
            slots,
        }
    }

    /// Stores the session a client has just minted. **The only write of the token
    /// pair in the whole system**, along with the refresher's.
    ///
    /// It goes to `spawn_blocking` because the keyring is synchronous: even bounded
    /// (`KEYRING_TIMEOUT`), it blocks the thread while it waits, and that thread here
    /// is an IPC connection's, so a slow keyring would leave that client's other
    /// requests waiting too (D.19).
    async fn adopt_session(&self, session: hoard_core::ipc::AdoptedSession) -> Result<()> {
        let tokens = hoard_agent::cloud_auth::Tokens {
            access: session.access_token,
            refresh: session.refresh_token,
        };
        let server_url = session.server_url;
        tokio::task::spawn_blocking(move || {
            hoard_agent::cloud_auth::store_tokens(&tokens, &server_url)
        })
        .await
        .context("storing the Cloud session")?
    }

    /// Forgets the Cloud session. `spawn_blocking` for the same reason as
    /// [`Daemon::adopt_session`].
    ///
    /// And holds whatever self-hosted session is stored, so the restart that
    /// follows does not quietly start syncing with it: the user picks on the
    /// sign-in screen (`credentials::hold_selfhosted`).
    async fn forget_session(&self) -> Result<()> {
        tokio::task::spawn_blocking(|| {
            hoard_agent::cloud_auth::clear_session()?;
            if let Err(e) = hoard_agent::credentials::hold_selfhosted() {
                tracing::warn!(error = %format!("{e:#}"), "hoardd: couldn't hold the self-hosted session");
            }
            Ok(())
        })
        .await
        .context("clearing the Cloud session")?
    }

    /// Stores the self-hosted session a client has just validated. The twin of
    /// [`Daemon::adopt_session`], and `spawn_blocking` for the same reason.
    async fn adopt_server_session(&self, session: hoard_core::ipc::ServerSession) -> Result<()> {
        let creds = hoard_agent::Credentials {
            url: session.server_url,
            token: session.token,
            user: session.user.map(|u| hoard_agent::UserSection {
                user_id: u.user_id,
                username: u.username,
                is_admin: u.is_admin,
            }),
        };
        tokio::task::spawn_blocking(move || hoard_agent::credentials::save(&creds))
            .await
            .context("storing the self-hosted session")??;
        release_hold();
        Ok(())
    }

    /// Forgets the self-hosted session.
    async fn forget_server_session(&self) -> Result<()> {
        tokio::task::spawn_blocking(hoard_agent::credentials::clear)
            .await
            .context("clearing the self-hosted session")?
    }

    /// Lends the self-hosted session. It rotates nothing (a `hoard_v1_` token is
    /// static), so it is only a read of the store, but a read **here**, which is
    /// where nothing has to be authorised.
    async fn lend_server_session(&self) -> Result<Option<hoard_core::ipc::ServerSession>> {
        tokio::task::spawn_blocking(hoard_agent::session::lend_server_session)
            .await
            .context("reading the self-hosted session")?
    }

    /// Dispatches everything except `Subscribe` (which needs the connection) and
    /// `Shutdown` (which triggers it). Every engine command is a send to the
    /// `AgentHandle`: what happens next arrives through the journal, not through the
    /// response.
    async fn dispatch(&self, request: Request) -> Reply {
        match request {
            Request::Ping => Reply::Ok(Payload::Pong {
                daemon_version: self.version.clone(),
                pid: self.pid,
            }),
            Request::Status => Reply::Ok(Payload::Status(self.status().await)),
            Request::Reload => match engine::reload(&self.engine).await {
                Ok(_) => Reply::Ok(Payload::Ack),
                Err(err) => self.engine_error(err),
            },
            Request::SetProbeCandidates { dirs } => {
                let dirs: Vec<std::path::PathBuf> =
                    dirs.into_iter().map(std::path::PathBuf::from).collect();
                self.with_engine(|h| async move { h.set_probe_candidates(dirs).await })
                    .await
            }
            // This does not go through `with_engine` either, and that is
            // load-bearing: the token's rotator belongs to **the daemon**, not to the
            // engine. An engine down for want of a session or over a network bump must
            // not leave the desktop unable to talk to the cloud, still less push it
            // into rotating on its own, which is exactly what this design kills.
            Request::CloudToken { rejected } => {
                match hoard_agent::session::lend_token(rejected.as_deref()).await {
                    Ok(token) => {
                        if token.rotated {
                            tracing::info!("hoardd: rotated the Cloud token for a client");
                        }
                        // Lending it meant reading it, and reading it is exactly
                        // what a engine down on a session fault couldn't do. Tell
                        // it, instead of letting it sleep out a five-minute
                        // backoff next to a session that now works.
                        self.engine.wake_if_a_session_would_help();
                        Reply::Ok(Payload::CloudToken(token))
                    }
                    Err(LendError::Gone(reason)) => {
                        tracing::warn!(reason = %reason, "hoardd: no Cloud token to lend");
                        Reply::Error(IpcError::CloudSessionExpired { reason })
                    }
                    Err(LendError::Transient(err)) => {
                        let message = format!("{err:#}");
                        tracing::warn!(error = %message, "hoardd: couldn't lend a Cloud token");
                        Reply::Error(IpcError::Internal { message })
                    }
                }
            }
            // Not through `with_engine` either, and for the same reason as
            // `CloudToken`: storing the session belongs to the daemon, not to the
            // engine. More than that: the engine is down *precisely* because there was
            // no session, and this is what fixes it.
            Request::AdoptSession { session } => {
                match self.adopt_session(session).await {
                    Ok(()) => {
                        tracing::info!("hoardd: adopted a Cloud session handed over by a client");
                        // Learning a new session is a session change: whatever engine
                        // there was is talking to the previous one.
                        self.engine
                            .request_restart("a client handed us a new Cloud session");
                        Reply::Ok(Payload::Ack)
                    }
                    Err(err) => {
                        let message = format!("{err:#}");
                        tracing::warn!(error = %message, "hoardd: couldn't store the Cloud session a client handed over");
                        Reply::Error(IpcError::Internal { message })
                    }
                }
            }
            Request::AdoptServerSession { session } => {
                match self.adopt_server_session(session).await {
                    Ok(()) => {
                        tracing::info!(
                            "hoardd: adopted a self-hosted session handed over by a client"
                        );
                        self.engine
                            .request_restart("a client handed us a new self-hosted session");
                        Reply::Ok(Payload::Ack)
                    }
                    Err(err) => {
                        let message = format!("{err:#}");
                        tracing::warn!(error = %message, "hoardd: couldn't store the self-hosted session a client handed over");
                        Reply::Error(IpcError::Internal { message })
                    }
                }
            }
            Request::ForgetServerSession => match self.forget_server_session().await {
                Ok(()) => {
                    tracing::info!("hoardd: forgot the self-hosted session at a client's request");
                    self.engine
                        .request_restart_if_signed_out(false, "a client signed out of its server");
                    Reply::Ok(Payload::Ack)
                }
                Err(err) => {
                    let message = format!("{err:#}");
                    tracing::warn!(error = %message, "hoardd: couldn't clear the self-hosted session");
                    Reply::Error(IpcError::Internal { message })
                }
            },
            // Like `CloudToken`: it belongs to the daemon, not to the engine. An
            // engine that is down must not leave the app unable to talk to its own
            // server.
            Request::ServerToken => match self.lend_server_session().await {
                Ok(Some(session)) => Reply::Ok(Payload::ServerSession(session)),
                Ok(None) => Reply::Error(IpcError::NoServerSession {
                    reason: "sign in to your server from the app, or run `hoard login --token`"
                        .to_string(),
                }),
                Err(err) => {
                    let message = format!("{err:#}");
                    tracing::warn!(error = %message, "hoardd: couldn't lend the self-hosted session");
                    Reply::Error(IpcError::Internal { message })
                }
            },
            Request::ForgetSession => match self.forget_session().await {
                Ok(()) => {
                    tracing::info!("hoardd: forgot the Cloud session at a client's request");
                    self.engine
                        .request_restart_if_signed_out(true, "a client signed out of Cloud");
                    Reply::Ok(Payload::Ack)
                }
                Err(err) => {
                    let message = format!("{err:#}");
                    tracing::warn!(error = %message, "hoardd: couldn't clear the Cloud session");
                    Reply::Error(IpcError::Internal { message })
                }
            },
            // Not through `with_engine`: restarting a downed engine is precisely
            // what can bring it back (the keeper resolves the session again), so an
            // `EngineDown` here would be answering "I cannot fix it because it is
            // broken".
            Request::RestartEngine => {
                self.engine
                    .request_restart("a client reported a session change");
                Reply::Ok(Payload::Ack)
            }
            Request::BackupNow { save_id } => {
                self.with_engine(|h| async move { h.backup_now(save_id).await })
                    .await
            }
            Request::BackupAll => self.backup_all().await,
            Request::SweepAll { window_secs } => {
                self.with_engine(|h| async move { h.sweep_all(window_secs).await })
                    .await
            }
            Request::ForceRestore {
                save_id,
                version_num,
            } => {
                self.with_engine(|h| async move { h.force_restore_at(save_id, version_num).await })
                    .await
            }
            Request::SetAutoRestore { enabled } => {
                self.with_engine(|h| async move { h.set_auto_restore(enabled).await })
                    .await
            }
            Request::HoldSave {
                save_id,
                secs,
                adopt_head,
            } => {
                let Some(handle) = self.engine.handle() else {
                    return Reply::Error(IpcError::EngineDown {
                        reason: self.engine.down_reason(),
                    });
                };
                match handle.hold_save(save_id, secs, adopt_head).await {
                    Ok(state) => Reply::Ok(Payload::Hold { state }),
                    Err(err) => self.engine_error(err),
                }
            }
            Request::SetGlobalSync { enabled } => {
                self.with_engine(|h| async move { h.set_global_sync(enabled).await })
                    .await
            }
            Request::SetBackupOnClose { enabled } => {
                self.with_engine(|h| async move { h.set_backup_on_close(enabled).await })
                    .await
            }
            Request::SetBackupWait { secs } => {
                self.with_engine(|h| async move { h.set_backup_wait(secs).await })
                    .await
            }
            Request::SetManualOnly { enabled } => {
                self.with_engine(|h| async move { h.set_manual_only(enabled).await })
                    .await
            }
            Request::SetPlanCap { limit_bytes, plan } => {
                self.with_engine(|h| async move { h.set_plan_cap(limit_bytes, plan).await })
                    .await
            }
            // How the update is going. Not through the engine: the updater belongs
            // to the daemon, and a downed engine (usually the very case where updating
            // fixes something) must not leave anybody unable to find out.
            Request::UpdateStatus => Reply::Ok(Payload::Update(self.updater.state())),
            // Apply **now**. It returns immediately with this instant's state:
            // applying can take a while (a native installer, a polkit dialog waiting
            // on a human) and leaving an IPC request hanging all that time would block
            // that client's others. Whoever asked asks again through `UpdateStatus`
            // and watches the phase move.
            Request::ApplyUpdate { version } => {
                tracing::info!(
                    version = version.as_deref().unwrap_or("latest"),
                    "hoardd: a client asked to apply the update now"
                );
                self.updater.apply_now(version);
                Reply::Ok(Payload::Update(self.updater.state()))
            }
            Request::SnoozeUpdate { hours } => {
                self.updater.snooze(hours);
                Reply::Ok(Payload::Update(self.updater.state()))
            }
            // Detection and the catalogue (Slice 8). Not through `with_engine`: none
            // of them needs the engine, and the Library works signed out. The long
            // ones hold only their own connection, which clients open for them.
            Request::Scan { deep } => match self.detect.scan(deep).await {
                Ok(cached) => {
                    // The other windows read the fresh cache too.
                    self.detect.finished(0);
                    json_payload(&cached.report, |report| Payload::Detection { report })
                }
                Err(err) => internal(err),
            },
            Request::ScanFolder { path } => {
                let found = tokio::task::spawn_blocking(move || {
                    hoard_agent::library::scan_folder(std::path::Path::new(&path))
                })
                .await;
                match found {
                    Ok(Ok(games)) => json_payload(&games, |games| Payload::Detected { games }),
                    Ok(Err(err)) => internal(err),
                    Err(err) => internal(err.into()),
                }
            }
            Request::DiagnoseDetection { slug } => match crate::detect::diagnose(&slug).await {
                Ok(trace) => json_payload(&trace, |trace| Payload::DetectionTrace { trace }),
                Err(err) => internal(err),
            },
            // Blocking: the first question loads the catalogue.
            Request::GameFacts { slug } => {
                match tokio::task::spawn_blocking(move || hoard_agent::catalog::facts(&slug)).await
                {
                    Ok(facts) => Reply::Ok(Payload::GameFacts(facts)),
                    Err(err) => internal(err.into()),
                }
            }
            // Blocking: every name in the catalogue is compared.
            Request::ArtSearch { query } => {
                match tokio::task::spawn_blocking(move || {
                    hoard_agent::catalog::art_search(&query, hoard_agent::catalog::ART_SEARCH_LIMIT)
                })
                .await
                {
                    Ok(games) => Reply::Ok(Payload::ArtMatches { games }),
                    Err(err) => internal(err.into()),
                }
            }
            // Blocking: it reads Steam's files and, the first time, the catalogue.
            Request::GameLaunch { slug } => launch_info(slug).await,
            Request::SetGameLaunch { slug, config } => {
                let config: hoard_agent::launch::LaunchConfig = match serde_json::from_value(config)
                {
                    Ok(c) => c,
                    Err(err) => return internal(err.into()),
                };
                let saved = slug.clone();
                match tokio::task::spawn_blocking(move || {
                    hoard_agent::launch::set_config(&saved, &config)
                })
                .await
                {
                    Ok(Ok(())) => launch_info(slug).await,
                    Ok(Err(err)) => internal(err),
                    Err(err) => internal(err.into()),
                }
            }
            // Blocking for as long as Steam takes to close, when asked to.
            Request::SteamLaunchSetup {
                slug,
                runner,
                proton,
                close_steam,
                when_closed,
            } => {
                use hoard_agent::launch::steam_setup::{change, Change, WhenOpen};
                let game = slug.clone();
                let done = tokio::task::spawn_blocking(move || {
                    let when = WhenOpen::from_flags(close_steam, when_closed);
                    change(&game, &Change { runner, proton }, when)
                })
                .await;
                match done {
                    Ok(Ok(())) => {
                        crate::launch::steam_waits();
                        launch_info(slug).await
                    }
                    Ok(Err(err)) => internal(err),
                    Err(err) => internal(err.into()),
                }
            }
            Request::PrepareLaunch { slug } => {
                let game = slug.clone();
                let config = match tokio::task::spawn_blocking(move || {
                    hoard_agent::launch::config_for(&game)
                })
                .await
                {
                    Ok(config) => config,
                    Err(err) => return internal(err.into()),
                };
                let cloud = if config.cloud_first {
                    crate::launch::cloud_first(&self.engine, &slug).await
                } else {
                    "skipped"
                };
                let wrapping =
                    hoard_agent::launch::wrapping(&config, hoard_agent::manifest::Os::current());
                match serde_json::to_value(&wrapping) {
                    Ok(wrapping) => Reply::Ok(Payload::LaunchReady {
                        wrapping,
                        start: None,
                        cloud: cloud.to_string(),
                    }),
                    Err(err) => internal(err.into()),
                }
            }
            // Blocking for as long as the folder takes to walk.
            Request::DiagnoseLaunch { slug, offline } => {
                use hoard_agent::launch;
                let info = match tokio::task::spawn_blocking(move || launch::info(&slug)).await {
                    Ok(Ok(info)) => info,
                    Ok(Err(err)) => return internal(err),
                    Err(err) => return internal(err.into()),
                };
                // On Windows the anti-cheat runs as made; the lists are about Proton.
                let online = !offline && launch::diagnose::wants_compat(&info);
                let (app, name) = (info.steam_app_id, info.name.clone());
                let mut diagnosis =
                    match tokio::task::spawn_blocking(move || launch::diagnose::check(&info)).await
                    {
                        Ok(d) => d,
                        Err(err) => return internal(err.into()),
                    };
                if online {
                    let compat = launch::compat::for_game(app, &name).await;
                    launch::diagnose::add_compat(&mut diagnosis, compat);
                }
                json_payload(&diagnosis, |diagnosis| Payload::LaunchDiagnosis {
                    diagnosis,
                })
            }
            Request::GameCompat { slug } => {
                use hoard_agent::launch;
                let info = match tokio::task::spawn_blocking(move || launch::info(&slug)).await {
                    Ok(Ok(info)) => info,
                    Ok(Err(err)) => return internal(err),
                    Err(err) => return internal(err.into()),
                };
                let compat = launch::compat::for_game(info.steam_app_id, &info.name).await;
                json_payload(&compat, |compat| Payload::GameCompat { compat })
            }
            Request::CompatTools { online } => {
                let status = hoard_agent::launch::compat_tools::status(online).await;
                json_payload(&status, |status| Payload::CompatTools { status })
            }
            Request::InstallCompatTool { kind, version } => {
                use hoard_agent::launch::compat_tools;
                match compat_tools::Kind::parse(&kind)
                    .and_then(|kind| compat_tools::start(kind, version))
                {
                    Ok(()) => Reply::Ok(Payload::Ack),
                    Err(err) => internal(err),
                }
            }
            Request::RemoveCompatTool { kind, version } => {
                use hoard_agent::launch::compat_tools;
                let done = tokio::task::spawn_blocking(move || {
                    compat_tools::remove(compat_tools::Kind::parse(&kind)?, &version)
                })
                .await;
                match done {
                    Ok(Ok(())) => Reply::Ok(Payload::Ack),
                    Ok(Err(err)) => internal(err),
                    Err(err) => internal(err.into()),
                }
            }
            Request::InstallSize { slug } => {
                match tokio::task::spawn_blocking(move || hoard_agent::launch::install_size(&slug))
                    .await
                {
                    Ok(Ok(bytes)) => Reply::Ok(Payload::Size { bytes }),
                    Ok(Err(err)) => internal(err),
                    Err(err) => internal(err.into()),
                }
            }
            Request::PickLaunchFolder { slug, dir } => {
                match tokio::task::spawn_blocking(move || {
                    hoard_agent::launch::pick_in_folder(&slug, std::path::Path::new(&dir))
                })
                .await
                {
                    Ok(Ok(candidates)) => json_payload(&candidates, |candidates| {
                        Payload::LaunchCandidates { candidates }
                    }),
                    Ok(Err(err)) => internal(err),
                    Err(err) => internal(err.into()),
                }
            }
            Request::StopGame { slug, force } => {
                let task =
                    tokio::task::spawn_blocking(move || hoard_agent::launch::stop(&slug, force));
                match tokio::time::timeout(std::time::Duration::from_secs(3), task).await {
                    Ok(Ok(Ok(res))) => Reply::Ok(Payload::GameStopped {
                        signaled: res.signaled,
                        needs_force: res.needs_force,
                        denied: res.denied,
                    }),
                    Ok(Ok(Err(err))) => internal(err),
                    Ok(Err(err)) => internal(err.into()),
                    Err(_) => Reply::Ok(Payload::GameStopped {
                        signaled: 0,
                        needs_force: !force,
                        denied: false,
                    }),
                }
            }
            Request::SteamCloudGames { slugs } => {
                match tokio::task::spawn_blocking(move || {
                    hoard_agent::catalog::steam_cloud_slugs(&slugs)
                })
                .await
                {
                    Ok(slugs) => Reply::Ok(Payload::SteamCloudGames { slugs }),
                    Err(err) => internal(err.into()),
                }
            }
            // Blocking: it reads the state file and looks into each folder.
            Request::GameCloud { slug } => {
                match tokio::task::spawn_blocking(move || hoard_agent::catalog::game_cloud(&slug))
                    .await
                {
                    Ok(cloud) => Reply::Ok(Payload::GameCloud(cloud)),
                    Err(err) => internal(err.into()),
                }
            }
            Request::SetSteamSaves { slug, choice } => {
                let chosen = slug.clone();
                match tokio::task::spawn_blocking(move || {
                    hoard_agent::steam_saves::choose(&chosen, choice)
                })
                .await
                {
                    Ok(Ok(())) => {
                        if let Err(err) = engine::reload(&self.engine).await {
                            tracing::info!(error = %format!("{err:#}"), slug, "a game's Steam choice waits for the engine");
                        }
                        let look = move || hoard_agent::catalog::game_cloud(&slug);
                        match tokio::task::spawn_blocking(look).await {
                            Ok(cloud) => Reply::Ok(Payload::GameCloud(cloud)),
                            Err(err) => internal(err.into()),
                        }
                    }
                    Ok(Err(err)) => internal(err),
                    Err(err) => internal(err.into()),
                }
            }
            // Blocking for seconds on a NAS: it sweeps the disks for Steam libraries.
            Request::PlaytimeGames => {
                match tokio::task::spawn_blocking(hoard_agent::library::playtime_games).await {
                    Ok(Ok(games)) => json_payload(&games, |games| Payload::PlaytimeGames { games }),
                    Ok(Err(err)) => internal(err),
                    Err(err) => internal(err.into()),
                }
            }
            Request::AiStatus => json_payload(&hoard_agent::ai::channel::status(), |status| {
                Payload::AiStatus { status }
            }),
            Request::AiCheck => match hoard_agent::ai::channel::check_now().await {
                Ok(checked) => {
                    tracing::info!(
                        installed = checked.installed.len(),
                        "ai channel checked on request"
                    );
                    json_payload(&checked, |checked| Payload::AiChecked { checked })
                }
                Err(err) => {
                    tracing::warn!(error = %format!("{err:#}"), "ai channel check on request failed; keeping the models in use");
                    internal(err)
                }
            },
            // Blocking: it may walk this machine's save roots.
            Request::AiAlerts => {
                match tokio::task::spawn_blocking(hoard_agent::ai_triage::judge::view_now).await {
                    Ok(Ok(view)) => json_payload(&view, |view| Payload::AiAlerts { view }),
                    Ok(Err(err)) => internal(err),
                    Err(err) => internal(err.into()),
                }
            }
            Request::AiKeep { path } => {
                match tokio::task::spawn_blocking(move || {
                    hoard_agent::ai_triage::judge::keep(path.as_ref())
                })
                .await
                {
                    Ok(Ok(())) => Reply::Ok(Payload::Ack),
                    Ok(Err(err)) => internal(err),
                    Err(err) => internal(err.into()),
                }
            }
            Request::AiDismissAlert { path } => {
                match tokio::task::spawn_blocking(move || {
                    hoard_agent::ai_triage::judge::dismiss_alert(path.as_ref())
                })
                .await
                {
                    Ok(Ok(())) => Reply::Ok(Payload::Ack),
                    Ok(Err(err)) => internal(err),
                    Err(err) => internal(err.into()),
                }
            }
            Request::CatalogStatus => {
                match tokio::task::spawn_blocking(crate::detect::catalog_info).await {
                    Ok(info) => Reply::Ok(Payload::Catalog(info)),
                    Err(err) => internal(err.into()),
                }
            }
            Request::CatalogRefresh => match self.detect.refresh_catalog().await {
                Ok(info) => Reply::Ok(Payload::Catalog(info)),
                Err(err) => internal(err),
            },
            Request::AutomaticChanged => {
                self.detect.automatic_changed();
                Reply::Ok(Payload::Ack)
            }
            Request::GameLooks => {
                match tokio::task::spawn_blocking(hoard_agent::looks::list).await {
                    Ok(Ok(looks)) => Reply::Ok(Payload::GameLooks { looks }),
                    Ok(Err(err)) => internal(err),
                    Err(err) => internal(err.into()),
                }
            }
            Request::PickGameLook { slug, field, pick } => {
                acked(move || hoard_agent::looks::pick(&slug, field, pick)).await
            }
            Request::OfferGameNames { names } => {
                acked(move || hoard_agent::looks::offer(names)).await
            }
            Request::NotificationSwitches => {
                Reply::Ok(Payload::NotificationSwitches(self.notifier.switches()))
            }
            Request::SetNotificationSwitch { switch, enabled } => {
                let _guard = self.prefs_lock.lock().await;
                match self.notifier.set_switch(switch, enabled).await {
                    Ok(switches) => Reply::Ok(Payload::NotificationSwitches(switches)),
                    Err(err) => Reply::Error(IpcError::Internal {
                        message: format!("{err:#}"),
                    }),
                }
            }
            Request::NoticeLog => {
                let notifier = self.notifier.clone();
                match tokio::task::spawn_blocking(move || notifier.listed()).await {
                    Ok(rows) => Reply::Ok(Payload::NoticeLog { rows }),
                    Err(err) => internal(err.into()),
                }
            }
            Request::ClearNoticeLog => {
                self.notifier.clear_list();
                Reply::Ok(Payload::Ack)
            }
            Request::UndoNotice { id } => self.undo_notice(id).await,
            Request::GetSyncPrefs => match self.read_sync_prefs().await {
                Ok(prefs) => Reply::Ok(Payload::SyncPrefs(prefs)),
                Err(err) => internal(err),
            },
            Request::SetSyncPref { change } => match self.apply_sync_pref(change).await {
                Ok(prefs) => Reply::Ok(Payload::SyncPrefs(prefs)),
                Err(err) => internal(err),
            },
            Request::ListLibrary => self.list_library().await,
            Request::SetSavePaused { save_id, paused } => {
                match tokio::task::spawn_blocking(move || {
                    hoard_agent::library::set_paused(&save_id, paused)
                })
                .await
                {
                    Ok(Ok(reseat)) => match engine::apply_reseat(&self.engine, reseat).await {
                        Ok(()) => Reply::Ok(Payload::Ack),
                        Err(err) => self.engine_error(err),
                    },
                    Ok(Err(err)) => internal(err),
                    Err(err) => internal(err.into()),
                }
            }
            Request::SetSaveBackupOnClose { save_id, on_close } => {
                match tokio::task::spawn_blocking(move || {
                    hoard_agent::library::set_backup_on_close(&save_id, on_close)
                })
                .await
                {
                    Ok(Ok(reseat)) => match engine::apply_reseat(&self.engine, reseat).await {
                        Ok(()) => Reply::Ok(Payload::Ack),
                        Err(err) => self.engine_error(err),
                    },
                    Ok(Err(err)) => internal(err),
                    Err(err) => internal(err.into()),
                }
            }
            Request::SetSaveLocalPath { save_id, path } => {
                match tokio::task::spawn_blocking(move || {
                    hoard_agent::library::set_local_path(&save_id, &path)
                })
                .await
                {
                    Ok(Ok(reseat)) => match engine::apply_reseat(&self.engine, reseat).await {
                        Ok(()) => Reply::Ok(Payload::Ack),
                        Err(err) => self.engine_error(err),
                    },
                    Ok(Err(err)) => internal(err),
                    Err(err) => internal(err.into()),
                }
            }
            Request::UntrackSave { save_id } => {
                let id_for_remove = save_id.clone();
                match tokio::task::spawn_blocking(move || hoard_agent::library::untrack(&save_id))
                    .await
                {
                    Ok(Ok(())) => {
                        let _ = engine::apply_reseat(
                            &self.engine,
                            hoard_agent::library::LiveReseat::Detach(id_for_remove),
                        )
                        .await;
                        Reply::Ok(Payload::Ack)
                    }
                    Ok(Err(err)) => internal(err),
                    Err(err) => internal(err.into()),
                }
            }
            Request::ListSnapshots {
                save_id,
                include_deleted,
            } => self.list_snapshots(save_id, include_deleted).await,
            Request::RestoreVersion {
                save_id,
                version_num,
                backup_first,
            } => {
                self.restore_version(save_id, version_num, backup_first)
                    .await
            }
            Request::CachedDetection => self.cached_detection().await,
            Request::TrackDetected {
                game_slug,
                local_path,
                display_name,
                steam_app_id,
                slot,
            } => {
                self.track_detected(game_slug, local_path, display_name, steam_app_id, slot)
                    .await
            }
            Request::AdoptSave {
                save_id,
                game_slug,
                label,
                local_path,
            } => self.adopt_save(save_id, game_slug, label, local_path).await,
            Request::ListIgnored => self.list_ignored().await,
            Request::SetIgnored { slug, ignored } => self.set_ignored(slug, ignored).await,
            Request::AccountSummary => self.account_summary().await,
            Request::DeviceLoginStart => self.device_login_start().await,
            Request::DeviceLoginPoll { device_code } => self.device_login_poll(device_code).await,
            Request::ListDevices => self.list_devices().await,
            Request::LocalSpace => self.local_space().await,
            Request::ClearConflicts { save_id } => self.clear_conflicts(save_id).await,
            Request::GetVersionCaps => self.get_version_caps().await,
            Request::SetMaxVersions {
                max_versions,
                manual,
                dry_run,
            } => self.set_max_versions(max_versions, manual, dry_run).await,
            // A request from a client newer than this service. It is answered, not
            // hung up on: the client has just updated and we are seconds from being
            // relieved.
            Request::Unknown => Reply::Error(IpcError::Unsupported {
                op: "an operation this version of the Hoard service doesn't know".to_string(),
            }),
            // The three that never get here.
            Request::Subscribe { .. } | Request::Shutdown | Request::ClaimNotices { .. } => {
                Reply::Error(IpcError::Internal {
                    message: "handled by the connection loop".to_string(),
                })
            }
        }
    }

    async fn read_sync_prefs(&self) -> Result<SyncPrefs> {
        let _guard = self.prefs_lock.lock().await;
        tokio::task::spawn_blocking(|| {
            let (prefs, _) = hoard_agent::prefs::Prefs::load_for_cli_edit()?;
            Ok(prefs.sync_prefs())
        })
        .await
        .context("reading sync preferences")?
    }

    async fn apply_sync_pref(&self, change: SyncPrefChange) -> Result<SyncPrefs> {
        let _guard = self.prefs_lock.lock().await;
        let (before, after) = tokio::task::spawn_blocking(move || -> Result<_> {
            let (before, path) = hoard_agent::prefs::Prefs::load_for_cli_edit()?;
            let mut prefs = before.clone();
            match change {
                SyncPrefChange::Mode { mode } => {
                    let parsed = match mode.as_str() {
                        "manual" => hoard_agent::prefs::SyncMode::Manual,
                        "backup_only" => hoard_agent::prefs::SyncMode::BackupOnly,
                        "full_sync" => hoard_agent::prefs::SyncMode::FullSync,
                        other => anyhow::bail!("unknown sync mode: {other}"),
                    };
                    prefs.set_sync_mode(parsed);
                }
                SyncPrefChange::AutomaticMode { enabled } => {
                    prefs.automatic_mode = enabled;
                    if enabled && !prefs.auto_restore && !prefs.manual_only {
                        prefs.auto_restore = true;
                    }
                }
                SyncPrefChange::BackupOnClose { enabled } => {
                    prefs.backup_on_close = enabled;
                }
                SyncPrefChange::BackupWait { secs } => {
                    prefs.set_backup_wait(secs)?;
                }
                SyncPrefChange::ConflictRetention { days } => {
                    prefs.set_conflict_retention_days(days)?;
                }
                SyncPrefChange::SteamGames { keep } => {
                    prefs.steam_games = keep;
                }
            }
            prefs.save(&path)?;
            Ok((before, prefs))
        })
        .await
        .context("saving sync preferences")??;

        if let Some(handle) = self.engine.handle() {
            if after.manual_only != before.manual_only {
                let _ = handle.set_manual_only(after.manual_only).await;
            }
            if after.global_sync != before.global_sync {
                let _ = handle.set_global_sync(after.global_sync).await;
            }
            if after.auto_restore != before.auto_restore {
                let _ = handle.set_auto_restore(after.auto_restore).await;
            }
            if after.backup_on_close != before.backup_on_close {
                let _ = handle.set_backup_on_close(after.backup_on_close).await;
            }
            if after.backup_wait() != before.backup_wait() {
                let _ = handle.set_backup_wait(after.backup_wait()).await;
            }
            if after.conflict_retention_days != before.conflict_retention_days {
                let _ = handle
                    .set_conflict_retention(after.conflict_retention_days)
                    .await;
            }
        }
        if after.automatic_mode != before.automatic_mode {
            self.detect.automatic_changed();
        }
        if after.steam_games != before.steam_games {
            if let Err(err) = engine::reload(&self.engine).await {
                tracing::info!(error = %format!("{err:#}"), "the Steam preference waits for the engine");
            }
        }
        Ok(after.sync_prefs())
    }

    async fn list_library(&self) -> Reply {
        let (saves, server_ok) = if let Some(client) = self.engine.client() {
            match hoard_agent::library::list_tracked(&client).await {
                Ok((saves, detached)) => {
                    if !detached.is_empty() {
                        for id in detached {
                            let _ = engine::apply_reseat(
                                &self.engine,
                                hoard_agent::library::LiveReseat::Detach(id),
                            )
                            .await;
                        }
                    }
                    // Offline it is `Ok` too, with what is known here.
                    (saves, hoard_agent::library::server_answered())
                }
                Err(err) => {
                    tracing::warn!(
                        error = %format!("{err:#}"),
                        "hoardd: list_library fell back to local state"
                    );
                    match tokio::task::spawn_blocking(hoard_agent::library::list_local).await {
                        Ok(Ok(local)) => (local, false),
                        Ok(Err(e)) => return internal(e),
                        Err(e) => return internal(e.into()),
                    }
                }
            }
        } else {
            match tokio::task::spawn_blocking(hoard_agent::library::list_local).await {
                Ok(Ok(local)) => (local, false),
                Ok(Err(e)) => return internal(e),
                Err(e) => return internal(e.into()),
            }
        };

        let slots = engine::slot_status(&self.engine).await;
        let running_ids: std::collections::HashSet<String> = slots
            .iter()
            .filter(|s| s.process_running)
            .map(|s| s.save_id.clone())
            .collect();
        let armed_ids: std::collections::HashSet<String> = slots
            .iter()
            .filter(|s| s.watcher_armed)
            .map(|s| s.save_id.clone())
            .collect();

        let enriched = tokio::task::spawn_blocking(
            move || -> Result<(serde_json::Value, serde_json::Value)> {
                let findings = hoard_agent::state::CliState::load_default()
                    .map(|(st, _)| hoard_agent::doctor::diagnose(&st))
                    .unwrap_or_default();
                let rows: Vec<serde_json::Value> = saves
                    .into_iter()
                    .map(|s| {
                        let display_name =
                            hoard_agent::library::display_name_for_slug(&s.game_slug);
                        let running = running_ids.contains(&s.save_id);
                        let armed = armed_ids.contains(&s.save_id);
                        let mut val = serde_json::to_value(&s)?;
                        if let Some(obj) = val.as_object_mut() {
                            obj.insert(
                                "display_name".into(),
                                serde_json::Value::String(display_name),
                            );
                            obj.insert("running".into(), serde_json::Value::Bool(running));
                            obj.insert("armed".into(), serde_json::Value::Bool(armed));
                        }
                        Ok(val)
                    })
                    .collect::<Result<_>>()?;
                Ok((
                    serde_json::Value::Array(rows),
                    serde_json::to_value(&findings)?,
                ))
            },
        )
        .await;

        match enriched {
            Ok(Ok((saves, findings))) => Reply::Ok(Payload::Library {
                saves,
                findings,
                server_ok,
            }),
            Ok(Err(err)) => internal(err),
            Err(err) => internal(err.into()),
        }
    }

    async fn list_snapshots(&self, save_id: String, include_deleted: bool) -> Reply {
        let Some(client) = self.engine.client() else {
            return Reply::Error(IpcError::EngineDown {
                reason: self.engine.down_reason(),
            });
        };
        match client.list_snapshots(&save_id, include_deleted).await {
            Ok(snaps) => {
                let rows: Vec<serde_json::Value> = snaps
                    .into_iter()
                    .map(|s| {
                        serde_json::json!({
                            "version_num": s.version_num,
                            "file_count": s.file_count,
                            "total_size_bytes": s.total_size_bytes,
                            "is_pinned": s.is_pinned,
                            "pin_order": s.pin_order,
                            "name": s.name,
                            "keeper": s.keeper,
                            "device_name": s.device_name,
                            "created_at": s.created_at
                                .format(&time::format_description::well_known::Rfc3339)
                                .unwrap_or_else(|_| s.created_at.to_string()),
                            "deleted_at": s.deleted_at.map(|t| t
                                .format(&time::format_description::well_known::Rfc3339)
                                .unwrap_or_else(|_| t.to_string())),
                            "insight": s.insight,
                        })
                    })
                    .collect();
                Reply::Ok(Payload::Snapshots {
                    snapshots: serde_json::Value::Array(rows),
                })
            }
            Err(err) => internal(err),
        }
    }

    async fn restore_version(
        &self,
        save_id: String,
        version_num: Option<i64>,
        backup_first: bool,
    ) -> Reply {
        let Some(client) = self.engine.client() else {
            return Reply::Error(IpcError::EngineDown {
                reason: self.engine.down_reason(),
            });
        };
        let state_entry = match tokio::task::spawn_blocking({
            let save_id = save_id.clone();
            move || -> Result<_> {
                let (st, _) = hoard_agent::state::CliState::load_default()?;
                let s = st.saves.get(&save_id).cloned().context(
                    "This save is not tracked on this machine; link a local folder first.",
                )?;
                Ok(s)
            }
        })
        .await
        {
            Ok(Ok(s)) => s,
            Ok(Err(err)) => return internal(err),
            Err(err) => return internal(err.into()),
        };

        let version =
            match hoard_agent::restore::resolve_version(&client, &save_id, version_num).await {
                Ok(v) => v,
                Err(err) => return internal(err),
            };

        let local_path = state_entry.local_path.clone();
        let game_slug = state_entry.game_slug.clone();
        let label = state_entry.label.clone();
        let allow_config = state_entry.allow_device_local.unwrap_or(false);

        let mut hold = RestoreHold::take(&self.engine, &save_id).await;
        let result = async {
            let mut safety_version = None;
            if backup_first && hoard_agent::filegroup::has_content(&local_path) {
                safety_version = Some(
                    hoard_agent::restore::upload_safety_copy(
                        &client,
                        &save_id,
                        &game_slug,
                        &label,
                        &local_path,
                        |_, _| {},
                    )
                    .await?,
                );
            }

            let slug_for_gate = game_slug.clone();
            let dest_for_gate = local_path.clone();
            let (gate, narrow) = tokio::task::spawn_blocking(move || {
                let facts = hoard_agent::catalog::facts(&slug_for_gate);
                let narrow = hoard_agent::backup::SourceFilter {
                    shields: facts.shields.clone(),
                    install_saves: facts.install_saves,
                    narrow_non_saves: true,
                    learn: true,
                };
                let gate = hoard_core::kernel::fileclass::RestoreGate {
                    shields: facts.shields,
                    allow_device_local: allow_config,
                    config_may_be_save: hoard_agent::savefilter::catalog_tags_config_as_save(
                        &slug_for_gate,
                        &dest_for_gate,
                    ),
                    named_files: hoard_agent::savefilter::catalog_named_files(&slug_for_gate),
                    rules: hoard_agent::filerules::for_folder(&dest_for_gate),
                    ..Default::default()
                };
                (gate, narrow)
            })
            .await
            .context("building restore gate")?;

            let outcome = hoard_agent::restore::download_snapshot_gated(
                &client,
                &save_id,
                version,
                &local_path,
                hoard_agent::restore::RestoreOptions {
                    skip_verify: false,
                    force: true,
                    reuse_from: Some(local_path.clone()),
                    leave_in_place: false,
                    gate,
                    backup_root: None,
                    staging_root: None,
                    narrow: Some(narrow),
                },
                |_, _| {},
                hold.until_held(),
            )
            .await?;

            Ok::<_, anyhow::Error>((outcome, safety_version))
        }
        .await;

        match result {
            Ok((outcome, safety_version)) => {
                let head = hoard_agent::restore::resolve_version(&client, &save_id, None)
                    .await
                    .ok()
                    .or(safety_version);
                hold.release(head).await;
                let manual_only =
                    hoard_agent::prefs::Prefs::load_default().is_ok_and(|(p, _)| p.manual_only);
                if manual_only && safety_version.is_some() {
                    if let Some(h) = self.engine.handle() {
                        let _ = h.backup_now(save_id.clone()).await;
                    }
                }
                Reply::Ok(Payload::Restored {
                    version_num: version,
                    files_extracted: outcome.files_extracted,
                    bytes_extracted: outcome.bytes_extracted,
                    safety_version,
                })
            }
            Err(err) => {
                hold.release(None).await;
                internal(err)
            }
        }
    }

    async fn cached_detection(&self) -> Reply {
        let res = tokio::task::spawn_blocking(|| -> Result<serde_json::Value> {
            let Some(mut cached) = hoard_agent::library::load_detection_from_disk() else {
                return Ok(serde_json::Value::Null);
            };
            if let Ok((state, _)) = hoard_agent::state::CliState::load_default() {
                cached.report.games.retain(|g| !state.is_ignored(&g.slug));
                hoard_agent::library::apply_excluded_paths(&mut cached.report, &state);
            }
            Ok(serde_json::to_value(&cached.report)?)
        })
        .await;
        match res {
            Ok(Ok(report)) => Reply::Ok(Payload::Detection { report }),
            Ok(Err(err)) => internal(err),
            Err(err) => internal(err.into()),
        }
    }

    async fn track_detected(
        &self,
        game_slug: String,
        local_path: String,
        display_name: Option<String>,
        steam_app_id: Option<i64>,
        slot: Option<u32>,
    ) -> Reply {
        let Some(client) = self.engine.client() else {
            return Reply::Error(IpcError::EngineDown {
                reason: self.engine.down_reason(),
            });
        };
        let args = hoard_agent::library::AddGameArgs {
            game_slug,
            label: None,
            slot,
            local_path,
            display_name,
            steam_app_id,
            preset: None,
            processes: None,
            shared_processes: false,
            name: None,
            repoint: false,
        };
        match hoard_agent::library::add_to_tracking(&client, args).await {
            Ok(outcome) => {
                // Not attached outright: the game may be one to leave to Steam.
                let _ = engine::reload(&self.engine).await;
                json_payload(&outcome.tracked, |save| Payload::Tracked { save })
            }
            Err(err) => internal(err),
        }
    }

    async fn adopt_save(
        &self,
        save_id: String,
        game_slug: String,
        label: String,
        local_path: String,
    ) -> Reply {
        let Some(client) = self.engine.client() else {
            return Reply::Error(IpcError::EngineDown {
                reason: self.engine.down_reason(),
            });
        };
        let slug = game_slug.clone();
        let args = hoard_agent::library::AdoptArgs {
            save_id,
            game_slug,
            label,
            local_path,
        };
        match hoard_agent::library::adopt(&client, args).await {
            Ok(outcome) => {
                if let Err(e) = hoard_agent::steam_saves::linked_by_hand(&slug) {
                    tracing::warn!(error = %format!("{e:#}"), slug, "couldn't note that a linked game is Hoard's too");
                }
                let _ = engine::apply_reseat(
                    &self.engine,
                    hoard_agent::library::LiveReseat::Attach(Box::new(outcome.watched)),
                )
                .await;
                json_payload(&outcome.tracked, |save| Payload::Tracked { save })
            }
            Err(err) => internal(err),
        }
    }

    /// Tracks again the folder a notice says the AI let go of, as the user's.
    async fn undo_notice(&self, id: u64) -> Reply {
        let Some(row) = self.notifier.listed_row(id) else {
            return internal(anyhow::anyhow!("there is no notice {id}"));
        };
        let (Kind::AiUntracked { path }, Some(save_id), Some(game_slug)) =
            (row.kind, row.save_id, row.game_slug)
        else {
            return internal(anyhow::anyhow!("there is nothing to undo in notice {id}"));
        };
        let reply = self
            .adopt_save(
                save_id,
                game_slug,
                row.label.unwrap_or_default(),
                path.to_string_lossy().into_owned(),
            )
            .await;
        if !matches!(reply, Reply::Ok(_)) {
            return reply;
        }
        let kept =
            tokio::task::spawn_blocking(move || hoard_agent::ai_triage::judge::keep(&path)).await;
        if let Ok(Err(err)) = kept {
            tracing::warn!(error = %format!("{err:#}"), "hoardd: couldn't mark a folder as the user's");
        }
        self.notifier.list_changed();
        reply
    }

    async fn list_ignored(&self) -> Reply {
        let res = tokio::task::spawn_blocking(|| -> Result<Vec<IgnoredEntry>> {
            let (state, _) = hoard_agent::state::CliState::load_default()?;
            let mut slugs: Vec<String> = state.ignored_slugs.into_iter().collect();
            slugs.sort();
            Ok(slugs
                .into_iter()
                .map(|slug| {
                    let display_name = hoard_agent::library::display_name_for_slug(&slug);
                    IgnoredEntry { slug, display_name }
                })
                .collect())
        })
        .await;
        match res {
            Ok(Ok(games)) => Reply::Ok(Payload::Ignored { games }),
            Ok(Err(err)) => internal(err),
            Err(err) => internal(err.into()),
        }
    }

    async fn set_ignored(&self, slug: String, ignored: bool) -> Reply {
        if ignored {
            match tokio::task::spawn_blocking(move || hoard_agent::library::ignore_slug(&slug))
                .await
            {
                Ok(Ok(detached)) => {
                    for id in detached {
                        let _ = engine::apply_reseat(
                            &self.engine,
                            hoard_agent::library::LiveReseat::Detach(id),
                        )
                        .await;
                    }
                    // Its hours too: which ones count is read from the state.
                    let _ = engine::reload(&self.engine).await;
                    Reply::Ok(Payload::Ack)
                }
                Ok(Err(err)) => internal(err),
                Err(err) => internal(err.into()),
            }
        } else {
            match tokio::task::spawn_blocking(move || hoard_agent::library::unignore_slug(&slug))
                .await
            {
                Ok(Ok(())) => {
                    let _ = engine::reload(&self.engine).await;
                    Reply::Ok(Payload::Ack)
                }
                Ok(Err(err)) => internal(err),
                Err(err) => internal(err.into()),
            }
        }
    }

    async fn account_summary(&self) -> Reply {
        let Some(client) = self.engine.client() else {
            return Reply::Error(IpcError::EngineDown {
                reason: self.engine.down_reason(),
            });
        };
        match client.account_summary().await {
            Ok(summary) => json_payload(&summary, |summary| Payload::Account { summary }),
            Err(err) => internal(err),
        }
    }

    async fn device_login_start(&self) -> Reply {
        let host = local_hostname();
        match hoard_agent::cloud_auth::device_start(host.as_deref()).await {
            Ok(Some(start)) => Reply::Ok(Payload::DeviceLoginStart {
                device_code: start.device_code,
                user_code: start.user_code,
                verification_uri: start.verification_uri,
                verification_uri_complete: start.verification_uri_complete,
                interval_secs: start.interval_secs.max(2),
                expires_in_secs: start.expires_in_secs,
            }),
            Ok(None) => Reply::Error(IpcError::Internal {
                message: "device code sign-in is not enabled on this server".to_string(),
            }),
            Err(err) => internal(err),
        }
    }

    async fn device_login_poll(&self, device_code: String) -> Reply {
        match hoard_agent::cloud_auth::device_poll(&device_code).await {
            Ok(hoard_agent::cloud_auth::DeviceStatus::Pending) => {
                Reply::Ok(Payload::DeviceLoginPoll {
                    status: "pending".to_string(),
                })
            }
            Ok(hoard_agent::cloud_auth::DeviceStatus::Denied) => {
                Reply::Ok(Payload::DeviceLoginPoll {
                    status: "denied".to_string(),
                })
            }
            Ok(hoard_agent::cloud_auth::DeviceStatus::Expired) => {
                Reply::Ok(Payload::DeviceLoginPoll {
                    status: "expired".to_string(),
                })
            }
            Ok(hoard_agent::cloud_auth::DeviceStatus::Approved(tokens)) => {
                let session = hoard_core::ipc::AdoptedSession {
                    server_url: hoard_agent::cloud_auth::cloud_base_url(),
                    access_token: tokens.access,
                    refresh_token: tokens.refresh,
                };
                match self.adopt_session(session).await {
                    Ok(()) => {
                        tracing::info!("hoardd: signed in to Hoard One via device code");
                        self.engine.request_restart("signed in via device pairing");
                        Reply::Ok(Payload::DeviceLoginPoll {
                            status: "approved".to_string(),
                        })
                    }
                    Err(err) => internal(err),
                }
            }
            Err(err) => internal(err),
        }
    }

    async fn list_devices(&self) -> Reply {
        let Some(client) = self.engine.client() else {
            return Reply::Error(IpcError::EngineDown {
                reason: self.engine.down_reason(),
            });
        };
        match client.list_devices().await {
            Ok(list) => {
                let enriched = tokio::task::spawn_blocking(move || -> Result<serde_json::Value> {
                    let rows: Vec<serde_json::Value> = list
                        .devices
                        .into_iter()
                        .map(|d| {
                            let playing: Vec<serde_json::Value> = d
                                .playing
                                .into_iter()
                                .map(|p| {
                                    let name = hoard_agent::library::display_name_for_slug(&p.slug);
                                    serde_json::json!({
                                        "slug": p.slug,
                                        "name": name,
                                        "since": p.since,
                                    })
                                })
                                .collect();
                            serde_json::json!({
                                "id": d.id,
                                "device_name": d.device_name,
                                "os": d.os,
                                "online": d.online,
                                "this_device": d.this_device,
                                "last_seen_at": d.last_seen_at,
                                "playing": playing,
                            })
                        })
                        .collect();
                    Ok(serde_json::Value::Array(rows))
                })
                .await;
                match enriched {
                    Ok(Ok(devices)) => Reply::Ok(Payload::Devices { devices }),
                    Ok(Err(err)) => internal(err),
                    Err(err) => internal(err.into()),
                }
            }
            Err(err) => internal(err),
        }
    }

    async fn local_space(&self) -> Reply {
        match tokio::task::spawn_blocking(hoard_agent::space::local_space).await {
            Ok(Ok(report)) => json_payload(&report, |report| Payload::Space { report }),
            Ok(Err(err)) => internal(err),
            Err(err) => internal(err.into()),
        }
    }

    async fn clear_conflicts(&self, save_id: Option<String>) -> Reply {
        match tokio::task::spawn_blocking(move || {
            hoard_agent::space::clear_conflicts(save_id.as_deref())
        })
        .await
        {
            Ok(Ok(freed_bytes)) => Reply::Ok(Payload::ConflictsCleared { freed_bytes }),
            Ok(Err(err)) => internal(err),
            Err(err) => internal(err.into()),
        }
    }

    async fn get_version_caps(&self) -> Reply {
        let Some(client) = self.engine.client() else {
            return Reply::Error(IpcError::EngineDown {
                reason: self.engine.down_reason(),
            });
        };
        let auto_max = match client.get_max_versions(false).await {
            Ok(v) => v,
            Err(err) => return internal(err),
        };
        let manual_max = match client.get_max_versions(true).await {
            Ok(v) => v,
            Err(err) => return internal(err),
        };
        Reply::Ok(Payload::VersionCaps {
            auto_max,
            manual_max,
        })
    }

    async fn set_max_versions(
        &self,
        max_versions: Option<i64>,
        manual: bool,
        dry_run: bool,
    ) -> Reply {
        let Some(client) = self.engine.client() else {
            return Reply::Error(IpcError::EngineDown {
                reason: self.engine.down_reason(),
            });
        };
        if dry_run {
            let Some(cap) = max_versions else {
                return Reply::Ok(Payload::VersionCapPreview { would_delete: 0 });
            };
            return match client.preview_max_versions(cap, manual).await {
                Ok(would_delete) => Reply::Ok(Payload::VersionCapPreview { would_delete }),
                Err(err) => internal(err),
            };
        }
        match client.set_max_versions(max_versions, manual).await {
            Ok(()) => Reply::Ok(Payload::Ack),
            Err(err) => internal(err),
        }
    }

    async fn with_engine<F, Fut>(&self, f: F) -> Reply
    where
        F: FnOnce(hoard_agent::agent::AgentHandle) -> Fut,
        Fut: std::future::Future<Output = anyhow::Result<()>>,
    {
        let Some(handle) = self.engine.handle() else {
            return Reply::Error(IpcError::EngineDown {
                reason: self.engine.down_reason(),
            });
        };
        match f(handle).await {
            Ok(()) => Reply::Ok(Payload::Ack),
            Err(err) => self.engine_error(err),
        }
    }

    /// A command that does not reach the engine almost always means the engine is
    /// gone (a closed channel), so it is reported as `EngineDown` with whatever reason
    /// the keeper recorded, not as an opaque `Internal`.
    /// "Back up everything now": `BackupNow` on every save of the account the engine
    /// watches, then one notice saying how many. The tray item opens no window, so
    /// that notice is the whole answer to the click; each copy that goes up or fails
    /// notifies on its own afterwards.
    async fn backup_all(&self) -> Reply {
        let Some(handle) = self.engine.handle() else {
            return Reply::Error(IpcError::EngineDown {
                reason: self.engine.down_reason(),
            });
        };
        let slots = engine::slot_status(&self.engine).await;
        let state = match hoard_agent::state::CliState::load_default() {
            Ok((state, _)) => state,
            Err(err) => return internal(err),
        };
        let mut saves = Vec::new();
        for slot in state.backup_targets(&slots) {
            let error = handle
                .backup_now(slot.save_id.clone())
                .await
                .err()
                .map(|e| format!("{e:#}"));
            saves.push(BackupAllTarget {
                save_id: slot.save_id.clone(),
                display_name: slot.display_name.clone(),
                error,
            });
        }
        let count = saves.iter().filter(|s| s.error.is_none()).count();
        if count > 0 {
            // Not awaited: a slow notification server must not hold up the reply.
            let notifier = self.notifier.clone();
            tokio::spawn(async move {
                notifier.announce(Kind::BackupAllStarted { count }).await;
            });
        }
        Reply::Ok(Payload::BackupAll { saves })
    }

    fn engine_error(&self, err: anyhow::Error) -> Reply {
        tracing::warn!(error = %format!("{err:#}"), "hoardd: a request failed");
        if self.engine.handle().is_none() {
            return Reply::Error(IpcError::EngineDown {
                reason: self.engine.down_reason(),
            });
        }
        Reply::Error(IpcError::Internal {
            message: format!("{err:#}"),
        })
    }
}

fn local_hostname() -> Option<String> {
    if let Ok(name) = std::env::var("HOARD_DEVICE_NAME") {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if let Ok(raw) = std::fs::read_to_string("/etc/hostname") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    std::env::var("HOSTNAME")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// A self-hosted sign-in is the user's choice, which is what a hold waits for.
///
/// Not a self-hosted sign-out: the app's session going leaves `config.toml`, and
/// freeing that would start the engine on the token the hold exists to keep out.
fn release_hold() {
    if let Err(e) = hoard_agent::credentials::release_hold() {
        tracing::warn!(error = %format!("{e:#}"), "hoardd: couldn't release the self-hosted hold");
    }
}

async fn launch_info(slug: String) -> Reply {
    match tokio::task::spawn_blocking(move || hoard_agent::launch::info(&slug)).await {
        Ok(Ok(info)) => json_payload(&info, |info| Payload::GameLaunch { info }),
        Ok(Err(err)) => internal(err),
        Err(err) => internal(err.into()),
    }
}

fn internal(err: anyhow::Error) -> Reply {
    Reply::Error(IpcError::Internal {
        message: format!("{err:#}"),
    })
}

/// A payload whose type the IPC crate cannot name (see `Payload::Detection`).
fn json_payload<T: serde::Serialize>(
    value: &T,
    wrap: impl FnOnce(serde_json::Value) -> Payload,
) -> Reply {
    match serde_json::to_value(value) {
        Ok(value) => Reply::Ok(wrap(value)),
        Err(err) => internal(err.into()),
    }
}

/// Accepts connections for ever. It does not return (it cannot produce a
/// `Finished`), so `supervise` only restarts it on a panic and `main` kills it by
/// aborting.
pub async fn accept_loop(
    listener: Arc<tokio::sync::Mutex<Listener>>,
    daemon: Arc<Daemon>,
) -> hoard_agent::supervisor::Finished {
    loop {
        let accepted = {
            let mut guard = listener.lock().await;
            guard.accept().await
        };
        match accepted {
            Ok(stream) => {
                let daemon = daemon.clone();
                tokio::spawn(async move {
                    if let Err(err) = serve_connection(stream, daemon).await {
                        tracing::debug!(error = %format!("{err:#}"), "hoardd: connection ended");
                    }
                });
            }
            Err(err) => {
                tracing::warn!(error = %format!("{err:#}"), "hoardd: accept failed");
                // Un accept que falla en bucle (fd agotados) no debe quemar CPU.
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
        }
    }
}

/// Serves one connection: handshake, then requests until the client closes.
pub async fn serve_connection<S>(stream: S, daemon: Arc<Daemon>) -> Result<()>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let (mut reader, mut writer) = tokio::io::split(stream);
    let (out_tx, mut out_rx) = mpsc::channel::<ServerFrame>(OUTBOX);

    // The single writer: responses and pushes go out through here, never in parallel.
    let writer_task = tokio::spawn(async move {
        while let Some(frame) = out_rx.recv().await {
            if let Err(err) = write_frame(&mut writer, &frame).await {
                tracing::debug!(error = %format!("{err:#}"), "hoardd: write failed; dropping the client");
                return;
            }
        }
    });

    // The farewell cannot wait for this client to send something: the loop below is
    // blocked on a read, and the shutdown happens with nobody writing. So it lives in
    // its own task, queueing into the same single writer.
    let farewell_task = tokio::spawn({
        let mut farewell = daemon.farewell.subscribe();
        let out = out_tx.clone();
        async move {
            if let Ok(reason) = farewell.recv().await {
                let _ = out.send(ServerFrame::Goodbye { reason }).await;
            }
        }
    });

    let result = handshake_and_serve(&mut reader, &out_tx, &daemon).await;
    farewell_task.abort();
    drop(out_tx);
    let _ = writer_task.await;
    result
}

async fn handshake_and_serve<R>(
    reader: &mut R,
    out: &mpsc::Sender<ServerFrame>,
    daemon: &Arc<Daemon>,
) -> Result<()>
where
    R: AsyncRead + Unpin,
{
    let first: Option<ClientFrame> = read_frame(reader).await?;
    let Some(ClientFrame::Hello(hello)) = first else {
        // Nothing is served without a handshake: the protocol starts by saying who
        // you are and which version you speak.
        let _ = out
            .send(ServerFrame::Rejected(Rejected {
                reason: "the first frame must be a hello".to_string(),
                daemon_protocol: PROTOCOL_VERSION,
                daemon_version: daemon.version.clone(),
            }))
            .await;
        return Ok(());
    };
    if !accepts(&hello) {
        tracing::warn!(
            client = %hello.client,
            client_protocol = hello.protocol,
            daemon_protocol = PROTOCOL_VERSION,
            "hoardd: rejected a client speaking another protocol"
        );
        let _ = out
            .send(ServerFrame::Rejected(Rejected {
                reason: format!(
                    "this daemon speaks protocol {PROTOCOL_VERSION}, the client speaks {}",
                    hello.protocol
                ),
                daemon_protocol: PROTOCOL_VERSION,
                daemon_version: daemon.version.clone(),
            }))
            .await;
        return Ok(());
    }
    // We are shutting down: the truth this client needs is not "hello", it is
    // "goodbye". Otherwise it would take a departing service for a healthy one and
    // relaunch it the moment it lost the socket.
    if let Some(reason) = daemon.farewell_said() {
        tracing::info!(client = %hello.client, "hoardd: a client connected while stopping; sending the farewell");
        let _ = out
            .send(ServerFrame::Goodbye {
                reason: reason.to_string(),
            })
            .await;
        return Ok(());
    }
    tracing::info!(client = %hello.client, protocol = hello.protocol, "hoardd: client connected");
    out.send(ServerFrame::Welcome(daemon.welcome()))
        .await
        .context("sending the welcome")?;
    daemon.engine.wake_on_client();
    // A desktop from before Slice 8 runs its own automatic mode: ours stands aside
    // for as long as this connection lives.
    let _legacy = daemon.detect.note_client(&hello);

    // Signing up to the push: kept for when the `Subscribe` arrives. `None` until
    // then, so a client that only sends commands pays nothing for it.
    let mut pusher: Option<tokio::task::JoinHandle<()>> = None;
    // Whether this client paints notices at all, and whether it is holding them
    // right now. The flag is shared with the push task, which outlives a re-subscribe;
    // the claim lives here so that a closed connection gives them back.
    let paints = hello.caps.iter().any(|cap| cap == CAP_NOTICES);
    let claimed = Arc::new(AtomicBool::new(false));
    let mut claim: Option<Claim> = None;

    while let Some(frame) = read_frame::<_, ClientFrame>(reader).await? {
        let ClientFrame::Request { id, request } = frame else {
            // A second hello is noise; ignoring it is kinder than hanging up.
            continue;
        };
        match request {
            Request::Shutdown => {
                tracing::info!("hoardd: shutdown requested over IPC");
                let _ = out
                    .send(ServerFrame::Reply {
                        id,
                        reply: Reply::Ok(Payload::Ack),
                    })
                    .await;
                daemon.shutdown.notify_one();
                break;
            }
            Request::Subscribe { since } => {
                // The order matters: the push channel is opened first, then the
                // backlog is read. The other way round, an event happening between the
                // two would appear in neither the backlog nor the push, which is the
                // silent gap this design exists to close.
                let rx = daemon.log.subscribe();
                let mut backlog = daemon.log.since(since.unwrap_or(0));
                backlog.entries.retain(|e| e.event.reaches(&hello.caps));
                let cursor = backlog.cursor;
                if backlog.gap {
                    tracing::info!(
                        requested = since.unwrap_or(0),
                        cursor,
                        "hoardd: a client asked for journal rows we no longer have"
                    );
                }
                let _ = out
                    .send(ServerFrame::Reply {
                        id,
                        reply: Reply::Ok(Payload::Backlog(backlog)),
                    })
                    .await;
                if let Some(old) = pusher.replace(tokio::spawn(push_loop(
                    rx,
                    daemon.detect.subscribe(),
                    notices_for(paints, &daemon.notifier, claimed.clone()),
                    out.clone(),
                    cursor,
                    daemon.log.clone(),
                    hello.caps.clone(),
                ))) {
                    // Re-subscribing replaces the previous subscription; two pushers
                    // per connection would double every event.
                    old.abort();
                }
            }
            Request::ClaimNotices { active } => {
                // A claim with nothing to carry the notices would swallow them.
                let reply = if active && (!paints || pusher.is_none()) {
                    Reply::Error(IpcError::Internal {
                        message: "claiming notices needs the cap and a subscription".to_string(),
                    })
                } else {
                    if active != claim.is_some() {
                        tracing::info!(client = %hello.client, active, "hoardd: notices claimed");
                    }
                    claim = active.then(|| claim.take().unwrap_or_else(|| daemon.notifier.claim()));
                    claimed.store(active, Ordering::Relaxed);
                    Reply::Ok(Payload::Ack)
                };
                if out.send(ServerFrame::Reply { id, reply }).await.is_err() {
                    break;
                }
            }
            other => {
                let reply = daemon.dispatch(other).await;
                if out.send(ServerFrame::Reply { id, reply }).await.is_err() {
                    break;
                }
            }
        }
    }

    if let Some(task) = pusher {
        task.abort();
    }
    Ok(())
}

/// What a connection hears of the notifications.
struct NoticeFeed {
    notices: broadcast::Receiver<Delivery>,
    switches: broadcast::Receiver<NotificationSwitches>,
    list: broadcast::Receiver<()>,
    claimed: Arc<AtomicBool>,
}

/// `None` for a client that does not paint them: it pays nothing, and an older one
/// never meets a frame it would have to skip.
fn notices_for(paints: bool, notifier: &Notifier, claimed: Arc<AtomicBool>) -> Option<NoticeFeed> {
    paints.then(|| NoticeFeed {
        notices: notifier.subscribe_notices(),
        switches: notifier.subscribe_switches(),
        list: notifier.subscribe_list(),
        claimed,
    })
}

impl NoticeFeed {
    /// The next frame for this connection. A delivery for somebody else is skipped
    /// here, which is what keeps it to one screen. Missing one to a lag is fine: it
    /// takes dozens in a burst, and the journal still has the event.
    async fn next(&mut self) -> Option<ServerFrame> {
        loop {
            tokio::select! {
                delivery = self.notices.recv() => match delivery {
                    Ok(delivery) => {
                        let mine = match delivery.to {
                            Way::Claimant => self.claimed.load(Ordering::Relaxed),
                            Way::App => !self.claimed.load(Ordering::Relaxed),
                            Way::System => false,
                        };
                        if mine {
                            return Some(ServerFrame::Notice(delivery.note));
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => return None,
                },
                switches = self.switches.recv() => match switches {
                    Ok(switches) => return Some(ServerFrame::NotificationSwitches(switches)),
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => return None,
                },
                // Lagging is several changes, and one frame says as much.
                changed = self.list.recv() => match changed {
                    Ok(()) | Err(broadcast::error::RecvError::Lagged(_)) => {
                        return Some(ServerFrame::NoticeLogChanged)
                    }
                    Err(broadcast::error::RecvError::Closed) => return None,
                },
            }
        }
    }
}

/// A change to a file, off the async threads, answered with an `Ack`.
async fn acked(change: impl FnOnce() -> anyhow::Result<()> + Send + 'static) -> Reply {
    match tokio::task::spawn_blocking(change).await {
        Ok(Ok(())) => Reply::Ok(Payload::Ack),
        Ok(Err(err)) => internal(err),
        Err(err) => internal(err.into()),
    }
}

/// Do we speak the same protocol? Today it is strict equality. When there is a
/// version 2, this is the place to decide which old versions are still served: the
/// handshake exists precisely so that can be done without the client seeing a parse
/// error.
fn accepts(hello: &Hello) -> bool {
    hello.protocol == PROTOCOL_VERSION
}

/// Forwards new journal rows to the client. It skips what was already in the
/// backlog (by `seq`) and, when the client lags far enough that the channel drops
/// rows, sends it a `Resync` instead of leaving it an invisible gap.
async fn push_loop(
    mut rx: broadcast::Receiver<JournalEntry>,
    mut notes: broadcast::Receiver<ScanNote>,
    mut feed: Option<NoticeFeed>,
    out: mpsc::Sender<ServerFrame>,
    mut cursor: u64,
    log: Arc<EventLog>,
    caps: Vec<String>,
) {
    let mut notes_open = true;
    let mut looks = hoard_agent::looks::subscribe();
    loop {
        tokio::select! {
            // Lagging is several changes, and one frame says as much. It never closes:
            // the sender is the process's.
            changed = looks.recv() => {
                if !matches!(changed, Err(broadcast::error::RecvError::Closed))
                    && out.send(ServerFrame::GameLooksChanged).await.is_err()
                {
                    return;
                }
            }
            frame = async { feed.as_mut()?.next().await }, if feed.is_some() => match frame {
                Some(frame) => {
                    if out.send(frame).await.is_err() {
                        return;
                    }
                }
                None => feed = None,
            },
            entry = rx.recv() => match entry {
                Ok(entry) => {
                    if entry.seq <= cursor {
                        continue;
                    }
                    cursor = entry.seq;
                    if !entry.event.reaches(&caps) {
                        continue;
                    }
                    if out.send(ServerFrame::Event(entry)).await.is_err() {
                        return;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(dropped)) => {
                    let _ = out
                        .send(ServerFrame::Resync {
                            cursor: log.cursor(),
                            dropped,
                        })
                        .await;
                }
                Err(broadcast::error::RecvError::Closed) => return,
            },
            note = notes.recv(), if notes_open => match note {
                Ok(note) => {
                    if out.send(ServerFrame::Scan(note)).await.is_err() {
                        return;
                    }
                }
                // A note missed is a tick of a progress bar; the next one says where
                // the pass is.
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => notes_open = false,
            },
        }
    }
}
