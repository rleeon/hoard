//! Playtime: real hours played, attributed by local day.
//!
//! The agent's process poll ([`crate::agent::process_poll`]) already knows which
//! tracked saves have their game process alive on each tick. This module
//! accumulates that time: every tick it adds the elapsed interval to the games
//! still alive, grouped by local day and by game. It is the source of truth for
//! "hours played" that the recap consumes through `list_playtime`, and the data
//! is entirely local; nothing leaves the machine.
//!
//! One clock runs while anything is being played: the instant up to which time has
//! been counted (`counted_to`, in memory only). Each tick adds the whole seconds
//! since then to every game that was alive on the last tick and still is, once to
//! the day, and moves the clock by as many. The clock is shared so that the day is
//! real time: two games open for an hour are an hour each and one hour of the day.
//! A game's final tail, at most one poll interval, is not counted, which is a
//! bounded error and irrelevant at the scale of hours. The step is capped
//! (`max_step_secs`) so a suspend and resume does not count hours of a sleeping
//! machine as play time.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, RwLock};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// The games the user asked not to count ([`crate::state::CliState::uncounted`]).
/// The service sets it on start and on every reload, and the tick leaves these
/// games out before accruing: the switch on a game's page stops its hours
/// whether it has a save here, only hours, or is a Steam game nobody tracks.
/// Before 13-12-2026 the set only kept hours-only slots from being created,
/// so switching off a game with a save changed nothing.
static EXCLUDED: LazyLock<RwLock<HashSet<String>>> = LazyLock::new(Default::default);

/// Replaces the set of games not to count.
pub fn set_excluded(slugs: HashSet<String>) {
    *EXCLUDED.write().unwrap_or_else(|e| e.into_inner()) = slugs;
}

/// True when the user switched `slug` off; its time is not accrued.
pub fn is_excluded(slug: &str) -> bool {
    EXCLUDED
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .contains(slug)
}

/// This machine's offset from UTC at `at`. Asked for every step: the service runs
/// for weeks, across clock changes and trips.
#[cfg(unix)]
fn local_offset_at(at: time::OffsetDateTime) -> time::UtcOffset {
    // `time` refuses to answer once there are threads, because another could be
    // changing `TZ` meanwhile. Nothing here changes it.
    let secs = at.unix_timestamp() as libc::time_t;
    // SAFETY: `tm` is plain data that `localtime_r` fills in, and both pointers
    // outlive the call. `tzset` only rereads the system's time zone.
    let offset = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        tzset();
        (!libc::localtime_r(&secs, &mut tm).is_null()).then_some(tm.tm_gmtoff)
    };
    offset
        .and_then(|s| time::UtcOffset::from_whole_seconds(s as i32).ok())
        .unwrap_or(time::UtcOffset::UTC)
}

// `libc` leaves it out on some systems. `localtime_r` alone keeps the zone it saw
// first.
#[cfg(unix)]
extern "C" {
    fn tzset();
}

/// This machine's offset from UTC at `at`. Asked for every step: the service runs
/// for weeks, across clock changes and trips.
#[cfg(windows)]
fn local_offset_at(at: time::OffsetDateTime) -> time::UtcOffset {
    time::UtcOffset::local_offset_at(at).unwrap_or(time::UtcOffset::UTC)
}

/// The `YYYY-MM-DD` local day key for an epoch-ms instant. It uses the same local
/// clock as the UI (same machine), so the buckets line up with the heatmap's
/// per-day binning.
fn local_day_key(now_ms: u64) -> String {
    let at = time::OffsetDateTime::from_unix_timestamp((now_ms / 1000) as i64)
        .unwrap_or(time::OffsetDateTime::UNIX_EPOCH);
    let d = at.to_offset(local_offset_at(at)).date();
    format!("{:04}-{:02}-{:02}", d.year(), u8::from(d.month()), d.day())
}

#[cfg(test)]
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Playtime buckets persisted to disk, plus the clock in memory.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PlaytimeStore {
    /// Local day `YYYY-MM-DD` to seconds played that day, at anything. Less than its
    /// games add up to when two were open at once; files from 2.0.0 and earlier counted
    /// that time once per game, and nothing in them tells how much it was.
    #[serde(default)]
    days: BTreeMap<String, u64>,
    /// `game_slug` to seconds played, accumulated over all time.
    #[serde(default)]
    by_game: BTreeMap<String, u64>,
    /// The cross breakdown of day to (`game_slug` to seconds): what was played
    /// each day, and at what. A newer field, only filled in from here on, so for
    /// older days the sum of its games can be less than `days[day]` (see
    /// [`Self::upload_rows`], which adds a remainder row to balance it).
    #[serde(default)]
    daily_by_game: BTreeMap<String, BTreeMap<String, u64>>,
    /// `game_slug` to the latest epoch-ms instant accrued for that game, so
    /// "Recent" ordering and relative labels know the exact session time.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    last_played_ms: BTreeMap<String, u64>,
    /// Seconds played, accumulated over all time.
    #[serde(default)]
    total_secs: u64,

    /// Memory only: the games alive on the last tick.
    #[serde(skip)]
    live: BTreeSet<String>,
    /// Memory only: the instant (epoch-ms) up to which `live` has been counted.
    #[serde(skip)]
    counted_to: u64,
    #[serde(skip)]
    dirty: bool,
    #[serde(skip)]
    last_flush_ms: u64,

    /// In memory only: this store was read from a file that existed.
    ///
    /// It tells "this machine has played nothing" from "this machine does not know
    /// what it has played". They look the same, both being an empty store, and
    /// they are not: the second happens when the file is missing, and then the
    /// hours are somewhere else, or gone, rather than being zero.
    ///
    /// The difference matters because the server replaces this device's rows with
    /// whatever we send. Uploading an empty one without knowing whether it is
    /// genuinely empty is how a history gets lost: see [`Self::is_authoritative`].
    #[serde(skip)]
    from_disk: bool,

    /// This history starts midway: the store was born empty, or in place of a file
    /// nobody could read. It goes in the file because the file outlives the
    /// process. Read back without it, a store one session old passed for this
    /// machine's whole past, and the server dropped every day it did not mention.
    /// Files from before 2.0 do not carry it and count as whole.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    partial: bool,
}

/// The serialisable shape the `list_playtime` command returns to the UI.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PlaytimeSummary {
    pub days: BTreeMap<String, u64>,
    pub by_game: BTreeMap<String, u64>,
    /// The cross breakdown of day to (`game_slug` to seconds): what was played
    /// each day and for how long. Feeds the recap's per-day detail (a click on a
    /// square).
    #[serde(default)]
    pub daily_by_game: BTreeMap<String, BTreeMap<String, u64>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub last_played_ms: BTreeMap<String, u64>,
    pub total_secs: u64,
}

/// One atomic row of play time to upload to the cloud: "this day, this game, this
/// many seconds". The server upserts them by `(user_id, device_fp, day,
/// game_slug)`. The recap reads the aggregate back.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaytimeRow {
    pub day: String,
    pub game_slug: String,
    pub secs: u64,
}

impl PlaytimeStore {
    /// The store's path for the active sync context (the signed-in account or
    /// self-hosted server). Each account has its own history, just as the `saves`
    /// live in `contexts/<id>.json`, so one account's recap does not show, or
    /// upload, another's hours on the same machine.
    pub fn default_path() -> Result<PathBuf> {
        Self::path_for_context(&crate::state::current_context_id())
    }

    /// The store's path for a given context: `playtime/<ctx>.json`.
    pub fn path_for_context(ctx: &str) -> Result<PathBuf> {
        Ok(crate::config::CliConfig::state_dir()?
            .join("playtime")
            .join(format!("{ctx}.json")))
    }

    /// The path of the pre-partition monolithic file (one global history for the
    /// machine). Only used to migrate it once into the active context.
    fn legacy_path() -> Result<PathBuf> {
        Ok(crate::config::CliConfig::state_dir()?.join("playtime.json"))
    }

    /// Adopts the pre-partition monolithic `playtime.json`, once.
    ///
    /// Before 1.0 the recap's history lived in a single global file for the
    /// machine. When the sync state was partitioned per account
    /// (`contexts/<id>.json`) playtime was left out, so every account that opened
    /// the recap saw, and re-uploaded, the whole machine's history. On the first
    /// start after the update we move that legacy file into the *active* context
    /// (the account signed in at boot, which is the user's main one): their recap
    /// survives and any other account starts from an empty, uncontaminated
    /// history.
    ///
    /// Idempotent through `fs::rename`: once the legacy file is gone the call does
    /// nothing, so it can never be re-adopted into another context on a later
    /// switch. If the active context somehow already had its own file, which it
    /// should not on a first update, the legacy one is set aside as `.bak` rather
    /// than overwriting it.
    pub fn migrate_legacy_into_current_context() -> Result<()> {
        let legacy = Self::legacy_path()?;
        if !legacy.exists() {
            return Ok(());
        }
        // Don't bury the history in the signed-out `default` bucket, where no
        // account would ever surface it. Wait until a real context (a cloud
        // account or a self-hosted server) is active; the agent re-runs this
        // after login, and the recap commands run it too.
        let ctx = crate::state::current_context_id();
        if ctx == "default" {
            return Ok(());
        }
        let target = Self::path_for_context(&ctx)?;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        if target.exists() {
            // The active context already has its own playtime, so we do not
            // overwrite it. The legacy file is set aside so it stops being adopted
            // on future switches.
            let bak = legacy.with_extension("pre-partition.bak");
            let _ = std::fs::rename(&legacy, &bak);
            return Ok(());
        }
        std::fs::rename(&legacy, &target)
            .with_context(|| format!("adopting legacy playtime into {}", target.display()))?;
        Ok(())
    }

    /// Loads the store; a missing or corrupt file produces an empty one (hours
    /// can be accumulated again, they are not critical).
    ///
    /// That empty one is marked NOT authoritative; see [`Self::from_disk`].
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<Self>(&text) {
                Ok(mut store) => {
                    store.from_disk = true;
                    store
                }
                Err(e) => {
                    // Broken JSON is not "zero hours": it is a history we cannot
                    // read. We carry on with an empty store so time can still
                    // accumulate, but with no right to delete anything server-side.
                    tracing::warn!(
                        error = %e,
                        path = %path.display(),
                        "playtime: store unreadable; carrying on without it, but it will not be declared authoritative"
                    );
                    Self::newborn()
                }
            },
            Err(_) => Self::newborn(),
        }
    }

    fn newborn() -> Self {
        Self {
            partial: true,
            ..Self::default()
        }
    }

    /// Can this store speak for this machine's past?
    ///
    /// Only if it came off a file that could be read and has been there since the
    /// beginning, not one that replaced a lost one ([`Self::partial`]). A newborn store,
    /// from a clean install, a deleted `AppData` or a new account, knows nothing
    /// about the earlier days, so the server must not take its silence for "those
    /// days did not happen".
    ///
    /// This is the client half of the fix; the other half is in the `/v1/playtime`
    /// route, which without this flag only deletes the days the upload mentions.
    pub fn is_authoritative(&self) -> bool {
        self.from_disk && !self.partial
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        let text = serde_json::to_string_pretty(self).context("serializing playtime store")?;
        std::fs::write(path, text).with_context(|| format!("writing {}", path.display()))?;
        Ok(())
    }

    /// Accumulates time for the games alive this tick, by `game_slug`: a game with
    /// two folders is one game, and its hours counted double up to 2.0.0.
    /// `max_step_secs` caps the step, which is the suspend-and-resume guard.
    pub fn accrue(&mut self, running: BTreeSet<String>, now: u64, max_step_secs: u64) {
        // A game seen for the first time gets nothing: we do not know how long it had
        // been alive before we saw it.
        let playing: Vec<&String> = running.intersection(&self.live).collect();
        if playing.is_empty() {
            self.live = running;
            self.counted_to = now;
            return;
        }
        let gap = now.saturating_sub(self.counted_to) / 1000;
        let secs = gap.min(max_step_secs);
        // The part of a second left over waits for the next tick. The poll never
        // lands on whole seconds, and dropping it took a quarter off every
        // session until 25-12-2026. What a capped step leaves out was sleep, and
        // a clock set back starts again from where it is.
        self.counted_to = if gap > max_step_secs || now < self.counted_to {
            now
        } else {
            self.counted_to + secs * 1000
        };
        if secs > 0 {
            let day = local_day_key(now);
            for slug in playing {
                *self.by_game.entry(slug.clone()).or_insert(0) += secs;
                *self
                    .daily_by_game
                    .entry(day.clone())
                    .or_default()
                    .entry(slug.clone())
                    .or_insert(0) += secs;
                self.last_played_ms
                    .entry(slug.clone())
                    .and_modify(|t| *t = (*t).max(now))
                    .or_insert(now);
            }
            *self.days.entry(day).or_insert(0) += secs;
            self.total_secs += secs;
            self.dirty = true;
        }
        self.live = running;
    }

    #[cfg(test)]
    pub(crate) fn live_games(&self) -> Vec<&str> {
        self.live.iter().map(String::as_str).collect()
    }

    /// Persists when there are changes and at least 30 s have passed since the
    /// last flush, so the JSON is not written on every tick.
    pub fn flush_if_due(&mut self, path: Option<&Path>, now: u64) {
        if !self.dirty {
            return;
        }
        if now.saturating_sub(self.last_flush_ms) < 30_000 {
            return;
        }
        self.flush(path, now);
    }

    /// Persists now (the agent calls it when a game stops, so the recap is fresh
    /// the moment you leave).
    pub fn flush(&mut self, path: Option<&Path>, now: u64) {
        if !self.dirty {
            return;
        }
        if let Some(p) = path {
            if let Err(e) = self.save(p) {
                tracing::debug!(error = %e, "agent: failed to persist playtime store");
                return;
            }
        }
        self.dirty = false;
        self.last_flush_ms = now;
    }

    /// A serialisable copy for the UI.
    pub fn summary(&self) -> PlaytimeSummary {
        PlaytimeSummary {
            days: self.days.clone(),
            by_game: self.by_game.clone(),
            daily_by_game: self.daily_by_game.clone(),
            last_played_ms: self.last_played_ms.clone(),
            total_secs: self.total_secs,
        }
    }

    /// `(day, game, seconds)` rows to upload to the cloud. It emits the real
    /// breakdown from `daily_by_game` and, per day, a remainder row under the
    /// `__other__` slug carrying `days[day]` minus the sum of the games when that
    /// is positive: that way the days from before this breakdown existed, whose
    /// total lives only in `days`, still balance in the server's aggregate without
    /// inventing which game they went to. The opposite case is [`Self::overlap`].
    pub fn upload_rows(&self) -> Vec<PlaytimeRow> {
        let mut rows = Vec::new();
        for (day, total) in &self.days {
            let per_game = self.daily_by_game.get(day);
            let mut attributed = 0u64;
            if let Some(games) = per_game {
                for (slug, secs) in games {
                    if *secs == 0 {
                        continue;
                    }
                    attributed += *secs;
                    rows.push(PlaytimeRow {
                        day: day.clone(),
                        game_slug: slug.clone(),
                        secs: *secs,
                    });
                }
            }
            let remainder = total.saturating_sub(attributed);
            if remainder > 0 {
                rows.push(PlaytimeRow {
                    day: day.clone(),
                    game_slug: "__other__".into(),
                    secs: remainder,
                });
            }
        }
        rows
    }

    /// Day to the seconds its rows hold more than once, because two games were open
    /// together. The server adds the rows up, so it needs telling; one that does not
    /// know the field ignores it.
    pub fn overlap(&self) -> BTreeMap<String, u64> {
        self.daily_by_game
            .iter()
            .filter_map(|(day, games)| {
                let real = self.days.get(day)?;
                let extra = games.values().sum::<u64>().saturating_sub(*real);
                (extra > 0).then(|| (day.clone(), extra))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> PlaytimeStore {
        PlaytimeStore::default()
    }

    fn games(slugs: &[&str]) -> BTreeSet<String> {
        slugs.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_first_sighting_counts_nothing() {
        let mut s = store();
        s.accrue(games(&["game"]), 10_000, 60);
        assert_eq!(s.total_secs, 0, "no time on the very first sighting");
        assert_eq!((s.live, s.counted_to), (games(&["game"]), 10_000));
    }

    #[test]
    fn accrues_between_ticks() {
        let mut s = store();
        s.accrue(games(&["game"]), 10_000, 60);
        // 12 s later.
        s.accrue(games(&["game"]), 22_000, 60);
        assert_eq!(s.total_secs, 12);
        assert_eq!(*s.by_game.get("game").unwrap(), 12);
        assert_eq!(s.days.values().sum::<u64>(), 12);
    }

    #[test]
    fn caps_implausible_jumps() {
        let mut s = store();
        s.accrue(games(&["g"]), 0, 40);
        // An hour later (machine asleep): only the cap counts.
        s.accrue(games(&["g"]), 3_600_000, 40);
        assert_eq!(s.total_secs, 40);
        // And the rest of that hour does not come in with the next ticks.
        s.accrue(games(&["g"]), 3_602_000, 40);
        assert_eq!(s.total_secs, 42);
    }

    #[test]
    fn ticks_off_the_second_lose_nothing() {
        let mut s = store();
        let mut now = 5_000;
        s.accrue(games(&["g"]), now, 30);
        // Ten minutes at the service's pace, each tick a little early or late.
        for i in 0..300 {
            now += if i % 2 == 0 { 1_999 } else { 2_001 };
            s.accrue(games(&["g"]), now, 30);
        }
        assert_eq!(s.total_secs, 600);
        assert_eq!(s.days.values().sum::<u64>(), 600);
    }

    /// 28-12-2026: Rust and Factorio open together made an 11-hour day. Seven people
    /// had days of more than 24 h on one device, up to 37.
    #[test]
    fn two_games_at_once_are_one_hour_of_the_day() {
        let mut s = store();
        let mut now = 5_000;
        let mut play = |s: &mut PlaytimeStore, slugs: &[&str], ticks: u64| {
            for i in 0..ticks {
                now += if i % 2 == 0 { 1_999 } else { 2_001 };
                s.accrue(games(slugs), now, 30);
            }
        };
        play(&mut s, &["rust"], 1);
        play(&mut s, &["rust"], 900);
        play(&mut s, &["factorio", "rust"], 1);
        play(&mut s, &["factorio", "rust"], 900);
        play(&mut s, &["factorio"], 900);
        assert_eq!(s.by_game["rust"], 3_601);
        assert_eq!(s.by_game["factorio"], 3_600);
        assert_eq!(s.total_secs, 5_401);
        assert_eq!(s.days.values().sum::<u64>(), 5_401);
        assert_eq!(s.overlap().values().sum::<u64>(), 1_800);
        assert!(s.upload_rows().iter().all(|r| r.game_slug != "__other__"));
    }

    /// Swapping games never leaves a day longer than what was played in it, nor time
    /// that belongs to no game.
    #[test]
    fn the_day_holds_exactly_its_games() {
        let mut s = store();
        let sets: [&[&str]; 7] = [
            &["a"],
            &["a", "b"],
            &["b"],
            &["c"],
            &[],
            &["c", "a"],
            &["a"],
        ];
        for i in 0..2_000u64 {
            s.accrue(games(sets[(i / 7) as usize % 7]), i * 1_730, 30);
        }
        let games: u64 = s.by_game.values().sum();
        assert!(s.total_secs * 1_000 <= 2_000 * 1_730);
        assert!(s.by_game.values().all(|g| *g <= s.total_secs));
        assert_eq!(s.total_secs + s.overlap().values().sum::<u64>(), games);
        assert!(s.upload_rows().iter().all(|r| r.game_slug != "__other__"));
    }

    #[test]
    fn a_clock_set_back_keeps_counting() {
        let mut s = store();
        s.accrue(games(&["g"]), 900_000, 30);
        s.accrue(games(&["g"]), 300_000, 30);
        assert_eq!(s.total_secs, 0);
        s.accrue(games(&["g"]), 302_000, 30);
        assert_eq!(s.total_secs, 2);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn days_start_at_the_machines_midnight() {
        // `TZ` belongs to the whole process, so the question goes in one of its own.
        const ASKED: &str = "HOARD_TEST_DAY_OF_MS";
        if let Some(ms) = std::env::var(ASKED).ok().and_then(|v| v.parse().ok()) {
            println!("day={}", local_day_key(ms));
            return;
        }
        let day = |tz: &str, at: time::OffsetDateTime| {
            let out = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "--nocapture"])
                .arg("playtime::tests::days_start_at_the_machines_midnight")
                .env("TZ", tz)
                .env(ASKED, (at.unix_timestamp() * 1000).to_string())
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&out.stdout).into_owned();
            let at = text.find("day=").expect(&text) + 4;
            text[at..at + 10].to_string()
        };
        use time::macros::datetime;
        // Rules spelled out, so it does not hang on the machine having the zones.
        let madrid = "CET-1CEST,M3.5.0,M10.5.0/3";
        assert_eq!(day(madrid, datetime!(2026-12-24 22:59 UTC)), "2026-12-24");
        assert_eq!(day(madrid, datetime!(2026-12-24 23:01 UTC)), "2026-12-25");
        assert_eq!(day(madrid, datetime!(2026-07-01 22:01 UTC)), "2026-07-02");
        assert_eq!(day("EST5", datetime!(2026-12-25 04:59 UTC)), "2026-12-24");
    }

    #[test]
    fn a_closed_game_leaves_its_gap_out() {
        let mut s = store();
        s.accrue(games(&["g"]), 0, 60);
        s.accrue(games(&["g"]), 10_000, 60);
        assert_eq!(s.total_secs, 10);
        // A tick with nothing open forgets it.
        s.accrue(games(&[]), 20_000, 60);
        assert!(s.live.is_empty());
        // Back again, the time it was closed is not its.
        s.accrue(games(&["g"]), 30_000, 60);
        assert_eq!(s.total_secs, 10);
    }

    #[test]
    fn upload_rows_split_and_remainder() {
        let mut s = store();
        // A day with a real breakdown: 12 s on "g".
        s.accrue(games(&["g"]), 10_000, 60);
        s.accrue(games(&["g"]), 22_000, 60);
        // Simulates a historical day with no breakdown (only in `days`).
        s.days.insert("2020-01-01".into(), 100);
        let rows = s.upload_rows();
        // La fila real "g".
        let g = rows.iter().find(|r| r.game_slug == "g").expect("row for g");
        assert_eq!(g.secs, 12);
        // The historical day is dumped whole as the remainder.
        let other = rows
            .iter()
            .find(|r| r.day == "2020-01-01" && r.game_slug == "__other__")
            .expect("remainder row");
        assert_eq!(other.secs, 100);
        // A day with a complete breakdown produces no remainder.
        assert!(
            !rows
                .iter()
                .any(|r| r.day != "2020-01-01" && r.game_slug == "__other__"),
            "fully-attributed day must not emit a remainder"
        );
    }

    #[test]
    fn round_trips_to_disk() {
        let tmp = std::env::temp_dir().join(format!("hoard-playtime-{}.json", now_ms()));
        let mut s = store();
        s.accrue(games(&["g"]), 0, 60);
        s.accrue(games(&["g"]), 5_000, 60);
        s.flush(Some(&tmp), 5_000);
        let loaded = PlaytimeStore::load(&tmp);
        assert_eq!(loaded.total_secs, 5);
        assert_eq!(*loaded.by_game.get("g").unwrap(), 5);
        assert_eq!(loaded.last_played_ms.get("g").copied(), Some(5_000));
        assert_eq!(
            loaded.summary().last_played_ms.get("g").copied(),
            Some(5_000)
        );
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn a_store_born_empty_never_speaks_for_the_past() {
        let dir = tempfile::tempdir().unwrap();
        let play = |s: &mut PlaytimeStore, from: u64| {
            s.accrue(games(&["g"]), from, 60);
            s.accrue(games(&["g"]), from + 5_000, 60);
        };
        // A clean install, and a file cut short by a crash.
        for (name, before) in [("new.json", None), ("broken.json", Some("{\"days\": {"))] {
            let path = dir.path().join(name);
            if let Some(text) = before {
                std::fs::write(&path, text).unwrap();
            }
            // Every start reads what the last one wrote.
            for start in 1..=3u64 {
                let mut s = PlaytimeStore::load(&path);
                assert!(!s.is_authoritative(), "{name}, start {start}");
                play(&mut s, start * 100_000);
                s.save(&path).unwrap();
                assert_eq!(PlaytimeStore::load(&path).total_secs, start * 5);
            }
        }

        // One from an earlier Hoard knows its past, and still does once rewritten.
        let path = dir.path().join("old.json");
        std::fs::write(&path, r#"{"days":{"2026-08-07":60},"total_secs":60}"#).unwrap();
        let mut s = PlaytimeStore::load(&path);
        assert!(s.is_authoritative());
        play(&mut s, 100_000);
        s.save(&path).unwrap();
        assert!(PlaytimeStore::load(&path).is_authoritative());
        assert!(!std::fs::read_to_string(&path).unwrap().contains("partial"));
    }

    #[test]
    fn a_switched_off_game_is_known_until_switched_on_again() {
        // A slug of its own: the set is process-wide and other tests tick too.
        let slug = "__excluded_test_game__";
        assert!(!is_excluded(slug));
        set_excluded(HashSet::from([slug.to_string()]));
        assert!(is_excluded(slug));
        assert!(!is_excluded("g"));
        set_excluded(HashSet::new());
        assert!(!is_excluded(slug));
    }
}
