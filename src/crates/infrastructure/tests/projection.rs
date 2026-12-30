use kanri_domain::{
    Error,
    issue::{Issue, IssueEvent, IssueReader, IssueRepository, ListIssues, Status},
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
    let expected = reopened.list(list_request()).unwrap().issues;
    assert_eq!(
        expected.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
        ["b", "a"]
    );
    assert_eq!(expected[1].title, "Updated");
    assert_eq!(expected[1].status, Status::InProgress);
    assert_eq!(expected[1].version, 3);
    reopened.rebuild().unwrap();
    assert_eq!(reopened.list(list_request()).unwrap().issues, expected);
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

#[test]
fn old_statuses_read_and_replay_without_rewriting_history() {
    let fixture = Fixture::new();
    let db = fixture.open();
    let conn = rusqlite::Connection::open(fixture.0.join("test.sqlite3")).unwrap();
    let created = r#"{"type":"created","title":"Existing","description":""}"#;
    for (id, old_status) in [("unfinished", "open"), ("completed", "closed")] {
        conn.execute(
            "INSERT INTO issue_events(issue_id, version, payload) VALUES (?, 1, ?)",
            rusqlite::params![id, created],
        )
        .unwrap();
        let position = conn.last_insert_rowid();
        let version = if old_status == "closed" {
            conn.execute(
                "INSERT INTO issue_events(issue_id, version, payload) VALUES (?, 2, ?)",
                rusqlite::params![id, r#"{"type":"status_changed","status":"closed"}"#],
            )
            .unwrap();
            2
        } else {
            1
        };
        let view = serde_json::json!({"id":id,"title":"Existing","description":"","status":old_status,"version":version});
        conn.execute(
            "INSERT INTO issue_views(issue_id, issue_json, created_position) VALUES (?, ?, ?)",
            rusqlite::params![id, view.to_string(), position],
        )
        .unwrap();
    }
    conn.execute("UPDATE issue_projection_checkpoint SET position = (SELECT MAX(position) FROM issue_events)", []).unwrap();
    assert_eq!(db.get("unfinished").unwrap().unwrap().status, Status::Todo);
    assert_eq!(db.get("completed").unwrap().unwrap().status, Status::Done);
    db.rebuild().unwrap();
    assert_eq!(db.get("unfinished").unwrap().unwrap().status, Status::Todo);
    assert_eq!(db.get("completed").unwrap().unwrap().status, Status::Done);
    let stored: String = conn
        .query_row(
            "SELECT payload FROM issue_events WHERE issue_id = 'unfinished'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored, created);
}

fn list_request() -> ListIssues {
    ListIssues {
        limit: 50,
        offset: None,
        cursor: None,
        status: None,
        project_id: None,
    }
}

#[test]
fn filtered_cursor_ignores_newer_issues_inserted_between_pages() {
    let fixture = Fixture::new();
    let db = fixture.open();
    for id in ["older", "newer"] {
        db.append(id, 0, &[Issue::create(id.into(), String::new()).unwrap()])
            .unwrap();
    }
    db.append(
        "excluded",
        0,
        &[
            Issue::create("excluded".into(), String::new()).unwrap(),
            IssueEvent::StatusChanged {
                status: Status::Done,
            },
        ],
    )
    .unwrap();
    db.catch_up().unwrap();
    let request = ListIssues {
        limit: 1,
        status: Some(Status::Backlog),
        ..list_request()
    };
    let first = db.list(request.clone()).unwrap();
    assert_eq!(first.issues[0].id, "newer");
    assert!(first.next_cursor.is_some());
    db.append(
        "latest",
        0,
        &[Issue::create("latest".into(), String::new()).unwrap()],
    )
    .unwrap();
    db.catch_up().unwrap();
    let second = db
        .list(ListIssues {
            cursor: first.next_cursor,
            ..request
        })
        .unwrap();
    assert_eq!(second.issues[0].id, "older");
    assert_eq!(second.next_cursor, None);
    db.append(
        "older",
        1,
        &[IssueEvent::StatusChanged {
            status: Status::InProgress,
        }],
    )
    .unwrap();
    db.catch_up().unwrap();
    let active = db
        .list(ListIssues {
            status: Some(Status::InProgress),
            ..list_request()
        })
        .unwrap();
    assert_eq!(active.issues.len(), 1);
    assert_eq!(active.issues[0].id, "older");
    let pending = db
        .list(ListIssues {
            status: Some(Status::Backlog),
            ..list_request()
        })
        .unwrap();
    assert!(pending.issues.iter().all(|issue| issue.id != "older"));
}

#[test]
fn project_numbers_are_unique_under_concurrent_writes_and_replay() {
    use kanri_domain::project::{ProjectEvent, ProjectReader, ProjectRepository};
    let fixture = Fixture::new();
    let db = fixture.open();
    let app = ProjectEvent::create("app".into(), "Application".into()).unwrap();
    db.create_project("p1", &app).unwrap();
    assert!(matches!(
        db.create_project("duplicate", &app),
        Err(Error::ProjectKeyConflict)
    ));
    let ops = ProjectEvent::create("OPS".into(), "Operations".into()).unwrap();
    db.create_project("p2", &ops).unwrap();

    let start = Arc::new(Barrier::new(4));
    let jobs: Vec<_> = (1..=4)
        .map(|n| {
            let db = db.clone();
            let start = start.clone();
            std::thread::spawn(move || {
                let id = format!("issue-{n}");
                start.wait();
                db.create_in_project(&id, "p1", Issue::create(id.clone(), String::new()).unwrap())
                    .unwrap()
                    .key
            })
        })
        .collect();
    let mut keys: Vec<_> = jobs.into_iter().map(|job| job.join().unwrap()).collect();
    keys.sort();
    assert_eq!(keys, ["APP-1", "APP-2", "APP-3", "APP-4"]);
    let one = Issue::create("Other".into(), String::new()).unwrap();
    assert_eq!(
        db.create_in_project("other", "p2", one.clone())
            .unwrap()
            .key,
        "OPS-1"
    );
    assert!(matches!(
        db.create_in_project("missing", "absent", one),
        Err(Error::ProjectNotFound)
    ));
    db.catch_up().unwrap();
    let expected = db.get_by_key("APP-1").unwrap().unwrap();
    assert_eq!(expected.project_id.as_deref(), Some("p1"));
    assert_eq!(
        db.list(ListIssues {
            project_id: Some("p1".into()),
            ..list_request()
        })
        .unwrap()
        .issues
        .len(),
        4
    );
    db.rebuild().unwrap();
    assert_eq!(db.get_by_key("APP-1").unwrap().unwrap(), expected);
    assert_eq!(db.get_project("p1").unwrap().unwrap().name, "Application");
    assert_eq!(db.list_projects(10, 0).unwrap().len(), 2);
    assert_eq!(
        db.create_in_project(
            "later",
            "p1",
            Issue::create("Later".into(), String::new()).unwrap()
        )
        .unwrap()
        .key,
        "APP-5"
    );
}

#[test]
fn comments_are_independent_of_issue_versions_and_rebuild_in_order() {
    use kanri_domain::comment::{CommentEvent, CommentReader, CommentRepository};
    let fixture = Fixture::new();
    let db = fixture.open();
    let created = Issue::create("Original".into(), "".into()).unwrap();
    db.append("a", 0, std::slice::from_ref(&created)).unwrap();
    db.append("b", 0, &[created]).unwrap();
    let post = |id, issue, body: &str, time| {
        db.post_comment(id, issue, &CommentEvent::post(body.into(), time).unwrap())
    };
    assert!(matches!(
        post("missing", "other", "No issue", 100),
        Err(Error::NotFound)
    ));
    // The issue is committed but not projected yet; posting still succeeds.
    post("later", "a", "Later", 200).unwrap();
    post("first", "a", " First message ", 100).unwrap();
    post("tie", "a", "Same millisecond", 100).unwrap();
    post("different", "b", "On another issue", 100).unwrap();

    db.append(
        "a",
        1,
        &[IssueEvent::TitleChanged {
            title: "Updated".into(),
        }],
    )
    .unwrap();
    db.catch_up().unwrap();
    assert_eq!(db.get("a").unwrap().unwrap().version, 2);
    let comments = db.list_comments("a", 100, 0).unwrap();
    let ids: Vec<_> = comments.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["first", "tie", "later"]);
    assert_eq!(comments[0].body, " First message ");
    assert_eq!(db.list_comments("a", 1, 1).unwrap(), comments[1..2]);
    assert_eq!(db.list_comments("b", 100, 0).unwrap().len(), 1);
    assert!(matches!(
        db.list_comments("other", 100, 0),
        Err(Error::NotFound)
    ));

    drop(db);
    let reopened = fixture.open();
    reopened.rebuild().unwrap();
    reopened.catch_up().unwrap();
    assert_eq!(reopened.list_comments("a", 100, 0).unwrap(), comments);
}

#[test]
fn comment_body_rejects_blank_and_over_limit_but_preserves_markdown() {
    use kanri_domain::comment::CommentEvent;
    assert!(CommentEvent::post(" \n \t".into(), 0).is_err());
    assert!(CommentEvent::post("x".repeat(10_001), 0).is_err());
    let body = "  - one\n\n  - two\n".to_owned();
    let comment = CommentEvent::post(body.clone(), 123)
        .unwrap()
        .comment("c".into(), "i".into());
    assert_eq!(comment.body, body);
    assert_eq!(comment.created_at, 123);
}

#[test]
fn subtasks_inherit_project_and_replay_without_changing_the_parent() {
    use kanri_domain::project::{ProjectEvent, ProjectRepository};
    let fixture = Fixture::new();
    let db = fixture.open();
    db.create_project(
        "project",
        &ProjectEvent::create("APP".into(), "App".into()).unwrap(),
    )
    .unwrap();
    let event = || Issue::create("Parent".into(), "".into()).unwrap();
    db.create_in_project("parent", "project", event()).unwrap();
    db.append("unassigned", 0, &[event()]).unwrap();
    assert!(matches!(
        db.create_subtask("x", "unknown", "No parent".into(), "".into()),
        Err(Error::NotFound)
    ));
    assert_eq!(
        db.create_subtask("one", "parent", "First".into(), "".into())
            .unwrap()
            .unwrap()
            .key,
        "APP-2"
    );
    assert_eq!(
        db.create_subtask("two", "parent", "Second".into(), "".into())
            .unwrap()
            .unwrap()
            .key,
        "APP-3"
    );
    assert!(
        db.create_subtask("other", "unassigned", "Other".into(), "".into())
            .unwrap()
            .is_none()
    );
    assert!(matches!(
        db.create_subtask("nested", "one", "Nested".into(), "".into()),
        Err(Error::Invalid(_))
    ));
    assert_eq!(db.load("parent").unwrap().len(), 1);
    db.catch_up().unwrap();
    let request = ListIssues {
        limit: 1,
        offset: None,
        cursor: None,
        status: None,
        project_id: None,
    };
    let page = db.list_subtasks("parent", request.clone()).unwrap();
    assert_eq!(page.issues[0].id, "two");
    let next = db
        .list_subtasks(
            "parent",
            ListIssues {
                cursor: page.next_cursor,
                ..request.clone()
            },
        )
        .unwrap();
    assert_eq!(next.issues[0].id, "one");
    assert!(next.next_cursor.is_none());
    assert_eq!(next.issues[0].parent_id.as_deref(), Some("parent"));
    assert_eq!(next.issues[0].project_id.as_deref(), Some("project"));
    assert_eq!(
        db.list_subtasks("unassigned", request.clone())
            .unwrap()
            .issues[0]
            .id,
        "other"
    );
    assert!(matches!(
        db.list_subtasks("unknown", request.clone()),
        Err(Error::NotFound)
    ));
    db.rebuild().unwrap();
    assert_eq!(
        db.list_subtasks("parent", request).unwrap().issues,
        page.issues
    );
    assert_eq!(
        db.get_by_key("APP-2")
            .unwrap()
            .unwrap()
            .parent_id
            .as_deref(),
        Some("parent")
    );
}

#[test]
fn assignee_changes_validate_users_and_replay_without_touching_user_records() {
    use kanri_domain::user::{User, UserReader, UserRepository};
    let fixture = Fixture::new();
    let db = fixture.open();
    db.append("i", 0, &[Issue::create("Issue".into(), "".into()).unwrap()])
        .unwrap();
    let assign = |user_id: Option<&str>| IssueEvent::AssigneeChanged {
        assignee_id: user_id.map(str::to_owned),
    };
    assert!(matches!(
        db.append("i", 1, &[assign(Some("missing"))]),
        Err(Error::UserNotFound)
    ));
    assert_eq!(db.load("i").unwrap().len(), 1);
    db.insert_user(&User::create("a".into(), "Alex").unwrap())
        .unwrap();
    db.insert_user(&User::create("b".into(), "Alex").unwrap())
        .unwrap();
    assert_eq!(db.list_users(1, 1).unwrap()[0].id, "b");
    assert_eq!(db.append("i", 1, &[assign(Some("a"))]).unwrap(), 2);
    assert!(matches!(
        db.append("i", 1, &[assign(Some("b"))]),
        Err(Error::Conflict)
    ));
    db.rebuild().unwrap();
    let issue = db.get("i").unwrap().unwrap();
    assert_eq!(issue.assignee_id.as_deref(), Some("a"));
    assert!(issue.change_assignee(Some("a".into())).is_empty());
    db.append("i", issue.version, &issue.change_assignee(None))
        .unwrap();
    db.rebuild().unwrap();
    assert!(db.get("i").unwrap().unwrap().assignee_id.is_none());
    assert_eq!(db.get_user("a").unwrap().unwrap().display_name, "Alex");
}

#[test]
fn existing_comment_views_upgrade_without_inventing_an_author() {
    use kanri_domain::comment::{CommentEvent, CommentReader, CommentRepository};
    let fixture = Fixture::new();
    let db = fixture.open();
    db.append(
        "legacy",
        0,
        &[Issue::create("Legacy".into(), String::new()).unwrap()],
    )
    .unwrap();
    db.post_comment(
        "old",
        "legacy",
        &CommentEvent::post("Text".into(), 1).unwrap(),
    )
    .unwrap();
    db.catch_up().unwrap();
    let conn = rusqlite::Connection::open(fixture.0.join("test.sqlite3")).unwrap();
    conn.execute("ALTER TABLE comment_views DROP COLUMN author_id", [])
        .unwrap();
    drop(conn);
    let upgraded = fixture.open();
    let comments = upgraded.list_comments("legacy", 10, 0).unwrap();
    assert_eq!(comments[0].author_id, None);
    upgraded.rebuild().unwrap();
    assert_eq!(upgraded.list_comments("legacy", 10, 0).unwrap(), comments);
}
