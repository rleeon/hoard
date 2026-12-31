//! Cloud-mode entry point. Invoked by `main` when
//! `database.backend = "postgres"`.

use crate::cloud::{
    abandoned, account_purge, archive,
    auth::{require_active_account, require_cloud_auth, JwksCache},
    auth_mirror, bandwidth, catalog_gc, compress, db, device_prune, discord, dormant, export,
    feedback, incidents, integrity, maintenance, memwatch, notify, polar, pollguard,
    product_events, reconcile,
    routes::{
        admin as admin_routes, blob_dir as blob_dir_routes, blob_proxy, checkout,
        device as device_routes, device_saves, entitlements as ent_routes, events as event_routes,
        feedback as feedback_routes, game_looks, logs as log_routes, me,
        notifications as notification_routes, playtime as playtime_routes, saves,
        sync as sync_routes,
    },
    state::CloudState,
    storage, sync_log_rollup,
};
use crate::config::Config;
use anyhow::Result;
use axum::{
    extract::{DefaultBodyLimit, State},
    http::{header, HeaderValue, Method},
    middleware,
    routing::{get, post},
    Router,
};
use std::{net::SocketAddr, sync::Arc, time::Duration, time::Instant};
use tower_http::cors::CorsLayer;
use tracing::info;

pub async fn run(cfg: Config) -> Result<()> {
    let cloud_cfg = cfg
        .cloud
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("cloud mode requires [cloud] config"))?;

    // On Fly every connection arrives from Fly's proxy, which keeps whatever
    // the client wrote at the left of X-Forwarded-For, so this header is the
    // only way the per-IP limit sees who a request is from. Losing it breaks
    // nothing visible, hence the line. `deploy/fly/fly.toml` sets it, and a
    // test in `config.rs` keeps it there.
    let keyed_on_proxy_header = cfg
        .server
        .rate_limit
        .client_ip_header
        .as_deref()
        .is_some_and(|h| !h.trim().is_empty());
    if cfg.server.rate_limit.enabled && !keyed_on_proxy_header {
        tracing::error!(
            "server.rate_limit.client_ip_header is unset in cloud mode, so the per-IP \
             rate limit cannot see the real client behind the proxy; set \
             HOARD__SERVER__RATE_LIMIT__CLIENT_IP_HEADER=fly-client-ip"
        );
    }

    // 1. Connect Postgres.
    let pool = db::connect(&cfg.database.url, cfg.database.max_connections).await?;
    db::run_migrations(&pool).await?;

    // 2. Prime JWKS cache + schedule refresh.
    let jwks = JwksCache::new(
        cloud_cfg.supabase_jwks_url.clone(),
        cloud_cfg.supabase_audience.clone(),
        if cloud_cfg.supabase_issuer.is_empty() {
            None
        } else {
            Some(cloud_cfg.supabase_issuer.clone())
        },
    )
    .await?;
    jwks.clone()
        .spawn_refresh(Duration::from_secs(cloud_cfg.jwks_refresh_secs));

    // 3. Blob storage: R2, and the Storage Box folder when one is configured.
    let storage = Arc::new(storage::Storage::from_config(cloud_cfg).await?);

    // 4. Wire shared state.
    let state = CloudState {
        pool: pool.clone(),
        config: cfg.clone(),
        jwks,
        storage,
        start_time: Instant::now(),
        events: Arc::default(),
    };

    let in_maintenance = maintenance::active(&cloud_cfg.maintenance_flag);
    if in_maintenance {
        tracing::warn!(
            flag = %cloud_cfg.maintenance_flag,
            "maintenance mode: every route but /v1/health answers 429, background tasks stay off"
        );
    } else {
        spawn_background_tasks(&state);
    }

    // 5. Build routers.
    //
    // `authed_always` needs only a valid token: these routes must work even
    // while the account is frozen (soft-deleted) so the user can see the
    // countdown and reactivate. Everything else is on `authed`, which layers
    // `require_active_account` on top of auth so a scheduled-for-deletion
    // account can't read or write its data during the 30-day grace.

    // Per-device cap on the polling endpoints (see `pollguard`). Attached
    // with `route_layer` so it runs after `require_cloud_auth` and can key
    // by user. Respects the master rate-limit switch.
    let poll_guard = pollguard::PollGuard::new(
        if cfg.server.rate_limit.enabled {
            cfg.server.rate_limit.poll_per_minute
        } else {
            0
        },
        cfg.server.rate_limit.poll_burst,
    );
    let guarded = |class: &'static str| {
        let g = poll_guard.clone();
        middleware::from_fn(move |req, next| pollguard::guard(g.clone(), class, req, next))
    };
    let authed_always = Router::new()
        .route("/v1/me", get(me::get_me).delete(me::delete_me))
        .route("/v1/me/reactivate", post(me::reactivate_me))
        // It goes with the always-on routes rather than the guarded ones:
        // accepting the Terms is the first thing a client does on sign-in, and it
        // has to be able to even with the rest of the account frozen.
        .route("/v1/me/terms", get(me::get_terms).post(me::accept_terms))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            require_cloud_auth,
        ));

    let authed = Router::new()
        .route(
            "/v1/me/export",
            get(me::get_export_status).post(me::create_export_job),
        )
        // Per-user cap on stored versions per save (prunes immediately).
        .route(
            "/v1/me/max-versions",
            axum::routing::put(me::set_max_versions),
        )
        .route(
            "/v1/me/max-save-size",
            axum::routing::put(me::set_max_save_size),
        )
        // POST rather than PUT: the browser calls it, and CORS here allows
        // GET, POST and DELETE only.
        .route("/v1/me/offers", post(me::set_offers))
        .route(
            "/v1/devices",
            get(me::list_devices).route_layer(guarded("devices")),
        )
        // Presence keepalive for the Eye panel. Lives off the `/devices/{id}`
        // param path on purpose: matchit 0.7 (axum 0.7) panics on a static
        // segment colliding with a param at the same position, the same caveat
        // as `/saves/cas` below.
        .route(
            "/v1/presence/heartbeat",
            post(me::heartbeat).route_layer(guarded("heartbeat")),
        )
        .route("/v1/devices/{id}", axum::routing::delete(me::delete_device))
        .route(
            "/v1/device-saves",
            get(device_saves::others)
                .put(device_saves::report)
                .route_layer(guarded("device-saves")),
        )
        .route(
            "/v1/game-looks",
            get(game_looks::get)
                .put(game_looks::put)
                .route_layer(guarded("game-looks")),
        )
        // Operator broadcasts for the bell panel. List is read-only; the
        // dismiss endpoint records a per-user, cross-device dismissal (see
        // cloud/routes/notifications.rs).
        .route(
            "/v1/notifications",
            get(notification_routes::list).route_layer(guarded("notifications")),
        )
        .route(
            "/v1/notifications/{id}/dismiss",
            post(notification_routes::dismiss),
        )
        .route("/v1/cloud/checkout", post(checkout::create_checkout))
        // Phone confirms a CLI pairing. Authed: mints a session for *this*
        // signed-in user and hands it to the waiting headless device.
        .route("/v1/cloud/device/approve", post(device_routes::approve))
        .route("/v1/cloud/entitlements", get(ent_routes::get_entitlements))
        .route(
            "/v1/cloud/features/{feature}/activate",
            post(ent_routes::activate_feature),
        )
        .route("/v1/cloud/saves", post(saves::legacy_upload_gone))
        // Content-addressed init lives off the `/saves/{save_id}` param path on
        // purpose: matchit 0.7 (axum 0.7) panics on a static `/saves/cas`
        // colliding with the `:save_id` param at the same position.
        .route("/v1/cloud/cas/init", post(saves::cas_init))
        .route(
            "/v1/cloud/saves/{save_id}",
            axum::routing::delete(saves::delete_save).patch(saves::rename_save),
        )
        // "Caja negra": archive a game to free quota immediately (frozen,
        // downloadable for 7 days, then purged), and reactivate it (re-upload
        // from local) after upgrading.
        .route(
            "/v1/cloud/saves/{save_id}/archive",
            post(archive::archive_handler),
        )
        .route(
            "/v1/cloud/saves/{save_id}/reactivate",
            post(archive::reactivate_handler),
        )
        // Per-game freeable footprint + quota figures, for the "free space"
        // dialog.
        .route("/v1/cloud/storage/games", get(archive::storage_games))
        .route(
            "/v1/cloud/saves/{save_id}/versions",
            get(saves::list_versions),
        )
        .route("/v1/cloud/version-counts", get(saves::version_counts))
        .route(
            "/v1/cloud/saves/{save_id}/max-versions",
            get(saves::get_save_max_versions).put(saves::set_save_max_versions),
        )
        .route(
            "/v1/cloud/saves/{save_id}/versions/{version}",
            axum::routing::delete(saves::delete_version).patch(saves::mark_version),
        )
        .route(
            "/v1/cloud/saves/{save_id}/versions/{version}/commit",
            post(saves::legacy_upload_gone),
        )
        .route(
            "/v1/cloud/saves/{save_id}/versions/{version}/cas/commit",
            post(saves::cas_commit),
        )
        .route(
            "/v1/cloud/saves/{save_id}/versions/{version}/manifest",
            get(saves::version_manifest).post(saves::pick_from_manifest),
        )
        .route(
            "/v1/cloud/saves/{save_id}/versions/{version}/download",
            get(saves::download),
        )
        .route(
            "/v1/cloud/sync",
            get(sync_routes::manifest).route_layer(guarded("sync")),
        )
        // Save-landed push for the other devices of the account. Replaces
        // Supabase Realtime on `saves`, which cannot see a database it does
        // not host.
        .route("/v1/events", get(event_routes::stream))
        // The admin panel's metrics functions. Whether the caller may read
        // them is decided inside each function.
        .route("/v1/admin/rpc/{name}", post(admin_routes::rpc))
        .route("/v1/admin/feedback/file", post(feedback_routes::admin_file))
        .route("/v1/admin/ai/answer", post(admin_routes::ai_answer))
        .route(
            "/v1/cloud/playtime",
            get(playtime_routes::aggregate).post(playtime_routes::upload),
        )
        // Client diagnostic-log ingest (INFO+ only). Smaller body cap than
        // save uploads, applied per route.
        .route(
            "/v1/cloud/logs",
            post(log_routes::ingest).layer(axum::extract::DefaultBodyLimit::max(
                crate::routes::logs::MAX_BATCH_BYTES,
            )),
        )
        // Bottom-up: `require_cloud_auth` (outer) runs first and inserts the
        // `CloudUser`, then `require_active_account` (inner) reads it and 403s
        // frozen accounts.
        .layer(middleware::from_fn_with_state(
            state.clone(),
            require_active_account,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            require_cloud_auth,
        ));

    let public = Router::new()
        .route("/v1/webhooks/polar", post(polar::handle))
        // Device pairing for browserless CLI login. Unauthenticated: the CLI
        // has no session yet and is keyed by the secret `device_code`. `start`
        // opens a pairing, `poll` collects the minted session once approved.
        .route("/v1/cloud/device/start", post(device_routes::start))
        .route("/v1/cloud/device/poll", post(device_routes::poll))
        // Decompressing blob download proxy: the HMAC token in the path is
        // the auth, same trust model as a presigned URL.
        .route("/v1/cloud/blob/{token}", get(blob_proxy::download))
        // Stop one repeating service email, from the link inside it. The token
        // in the body is the credential, same trust model as the blob proxy
        // above: asking someone in their mail client to sign in first would
        // make the link pointless.
        .route("/v1/notices/mute", post(notification_routes::mute))
        // The refusal of the offers inside those emails, from their footer.
        // Same token-only trust model, and required to be one step.
        .route(
            "/v1/notices/no-offers",
            post(notification_routes::no_offers),
        )
        // Hoard-help. Open on purpose: self-hosted installs have no account
        // here. The token, when there is one, is read inside `create`.
        .route("/v1/feedback", post(feedback_routes::create))
        .route(
            "/v1/feedback/{id}/files/{idx}",
            axum::routing::put(feedback_routes::upload).layer(DefaultBodyLimit::disable()),
        )
        .route(
            "/v1/feedback/{id}/complete",
            post(feedback_routes::complete),
        )
        // Health is *also* available unauthed in cloud mode so Fly can probe it.
        .route("/v1/health", get(cloud_health));

    // Browser CORS: the marketing site (hoard.services) and the account
    // page fetch this API cross-origin. Without these headers the browser
    // blocks reading the response even on a healthy 200, which is what made
    // the status dot read "degraded". No cookies, since auth is a Bearer token,
    // so credentials stay off.
    let cors = CorsLayer::new()
        .allow_origin([
            HeaderValue::from_static("https://hoard.services"),
            HeaderValue::from_static("http://localhost:5173"),
            HeaderValue::from_static("http://localhost:4173"),
            // tools/serve-dashboard.sh, the admin panel.
            HeaderValue::from_static("http://127.0.0.1:8787"),
        ])
        .allow_methods([Method::GET, Method::POST, Method::DELETE])
        .allow_headers([header::AUTHORIZATION, header::ACCEPT, header::CONTENT_TYPE]);

    let mut app = Router::new()
        .merge(public)
        .merge(authed_always)
        .merge(authed)
        .with_state(state.clone())
        // The self-hosted router has always set this (`main.rs`, derived from
        // `max_snapshot_size_mb`); the cloud one never did, so it ran on axum's
        // 2 MB default. That is not a limit on save *bytes*, which go straight
        // to R2 over a presigned PUT and never cross this process, but on the
        // `cas/init` manifest, which carries one JSON entry per file: path, its
        // 64-char sha256, size, mtime. At roughly 170 bytes an entry, 2 MB runs
        // out at ~12k files.
        //
        // A save that trips it can never land, and the failure reads as
        // anything but the truth: the extractor's 413 has a plain-text body, so
        // a client that expects Hoard's JSON parses zeros out of it and reports
        // "exceeds the server's per-save size limit", a per-save cap that
        // never ran, on a plan that was never consulted. Our first Pro user
        // spent a day watching Project Zomboid (one file per map chunk, tens of
        // thousands of them) retry hourly against that, upgrading mid-way in
        // the belief that a bigger plan would clear it.
        //
        // 32 MB is ~200k files, well past any real save, and stays under
        // Cloudflare's 100 MB request ceiling on the way in. Not higher: the
        // whole body is buffered and deserialized into owned Strings on a
        // 512 MB machine, so the headroom above is memory, not generosity.
        // `/v1/cloud/logs` keeps its own smaller cap, since a route-level limit is
        // applied inside this one and wins.
        .layer(DefaultBodyLimit::max(32 * 1024 * 1024))
        .layer(crate::compression::json_only())
        // Counts every 5xx by what it was doing (upload, download, delete),
        // for the Discord status embed. After routing, so it sees the route
        // template rather than a path full of ids.
        .layer(middleware::from_fn(incidents::track));
    if in_maintenance {
        app = app.layer(middleware::from_fn(maintenance::guard));
    }

    // Per-IP rate limiting. Keys on `server.rate_limit.client_ip_header`
    // (`fly-client-ip` on Fly) when set, otherwise on the client address
    // through `server.trusted_proxies`, falling back to the connection peer,
    // which the `into_make_service_with_connect_info` below provides.
    //
    // Inside CORS, not outside it. Layers apply from the inside out, so with the
    // limiter outermost its 429s went out with no CORS headers: it short-circuits
    // before reaching the layer that adds them. A browser cannot read a response
    // like that, not even its status code (the web only sees "network error"), so
    // any 429 was undiagnosable from the client at exactly the moment knowing
    // matters most. With CORS outside, the preflight is answered by CORS (and
    // stops counting against the budget, which is also right) and the 429 arrives
    // readable.
    let (trusted_proxies, bad_proxies) =
        crate::clientip::TrustedProxies::parse(&cfg.server.trusted_proxies);
    for bad in &bad_proxies {
        tracing::warn!(
            entry = %bad.entry,
            why = bad.why,
            "server.trusted_proxies: ignoring an entry that isn't an address or CIDR"
        );
    }
    if let Some(rl) = crate::ratelimit::layer(&cfg.server.rate_limit, &trusted_proxies) {
        info!(
            per_second = cfg.server.rate_limit.per_second,
            burst = cfg.server.rate_limit.burst,
            "rate limiting enabled"
        );
        app = app.layer(rl);
    }

    // The Storage Box's side of the blob links, merged after the limiter so it
    // never sees them: one sync PUTs a blob per changed file, hundreds from one
    // address in a few seconds, which R2 took without blinking. Every link was
    // minted behind the limiter and the bandwidth window already, and its token
    // is the credential. Nor the 32 MB body cap, which the merge also skips:
    // a blob can be gigabytes, and it streams to disk without being held.
    let mut objects = Router::new()
        .route(
            "/v1/cloud/obj/{token}",
            get(blob_dir_routes::get).put(blob_dir_routes::put),
        )
        .with_state(state.clone())
        .layer(middleware::from_fn(incidents::track));
    if in_maintenance {
        objects = objects.layer(middleware::from_fn(maintenance::guard));
    }
    let app = app.merge(objects).layer(cors);

    let addr: SocketAddr = format!("{}:{}", cfg.server.host, cfg.server.port).parse()?;
    info!(%addr, "cloud mode listening");
    let listener = tokio::net::TcpListener::bind(addr).await?;

    // Either signal drains the listener: an operator's ctrl-c, or the memory
    // watchdog deciding the machine needs turning over.
    let (bounce_tx, bounce_rx) = tokio::sync::watch::channel(false);
    memwatch::spawn(bounce_tx, cloud_cfg.memwatch_trip_fraction);

    let events = state.events.clone();
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => info!("received ctrl-c, shutting down"),
            _ = memwatch::bounce_requested(bounce_rx) => {
                info!("memory watchdog asked for a bounce, draining")
            }
        }
        events.close_all();
    })
    .await?;

    // A drain the watchdog asked for has to exit non-zero: Fly restarts on
    // failure, and a clean exit would leave the machine stopped until the next
    // request happened to wake it.
    if memwatch::bouncing() {
        tracing::error!("drained after the memory trip point, exiting for restart");
        std::process::exit(1);
    }
    Ok(())
}

/// Every sweeper and worker the server runs besides answering requests. All of
/// them write to the database or to R2, which is why maintenance mode starts
/// none of them.
fn spawn_background_tasks(state: &CloudState) {
    let pool = &state.pool;

    // Half-written blobs in the Storage Box's `.tmp`, left by PUTs that died
    // midway. Nothing else ever looks in there.
    if state.storage.dir().is_some() {
        let state = state.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(6 * 3600));
            loop {
                tick.tick().await;
                let Some(dir) = state.storage.dir() else {
                    return;
                };
                match dir.sweep_tmp().await {
                    Ok(0) => {}
                    Ok(n) => tracing::info!(files = n, "blob dir: swept stale uploads"),
                    Err(e) => tracing::warn!(error = %e, "blob dir: tmp sweep failed"),
                }
            }
        });
    }

    // Bandwidth bucket cleanup. 10-minute cadence is far below the
    //     1-hour cutoff, so a missed tick after a deploy can't let the
    //     table grow more than ~1.5h before the next run trims it back.
    //     Spawned as a detached task: failures just `warn!` and the
    //     next tick retries; not worth crashing the server over.
    {
        let pool = pool.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(600));
            // The first tick fires immediately; skip it so we don't double
            // up with startup work.
            tick.tick().await;
            loop {
                tick.tick().await;
                match bandwidth::cleanup_old(&pool).await {
                    Ok(n) if n > 0 => {
                        tracing::debug!(rows = n, "bandwidth: cleaned old buckets");
                    }
                    Ok(_) => {}
                    Err(e) => {
                        tracing::warn!(error = %e, "bandwidth: cleanup failed");
                    }
                }
            }
        });
    }

    // Client-log retention. Diagnostic logs are kept 14 days; an hourly
    //     sweep deletes anything older. Detached task: failures `warn!` and
    //     the next tick retries.
    //
    //     The `EXEMPT_TARGETS` live 180 days rather than 14. They are not
    //     diagnostics: they are the two signals collected on purpose (detection
    //     contradictions and Hoard Screen usage) and the two questions they
    //     answer are longitudinal ("is detection getting better?", "is overlay
    //     use growing?"). With the short prune the panel showed a rolling
    //     two-week window and passed it off as the total, which is the worst way
    //     to be wrong: no error, no gap, and the trend erased. Volume is not the
    //     problem, at a couple of rows per session against the
    //     ~15.000 de log corriente.
    //
    //     What the local AI models decided (`AI_TARGET`) carries folder
    //     listings, and goes at 90 days: long enough to judge a model and train
    //     the next one.
    //
    //     The folders people pick by hand (`PERMANENT_VERDICTS`) are never
    //     pruned: each one is a game's real save location, told to us by the
    //     person who knows, and the raw material for filling the catalogue's
    //     gaps. A row or two per user, ever.
    {
        let pool = pool.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(3600));
            tick.tick().await; // skip the immediate first tick
            loop {
                tick.tick().await;
                let res = sqlx::query(
                    "DELETE FROM client_logs
                      WHERE received_at < now() - interval '14 days'
                        AND NOT (target = ANY($1) AND target <> $4
                                 AND received_at > now() - interval '180 days')
                        AND NOT (target = $4 AND received_at > now() - interval '90 days')
                        AND NOT (target = $2 AND fields->>'verdict' = ANY($3))",
                )
                .bind(hoard_core::wire::EXEMPT_TARGETS)
                .bind(hoard_core::wire::TELEMETRY_TARGET)
                .bind(PERMANENT_VERDICTS)
                .bind(hoard_core::wire::AI_TARGET)
                .execute(&pool)
                .await;
                match res {
                    Ok(r) if r.rows_affected() > 0 => {
                        tracing::debug!(rows = r.rows_affected(), "client logs: pruned expired");
                    }
                    Ok(_) => {}
                    Err(e) => {
                        tracing::warn!(error = %e, "client logs: prune failed");
                    }
                }
            }
        });
    }

    // Hard-purge of soft-deleted accounts past their 30-day grace. Daily
    //     cadence; deletes R2 objects then cascades the DB rows. Detached like
    //     the sweepers above.
    account_purge::spawn(state.clone());
    // Free accounts nobody uses: warned at two months, deleted at three. Only
    // counts until `cloud.dormant_mode` and `cloud.dormant_effective_on` say
    // otherwise.
    dormant::spawn(state.clone());
    // Picks up after uploads that started and never committed: their manifest
    // rows, and the blobs they left in the bucket with nothing referencing them.
    abandoned::spawn(state.clone());
    // Read-only audit of blob refcounts and quota against the manifest. Never
    // repairs: it raises an incident and names the accounts.
    integrity::spawn(state.clone());
    // Bucket against `cloud_blobs`: counts objects nothing owns and live rows
    // whose object is gone. Deletes only with `cloud.reconcile_delete`.
    reconcile::spawn(state.clone());
    // Manifest catalogue entries no version points at. Deletes only with
    // `cloud.catalog_gc_delete`.
    catalog_gc::spawn(state.clone());

    // Fulfils `export_jobs` rows: builds the ZIP, uploads to R2, emails the
    // link, and expires old exports.
    export::spawn(state.clone());

    // At-rest blob compression sweep (no-op unless `[cloud.compression]`
    // enables it). Rewrites old raw blobs as zstd in place; quota and
    // everything user-visible keep counting raw bytes.
    compress::spawn(state.clone());

    // Discord status channel: keeps one embed in step with this instance's
    // health. No-op unless `[cloud.discord]` carries a token and a channel.
    discord::spawn(state.clone());

    // Hard-purge of archived games ("caja negra") past their 7-day grace:
    //     deletes the save rows and GCs the frozen R2 blobs whose window
    //     elapsed. Daily cadence, detached like the sweepers above.
    archive::spawn(state.clone());

    // Service email housekeeping on the same daily cadence: re-arms the
    // notices of accounts that are no longer full, and warns the owner of an
    // archived game a few days before the sweep above deletes it.
    notify::spawn_daily(state.clone());

    // Give back the slots of machines nobody has switched on in 90 days. Has to
    // run before the device allowance is ever enforced, or a dead laptop holds
    // a slot nobody can free.
    device_prune::spawn(state.clone());

    // Hoard-help: drops reports past 90 days, uploads that never finished, and
    // the address hashes once the throttle is done with them.
    feedback::spawn(state.clone());

    // Product events past their two years.
    product_events::spawn(state.clone());

    // sync_log rows past 60 days, folded into one per account, day and kind.
    sync_log_rollup::spawn(state.clone());

    // The sync poll's change log, down to one row per account.
    super::routes::sync::spawn_prune(pool.clone());

    // Device-pairing sweep. Approved/expired rows are deleted inline on
    //     poll, but a pairing that's started and never polled (or approved and
    //     never collected) would linger. Drop anything past its expiry every
    //     10 minutes. Detached like the sweepers above.
    {
        let pool = pool.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(600));
            tick.tick().await; // skip the immediate first tick
            loop {
                tick.tick().await;
                let res = sqlx::query("DELETE FROM device_pairings WHERE expires_at < now()")
                    .execute(&pool)
                    .await;
                match res {
                    Ok(r) if r.rows_affected() > 0 => {
                        tracing::debug!(
                            rows = r.rows_affected(),
                            "device pairings: pruned expired"
                        );
                    }
                    Ok(_) => {}
                    Err(e) => tracing::warn!(error = %e, "device pairings: prune failed"),
                }
            }
        });
    }

    // Copies the Supabase Auth account list into auth.users when the database
    // is not Supabase's, for the admin metrics.
    auth_mirror::spawn(state.clone());
}

async fn cloud_health(State(state): State<CloudState>) -> axum::Json<HealthBody> {
    // Reaching this handler means the server process is up. "degraded" is
    // reserved for "up but a dependency is failing", here meaning Postgres. If the
    // process itself were down the request wouldn't connect at all, which the
    // client reads as a hard outage (red), not degraded (amber).
    //
    // The DB probe is bounded by a 2s timeout: Fly's health check hits this
    // endpoint every 15s with a 5s budget, so a hung Postgres must never make
    // the handler block past that, or Fly would crash-loop a machine
    // that a restart can't fix. Timeout or error → degraded.
    let db_ok = matches!(
        tokio::time::timeout(
            Duration::from_secs(2),
            sqlx::query("SELECT 1").execute(&state.pool),
        )
        .await,
        Ok(Ok(_))
    );
    axum::Json(HealthBody {
        status: if db_ok { "ok" } else { "degraded" },
        version: env!("CARGO_PKG_VERSION"),
        mode: "cloud",
        blob_zstd: true,
        blob_patch: crate::cloud::patches::enabled(&state),
        blob_encodings: crate::cloud::patches::advertised_encodings(&state),
        save_version_cap: true,
        version_counts: true,
        version_marks: true,
        save_places: true,
        game_looks: true,
        manifest_pick: true,
        log_min_level: "warn",
        ai_decisions: true,
    })
}

/// Telemetry verdicts kept for good: the save folders users chose by hand
/// (`hoard_agent::telemetry::{manual_added, manual_path, repointed}`).
const PERMANENT_VERDICTS: &[&str] = &["manual_added", "manual_path", "repointed"];

#[derive(serde::Serialize)]
struct HealthBody {
    status: &'static str,
    version: &'static str,
    mode: &'static str,
    /// Minimum log level cloud accepts for client-log ingest: WARN. The
    /// client reads this on connect and filters at source. Los
    /// `EXEMPT_TARGETS` (detection contradictions and Screen telemetry) are
    /// exempt on both sides.
    log_min_level: &'static str,
    /// The log route stores what the local AI models decided
    /// (`hoard_core::wire::AI_TARGET`). A client that does not read this keeps
    /// them instead of sending them to a server that would drop them.
    ai_decisions: bool,
    /// This server understands `zstd` in the `cas/commit` body and records the
    /// encoding it is told about. Without it a client must not compress: the
    /// bytes would be stored compressed under the raw sha with nothing saying
    /// so, and the version would never restore again.
    blob_zstd: bool,
    /// This server stores patch blobs (see `cloud::patches`); whether an
    /// account may send them is up to `cas_init`.
    blob_patch: bool,
    /// Client-side encodings this server accepts and stores verbatim.
    blob_encodings: Vec<String>,
    /// Saves carry a cap of their own (`/v1/cloud/saves/{id}/max-versions`),
    /// and one created by an app that sends `initial_version_cap` starts there
    /// once `cloud.save_version_cap_default` is on.
    /// The app shows the control only when this is here.
    save_version_cap: bool,
    /// `/v1/cloud/version-counts` is here; without it the Panel asks
    /// `list_versions` once per save.
    version_counts: bool,
    /// Versions can be secured, kept at the top and named (`saves::mark_version`).
    version_marks: bool,
    /// Machines report where they keep each save (`routes::device_saves`).
    save_places: bool,
    /// The names and pictures picked for games travel (`routes::game_looks`).
    game_looks: bool,
    /// A restore can ask for just the files it lacks (`saves::pick_from_manifest`).
    manifest_pick: bool,
}
