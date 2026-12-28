//! The admin panel's tab on what the local AI models decided: one card per folder
//! or program however many people it happens to, only for the admin, and an answer
//! that survives the rows it was about.
//!
//! Skipped unless `HOARD_PG_TEST_URL` is set, like `blob_sha_paths`.

#![cfg(feature = "cloud")]

use hoard_server::cloud::routes::admin;
use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

const STUB: &str = include_str!("../../../deploy/fly/pg/supabase-stub.sql");
const MIGRATION: &str = include_str!("../migrations/postgres/0084_ai_verdicts.sql");

async fn pool() -> Option<PgPool> {
    let url = std::env::var("HOARD_PG_TEST_URL").ok()?;
    let pool = hoard_server::cloud::db::connect(&url, 5)
        .await
        .expect("connect to the test database");
    let mut guard = pool.acquire().await.expect("bootstrap connection");
    sqlx::query("SELECT pg_advisory_lock(8_233_119_402)")
        .execute(&mut *guard)
        .await
        .expect("bootstrap lock");
    sqlx::raw_sql(STUB)
        .execute(&mut *guard)
        .await
        .expect("the stub applies over whatever is there");
    hoard_server::cloud::db::run_migrations(&pool)
        .await
        .expect("migrations");
    sqlx::query("SELECT pg_advisory_unlock(8_233_119_402)")
        .execute(&mut *guard)
        .await
        .expect("bootstrap unlock");
    drop(guard);
    Some(pool)
}

fn admin_uid() -> Uuid {
    let (_, rest) = MIGRATION
        .split_once("admin_uid constant uuid := '")
        .unwrap();
    rest[..36].parse().unwrap()
}

async fn person(pool: &PgPool) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO profiles (user_id, email) VALUES ($1, $2)")
        .bind(id)
        .bind(format!("{id}@example.test"))
        .execute(pool)
        .await
        .unwrap();
    id
}

async fn row(pool: &PgPool, user: Uuid, fields: Value) {
    sqlx::query(
        "INSERT INTO client_logs (user_id, level, target, message, fields)
         VALUES ($1, 'info', CASE WHEN $2::jsonb ? 'verdict' THEN 'hoard::telemetry'
                                  ELSE 'hoard::ai' END, 'ai', $2::jsonb)",
    )
    .bind(user)
    .bind(fields.to_string())
    .execute(pool)
    .await
    .unwrap();
}

async fn tab(pool: &PgPool) -> Value {
    let json = admin::call_as(pool, admin_uid(), "admin_ai").await.unwrap();
    serde_json::from_str(&json).unwrap()
}

/// The cards about `mark`, a word only this test's paths carry.
fn cards<'a>(tab: &'a Value, mark: &str) -> Vec<&'a Value> {
    tab["waiting"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["row"].to_string().contains(mark))
        .collect()
}

async fn empty(pool: &PgPool) {
    sqlx::raw_sql(
        "DELETE FROM client_logs WHERE target IN ('hoard::ai', 'hoard::telemetry');
         DELETE FROM ai_verdicts",
    )
    .execute(pool)
    .await
    .unwrap();
}

// One test, because the score is over the whole table and tests share the database.
#[tokio::test]
async fn the_tab_says_what_the_models_decided_and_who_was_right() {
    let Some(pool) = pool().await else { return };
    a_decision_is_grouped_answered_and_graded(&pool).await;
    a_hand_pick_grades_the_models_on_its_own(&pool).await;
    empty(&pool).await;
}

async fn a_hand_pick_grades_the_models_on_its_own(pool: &PgPool) {
    empty(pool).await;
    let (ana, bo, old) = (person(pool).await, person(pool).await, person(pool).await);
    let folder = |path: &str, decision: &str| {
        json!({ "ai": "ariadne", "what": "folder", "path": path, "decision": decision,
                "p": 500, "hoard": null, "tracked": false })
    };
    let picked = |verdict: &str, to: &str| json!({ "verdict": verdict, "to": to, "path": "" });

    // Ariadne spells a Windows path her own way, with the Steam id already masked.
    for r in [
        folder(r"\\?\C:\Users\<user>\Saved Games\Mars\<steamid>", "TRACK"),
        picked(
            "manual_added",
            r"c:\Users\<user>\Saved Games\Mars\76561198000000001\",
        ),
        // Both say no and the person says yes: the one mistake nobody saw before.
        folder(r"\\?\D:\Games\Venus\slots", "REJECT"),
        picked("repointed", r"D:\Games\Venus\slots"),
        // She kept the folder inside the one picked.
        folder(r"\\?\D:\Games\Pluto\saves", "TRACK"),
        folder(r"\\?\D:\Games\Pluto", "REJECT"),
        picked("manual_path", r"D:\Games\Pluto"),
        folder(r"\\?\D:\Games\Ceres", "REVIEW"),
        picked("manual_added", r"D:\Games\Ceres"),
        // A name that only begins the same is another folder.
        folder(r"\\?\D:\Games\Eris 2", "TRACK"),
        picked("manual_added", r"D:\Games\Eris"),
        // Left behind: a hint for whoever looks, not a mark against her.
        folder(r"\\?\D:\Games\Juno", "TRACK"),
        json!({ "verdict": "untracked", "path": r"D:\Games\Juno" }),
    ] {
        row(pool, ana, r).await;
    }
    // Picked again later, and she had changed her mind by then: the word she had when
    // the person picked is the one that counts.
    row(pool, bo, folder("/home/<user>/vesta", "REJECT")).await;
    row(pool, bo, picked("manual_added", "/home/<user>/vesta")).await;
    row(pool, bo, folder("/home/<user>/vesta", "TRACK")).await;
    // No model on that machine, so there is nothing to grade.
    row(pool, old, picked("manual_added", r"D:\Games\Venus\slots")).await;
    row(
        pool,
        old,
        json!({ "verdict": "manual_added", "to": 7, "path": [] }),
    )
    .await;

    for (exe, decision) in [("/x/ship/ship", "GAME"), ("/x/tool/tool", "NON_GAME")] {
        for what in ["process", "picked"] {
            let r = json!({ "ai": "lynceus", "what": what, "exe": exe, "decision": decision,
                            "p": 500, "hoard": decision == "GAME", "game": "ship" });
            row(pool, ana, r).await;
        }
    }

    let t = tab(pool).await;
    assert_eq!(
        t["people"]["ariadne"],
        json!({ "picked": 6, "people": 2, "right": 1, "near": 1, "wrong": 2, "unseen": 1 }),
        "and one she doubted"
    );
    assert_eq!(
        t["people"]["lynceus"],
        json!({ "picked": 2, "people": 1, "right": 1, "near": 0, "wrong": 1, "unseen": 0 })
    );
    assert!(
        t["score"].as_object().unwrap().is_empty(),
        "nobody answered"
    );

    let venus = cards(&t, "Venus")[0];
    assert_eq!(
        venus["clash"], true,
        "both turned down what a person picked"
    );
    assert_eq!(venus["picked"], 2);
    assert_eq!(cards(&t, "tool")[0]["clash"], true);
    assert_eq!(cards(&t, "Juno")[0]["dropped"], 1);
    assert_eq!(cards(&t, "Juno")[0]["picked"], 0);
    assert_eq!(cards(&t, "Eris 2")[0]["picked"], 0);
    let first = &t["waiting"][0];
    assert!(
        first["picked"].as_i64() > Some(0),
        "a pick comes first: {first}"
    );
}

async fn a_decision_is_grouped_answered_and_graded(pool: &PgPool) {
    empty(pool).await;
    let (ana, bo) = (person(pool).await, person(pool).await);

    // The same folder on two machines, spelled each its own way.
    for (who, path, tracked) in [
        (ana, r"C:\Users\<user>\Saved Games\Mars\123456789", true),
        (ana, r"C:\Users\<user>\Saved Games\Mars\123456789", true),
        (bo, "d:/users/<user>/saved games/mars/987654321", false),
    ] {
        row(
            pool,
            who,
            json!({ "ai": "ariadne", "what": "folder", "path": path, "decision": "TRACK",
                    "p": 970, "hoard": null, "tracked": tracked, "tree": [["a.sav", 3, null]] }),
        )
        .await;
    }
    row(
        pool,
        ana,
        json!({ "ai": "ariadne", "what": "folder", "path": "/x/factorio/saves",
                "decision": "TRACK", "p": 990, "hoard": "factorio", "tracked": true }),
    )
    .await;
    row(
        pool,
        ana,
        json!({ "ai": "lynceus", "what": "process", "exe": "/x/cemu/Cemu.exe",
                "decision": "UNCERTAIN", "p": 500, "hoard": true }),
    )
    .await;
    row(
        pool,
        ana,
        json!({ "ai": "proteus", "what": "file", "size": 1000, "stored": 400,
                "ms": 12, "decision": "zstd" }),
    )
    .await;
    // Whatever a client sends, the tab still loads.
    for odd in [
        json!({ "ai": "ariadne", "what": "folder", "path": "/x/odd", "decision": "TRACK",
                "p": "high", "hoard": 7, "tracked": "maybe" }),
        json!({ "ai": "proteus", "what": "file", "size": "big", "stored": {}, "ms": 1e300 }),
        json!({ "ai": "stranger", "what": "folder", "path": "/x/stranger", "decision": "TRACK" }),
        json!([1, 2]),
        json!("text"),
    ] {
        row(pool, bo, odd).await;
    }

    let t = tab(pool).await;
    let mars = cards(&t, "ars");
    assert_eq!(mars.len(), 1, "one card for one folder: {mars:?}");
    assert_eq!(mars[0]["people"], 2);
    assert_eq!(mars[0]["tracked"], 1);
    assert_eq!(mars[0]["clash"], true);
    assert_eq!(cards(&t, "factorio")[0]["clash"], false);
    assert_eq!(
        cards(&t, "Cemu")[0]["clash"],
        true,
        "a doubt is worth a look"
    );
    assert!(cards(&t, "stranger").is_empty());
    assert_eq!(t["counts"]["lynceus"]["clash"], 1);
    assert_eq!(t["proteus"]["size"], 1000);
    assert_eq!(t["proteus"]["stored"], 400);

    // Nobody else reads or answers.
    for refused in [
        admin::call_as(pool, ana, "admin_ai").await.map(|_| ()),
        admin::answer_as(pool, ana, "x", Some("yes"))
            .await
            .map(|_| ()),
        admin::answer_as(pool, ana, "x", None).await.map(|_| ()),
    ] {
        let e = refused.unwrap_err();
        let code = e.as_database_error().and_then(|d| d.code()).unwrap();
        assert_eq!(code, "42501");
    }

    let me = admin_uid();
    let subject = |c: &Value| c["subject"].as_str().unwrap().to_string();
    let (mars, cemu) = (subject(mars[0]), subject(cards(&t, "Cemu")[0]));
    assert!(admin::answer_as(pool, me, &mars, Some("yes"))
        .await
        .unwrap());
    assert!(admin::answer_as(pool, me, &cemu, Some("no")).await.unwrap());
    assert!(!admin::answer_as(pool, me, "nothing", Some("no"))
        .await
        .unwrap());

    let t = tab(pool).await;
    assert!(cards(&t, "ars").is_empty(), "answered, so it is gone");
    assert_eq!(
        t["score"]["ariadne"],
        json!({ "answers": 1, "ai_right": 1, "ai_unsure": 0, "hoard_right": 0 })
    );
    assert_eq!(
        t["score"]["lynceus"],
        json!({ "answers": 1, "ai_right": 0, "ai_unsure": 1, "hoard_right": 0 })
    );

    // A newer model changes its mind: the same answer now counts against it.
    row(
        pool,
        bo,
        json!({ "ai": "ariadne", "what": "folder", "path": "/users/<user>/saved games/mars/987654321",
                "decision": "REJECT", "p": 20, "hoard": null, "tracked": false }),
    )
    .await;
    assert_eq!(tab(pool).await["score"]["ariadne"]["ai_right"], 0);

    // The rows expire and the answer stays, without the path.
    sqlx::query("DELETE FROM client_logs WHERE target = 'hoard::ai'")
        .execute(pool)
        .await
        .unwrap();
    assert_eq!(tab(pool).await["score"]["ariadne"]["ai_right"], 1);
    let kept: String = sqlx::query_scalar("SELECT json_agg(v)::text FROM ai_verdicts v")
        .fetch_one(pool)
        .await
        .unwrap();
    assert!(!kept.to_lowercase().contains("mars"));

    assert!(admin::answer_as(pool, me, &mars, None).await.unwrap());
    assert_eq!(tab(pool).await["score"].get("ariadne"), None);
}
