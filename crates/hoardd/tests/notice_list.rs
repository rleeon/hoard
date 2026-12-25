//! The list of the latest notices over a real socket. In a binary of its own for the
//! reason `notices.rs` is: the whole process runs on a throwaway profile.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use hoard_agent::agent::AgentEvent;
use hoard_core::ipc::{MissingFolder, NoticeRow, NoticeTopic, Payload, Request, CAP_NOTICES};
use hoardd::client::{Client, Push};
use hoardd::endpoint::Endpoint;
use hoardd::engine::Engine;
use hoardd::journal::EventLog;
use hoardd::notify::text::Note;
use hoardd::notify::{Notifier, Sink};
use hoardd::server::{accept_loop, Daemon};
use hoardd::transport::Listener;

struct Recorder(Mutex<Vec<Note>>);

impl Sink for Recorder {
    fn deliver(&self, note: &Note) -> anyhow::Result<()> {
        self.0.lock().unwrap().push(note.clone());
        Ok(())
    }
}

async fn list(client: &mut Client) -> Vec<NoticeRow> {
    match client.request(Request::NoticeLog).await.unwrap() {
        Payload::NoticeLog { rows } => rows,
        other => panic!("unexpected answer: {other:?}"),
    }
}

/// A folder that goes, told once on screen and kept in the list, from the engine's
/// event to what a client reads, and through a restart of the service.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_that_disappears_is_told_once_and_stays_in_the_list() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    std::env::set_var("HOARD_PROFILE", format!("test-list-{}", std::process::id()));
    for var in ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME"] {
        std::env::set_var(var, dir);
    }
    let file = dir.join("list.json");
    let missing = |id: &str, slug: &str, folder: &str, just_now| MissingFolder {
        save_id: id.into(),
        game_slug: slug.into(),
        label: "main".into(),
        folder: dir.join(folder),
        just_now,
    };
    let gone = |just_now| AgentEvent::SaveFoldersMissing {
        saves: vec![
            missing("n1", "celeste", "celeste", just_now),
            missing("n2", "tetris", "roms", just_now),
            missing("n3", "zelda", "roms", just_now),
        ],
    };

    let recorder = Arc::new(Recorder(Mutex::new(Vec::new())));
    let notifier = Arc::new(Notifier::with_sink(recorder.clone()));
    notifier.keep_list_in(file.clone());
    let endpoint = Endpoint::scoped(dir, &format!("list-{}", std::process::id()));
    let listener = Listener::bind(&endpoint).expect("bind");
    let daemon = Arc::new(
        Daemon::new(Arc::new(EventLog::new()), Engine::new()).with_notifier(notifier.clone()),
    );
    let accept = tokio::spawn(accept_loop(
        Arc::new(tokio::sync::Mutex::new(listener)),
        daemon,
    ));
    let mut app = Client::ensure_running_with(&endpoint, "window", &[CAP_NOTICES])
        .await
        .expect("connect");
    app.request(Request::Subscribe { since: None })
        .await
        .expect("subscribe");

    notifier.consider(&gone(true)).await;
    {
        let told = recorder.0.lock().unwrap();
        assert_eq!(told.len(), 1, "one notification for the three: {told:?}");
        assert!(told[0].title.contains('3'), "{told:?}");
    }
    let changed = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Ok(Some(Push::NoticeLogChanged)) = app.next_push().await {
                return;
            }
        }
    });
    changed
        .await
        .expect("the window was not told to read the list");
    let rows = list(&mut app).await;
    assert_eq!(rows.len(), 2, "a row for each folder: {rows:?}");
    assert!(rows.iter().all(|r| r.topic == NoticeTopic::Folders));
    assert!(rows.iter().any(|r| r.name == "Celeste"));

    // The service starts again, and the engine finds them gone again.
    let after = Notifier::with_sink(recorder.clone());
    after.keep_list_in(file);
    after.consider(&gone(false)).await;
    assert_eq!(recorder.0.lock().unwrap().len(), 1);
    assert_eq!(after.listed().len(), 2);

    // Nothing the AI let go of, so nothing to track again.
    let undo = Request::UndoNotice { id: rows[0].id };
    assert!(app.request(undo).await.is_err());
    app.request(Request::ClearNoticeLog).await.unwrap();
    assert!(list(&mut app).await.is_empty());
    accept.abort();
}
