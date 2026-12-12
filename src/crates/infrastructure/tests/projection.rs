use kanri_domain::{
    Error, Issue, IssueEvent, Status,
    port::{IssueReader, IssueRepository},
};
use kanri_infrastructure::Sqlite;
use std::{
    path::PathBuf,
    sync::{
        Arc, Barrier,
        atomic::{AtomicU64, Ordering},
    },
};

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "kanri-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn open(&self) -> Sqlite {
        Sqlite::open(self.0.join("test.sqlite3"), || {}).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn restart_and_rebuild_replay_committed_events_without_a_notification() {
    let fixture = Fixture::new();
    let db = fixture.open();
    assert_eq!(
        db.append("a", 0, &[Issue::create("First".into(), "".into()).unwrap()])
            .unwrap(),
        1
    );
    assert!(db.get("a").unwrap().is_none());
    db.catch_up().unwrap();
    assert_eq!(db.get("a").unwrap().unwrap().version, 1);
    db.append(
        "a",
        1,
        &[
            IssueEvent::TitleChanged {
                title: "Updated".into(),
            },
            IssueEvent::StatusChanged {
                status: Status::InProgress,
            },
        ],
    )
    .unwrap();
    db.append(
        "b",
        0,
        &[Issue::create("Second".into(), "".into()).unwrap()],
    )
    .unwrap();
    drop(db);
    let reopened = fixture.open();
    reopened.catch_up().unwrap();
    let expected = reopened.list(50, 0).unwrap();
    assert_eq!(
        expected.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
        ["b", "a"]
    );
    assert_eq!(expected[1].title, "Updated");
    assert_eq!(expected[1].status, Status::InProgress);
    assert_eq!(expected[1].version, 3);
    reopened.rebuild().unwrap();
    assert_eq!(reopened.list(50, 0).unwrap(), expected);
    assert_eq!(reopened.project_batch().unwrap(), 0);
}

#[test]
fn concurrent_writes_at_the_same_version_cannot_both_succeed() {
    let fixture = Fixture::new();
    let db = fixture.open();
    db.append("a", 0, &[Issue::create("First".into(), "".into()).unwrap()])
        .unwrap();
    let start = Arc::new(Barrier::new(2));
    let results: Vec<_> = ["Left", "Right"]
        .into_iter()
        .map(|title| {
            let db = db.clone();
            let start = start.clone();
            std::thread::spawn(move || {
                start.wait();
                db.append(
                    "a",
                    1,
                    &[IssueEvent::TitleChanged {
                        title: title.into(),
                    }],
                )
            })
        })
        .collect::<Vec<_>>()
        .into_iter()
        .map(|thread| thread.join().unwrap())
        .collect();
    assert_eq!(results.iter().filter(|r| matches!(r, Ok(2))).count(), 1);
    assert_eq!(
        results
            .iter()
            .filter(|r| matches!(r, Err(Error::Conflict)))
            .count(),
        1
    );
    assert_eq!(db.load("a").unwrap().len(), 2);
}

#[test]
fn projection_advances_by_batch_and_does_not_show_later_events_early() {
    let fixture = Fixture::new();
    let db = fixture.open();
    db.append("a", 0, &[Issue::create("First".into(), "".into()).unwrap()])
        .unwrap();
    let events: Vec<_> = (2..=130)
        .map(|version| IssueEvent::TitleChanged {
            title: version.to_string(),
        })
        .collect();
    db.append("a", 1, &events).unwrap();
    assert_eq!(db.project_batch().unwrap(), 128);
    assert_eq!(db.get("a").unwrap().unwrap().title, "128");
    assert_eq!(db.project_batch().unwrap(), 2);
    assert_eq!(db.get("a").unwrap().unwrap().version, 130);
}
