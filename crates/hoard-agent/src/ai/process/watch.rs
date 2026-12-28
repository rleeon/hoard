//! Watching a process before its verdict counts.
//!
//! One look decides nothing. On a Windows PC in Dec 2026 the model called
//! `vctip.exe` a game at p=0.958, and the name lists agreed: a helper Visual Studio
//! starts and ends inside a compile, kept at `MSVC\14.50\bin\Hostx64\x64\vctip.exe`,
//! the same shape as `Factorio\bin\x64\factorio.exe`. What a game has and a helper
//! does not is staying power: it lives for minutes and keeps looking like a game the
//! whole time. So a process is a game here once it has lived [`MIN_AGE`] and kept
//! looking like one for [`HOLD`] across separate looks. One look the other way and
//! it starts over.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// A compile helper, an installer step or a crash reporter is gone well before this.
pub const MIN_AGE: Duration = Duration::from_secs(60);
/// Two looks this far apart, both saying game, and nothing in between saying not.
const HOLD: Duration = Duration::from_secs(20);
/// A game saves every few minutes, and its next look may be that far off.
const FORGET_AFTER: Duration = Duration::from_secs(30 * 60);
const CAP: usize = 256;

#[derive(Debug, Clone, Copy)]
struct Watched {
    first_yes: Instant,
    last_look: Instant,
}

/// A process is its pid and the second it started: pids come back.
type Key = (u32, u64);

static WATCH: OnceLock<Mutex<HashMap<Key, Watched>>> = OnceLock::new();

/// Records one look at a process and answers whether it has earned "game".
/// `started_at` is the process's start in seconds since the epoch, as sysinfo gives it.
pub fn held(pid: u32, started_at: u64, looks_like_game: bool) -> bool {
    let now_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let age = Duration::from_secs(now_epoch.saturating_sub(started_at));
    let mut map = WATCH
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    look(
        &mut map,
        Instant::now(),
        (pid, started_at),
        age,
        looks_like_game,
    )
}

fn look(
    map: &mut HashMap<Key, Watched>,
    now: Instant,
    key: Key,
    age: Duration,
    looks_like_game: bool,
) -> bool {
    if !looks_like_game {
        map.remove(&key);
        return false;
    }
    if map.len() >= CAP && !map.contains_key(&key) {
        map.retain(|_, w| now.duration_since(w.last_look) < FORGET_AFTER);
        if map.len() >= CAP {
            if let Some(oldest) = map.iter().min_by_key(|(_, w)| w.last_look).map(|(k, _)| *k) {
                map.remove(&oldest);
            }
        }
    }
    let w = map.entry(key).or_insert(Watched {
        first_yes: now,
        last_look: now,
    });
    if now.duration_since(w.last_look) >= FORGET_AFTER {
        w.first_yes = now;
    }
    w.last_look = now;
    age >= MIN_AGE && now.duration_since(w.first_yes) >= HOLD
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_look_is_never_enough_and_a_short_life_never_is() {
        let mut map = HashMap::new();
        let t0 = Instant::now();
        let old = Duration::from_secs(3600);

        // A game running for an hour, first seen now: not yet, then yes.
        assert!(!look(&mut map, t0, (1, 10), old, true));
        assert!(!look(
            &mut map,
            t0 + Duration::from_secs(5),
            (1, 10),
            old,
            true
        ));
        assert!(look(&mut map, t0 + HOLD, (1, 10), old, true));

        // A helper seconds old says game every look: never.
        for s in 0..30 {
            let at = t0 + Duration::from_secs(s);
            assert!(!look(&mut map, at, (2, 20), Duration::from_secs(s), true));
        }

        // One look the other way and the watch starts over.
        let key = (3, 30);
        assert!(!look(&mut map, t0, key, old, true));
        assert!(!look(
            &mut map,
            t0 + Duration::from_secs(10),
            key,
            old,
            false
        ));
        assert!(!look(&mut map, t0 + HOLD, key, old, true));
        assert!(look(&mut map, t0 + HOLD + HOLD, key, old, true));

        // The same pid reused by a new process is a new process.
        assert!(!look(&mut map, t0 + HOLD, (1, 11), old, true));
    }

    #[test]
    fn the_watch_stays_small() {
        let mut map = HashMap::new();
        let t0 = Instant::now();
        for pid in 0..(CAP as u32 * 2) {
            look(
                &mut map,
                t0 + Duration::from_millis(pid as u64),
                (pid, 1),
                MIN_AGE,
                true,
            );
        }
        assert!(map.len() <= CAP);
    }
}
