//! What other players found running a game on Linux: ProtonDB's rating, and
//! whether the game's anti-cheat lets it run under Proton at all
//! (areweanticheatyet.com, 1,167 games on 05-12-2026: 636 broken, 52 denied
//! on purpose by the publisher).
//!
//! Only the Steam id leaves the machine, to ProtonDB. Both answers are kept a
//! week in the cache folder; offline, an old answer beats none.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::config::CliConfig;

const PROTONDB: &str = "https://www.protondb.com/api/v1/reports/summaries";
const ANTICHEAT: &str =
    "https://raw.githubusercontent.com/AreWeAntiCheatYet/AreWeAntiCheatYet/HEAD/games.json";
const FRESH: Duration = Duration::from_secs(7 * 24 * 3600);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Compat {
    pub protondb: Option<ProtonDb>,
    pub anticheat: Option<AntiCheat>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProtonDb {
    /// `platinum`, `gold`, `silver`, `bronze`, `borked`, or `pending`.
    pub tier: String,
    pub trending: Option<String>,
    pub reports: u32,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AntiCheat {
    /// `supported`, `running`, `planned`, `broken` or `denied`.
    pub status: String,
    pub anticheats: Vec<String>,
    pub url: String,
}

/// Both answers for a game. Each one that cannot be had is `None`.
pub async fn for_game(steam_app_id: Option<u64>, name: &str) -> Compat {
    let protondb = match steam_app_id {
        Some(id) => protondb(id)
            .await
            .inspect_err(|e| tracing::debug!(error = %format!("{e:#}"), id, "protondb"))
            .ok()
            .flatten(),
        None => None,
    };
    let anticheat = anticheat(steam_app_id, name)
        .await
        .inspect_err(|e| tracing::debug!(error = %format!("{e:#}"), "anticheat list"))
        .ok()
        .flatten();
    Compat {
        protondb,
        anticheat,
    }
}

fn cache(name: &str) -> Result<PathBuf> {
    let dir = CliConfig::cache_dir()?.join("compat");
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join(name))
}

fn fresh(path: &std::path::Path) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age < FRESH)
}

fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(concat!("hoard-agent/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(15))
        .build()?)
}

/// The body at `url`, from the cache while fresh. `Ok(None)` is a 404 (no
/// reports yet), cached too so a game nobody rated is not asked about daily.
async fn cached_get(url: &str, file: &str) -> Result<Option<String>> {
    let path = cache(file)?;
    if fresh(&path) {
        let text = std::fs::read_to_string(&path)?;
        return Ok((!text.is_empty()).then_some(text));
    }
    let answer = async {
        let resp = client()?.get(url).send().await?;
        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let resp = resp.error_for_status()?;
        anyhow::Ok(Some(resp.text().await?))
    }
    .await;
    match answer {
        Ok(body) => {
            let _ = crate::atomic_write::write_atomic(
                &path,
                body.as_deref().unwrap_or_default().as_bytes(),
            );
            Ok(body)
        }
        // Offline: last week's answer is still an answer.
        Err(e) => match std::fs::read_to_string(&path) {
            Ok(text) => Ok((!text.is_empty()).then_some(text)),
            Err(_) => Err(e),
        },
    }
}

async fn protondb(id: u64) -> Result<Option<ProtonDb>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Summary {
        tier: String,
        trending_tier: Option<String>,
        #[serde(default)]
        total: u32,
    }
    let Some(body) = cached_get(
        &format!("{PROTONDB}/{id}.json"),
        &format!("protondb-{id}.json"),
    )
    .await?
    else {
        return Ok(None);
    };
    let s: Summary = serde_json::from_str(&body).context("ProtonDB answered something else")?;
    Ok(Some(ProtonDb {
        tier: s.tier,
        trending: s.trending_tier,
        reports: s.total,
        url: format!("https://www.protondb.com/app/{id}"),
    }))
}

async fn anticheat(steam_app_id: Option<u64>, name: &str) -> Result<Option<AntiCheat>> {
    let Some(body) = cached_get(ANTICHEAT, "anticheat.json").await? else {
        return Ok(None);
    };
    Ok(match_anticheat(&body, steam_app_id, name))
}

fn match_anticheat(body: &str, steam_app_id: Option<u64>, name: &str) -> Option<AntiCheat> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Entry {
        name: String,
        status: String,
        #[serde(default)]
        anticheats: Vec<String>,
        #[serde(default)]
        slug: String,
        #[serde(default)]
        store_ids: serde_json::Value,
    }
    let list: Vec<Entry> = serde_json::from_str(body).ok()?;
    let id = steam_app_id.map(|i| i.to_string());
    let wanted = super::norm(name);
    let hit = list
        .iter()
        .find(|e| id.is_some() && e.store_ids["steam"].as_str() == id.as_deref())
        .or_else(|| {
            list.iter()
                .find(|e| !wanted.is_empty() && super::norm(&e.name) == wanted)
        })?;
    Some(AntiCheat {
        status: hit.status.to_ascii_lowercase(),
        anticheats: hit.anticheats.clone(),
        url: format!("https://areweanticheatyet.com/game/{}", hit.slug),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anticheat_by_steam_id_then_name() {
        let body = r#"[
            {"name":"Elden Ring","status":"Supported","anticheats":["Easy Anti-Cheat"],
             "slug":"elden-ring","storeIds":{"steam":"1245620"}},
            {"name":"Fortnite","status":"Denied","anticheats":["Easy Anti-Cheat","BattlEye"],
             "slug":"fortnite","storeIds":{"epic":{"namespace":"fn"}}}
        ]"#;
        let elden = match_anticheat(body, Some(1245620), "whatever").unwrap();
        assert_eq!(elden.status, "supported");
        let fortnite = match_anticheat(body, None, "FORTNITE").unwrap();
        assert_eq!(fortnite.status, "denied");
        assert_eq!(fortnite.url, "https://areweanticheatyet.com/game/fortnite");
        assert!(match_anticheat(body, Some(7), "Celeste").is_none());
    }
}
