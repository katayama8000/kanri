use kanri_command::{comment::CommentCommands, issue::IssueCommands, project::ProjectCommands};
use kanri_domain::{
    Error,
    comment::CommentReader,
    issue::{IssueRepository, Status},
    project::ProjectReader,
    user::UserReader,
};
use kanri_infrastructure::Sqlite;
use std::sync::Arc;

const PROJECTS: &[(&str, &str)] = &[("APP", "Product"), ("CORE", "Platform")];
const ISSUES: &[(usize, Status, &str, &str)] = &[
    (
        0,
        Status::InProgress,
        "Keep issue details open while triaging",
        "Show details beside the list so triage does not interrupt navigation.",
    ),
    (
        1,
        Status::InProgress,
        "Verify recovery after rebuilding projections",
        "Compare issue keys and comment order before and after rebuilding from event logs.",
    ),
    (
        0,
        Status::Todo,
        "Draft keyboard navigation shortcuts",
        "Start with moving between issues and closing an open issue.",
    ),
    (
        0,
        Status::Todo,
        "Show an empty state in new projects",
        "Give teams a clear starting point before the first issue is created.",
    ),
    (
        1,
        Status::Todo,
        "Capture projection lag in local logs",
        "Record how far the current read model is behind the latest write.",
    ),
    (
        0,
        Status::Backlog,
        "Explore saved filters for triage",
        "Start with the filters people repeat most often.",
    ),
    (
        1,
        Status::Backlog,
        "Add a database integrity check command",
        "Check for inconsistent event positions without writing to the database.",
    ),
    (
        0,
        Status::Done,
        "Add project-scoped issue keys",
        "Use a stable prefix and sequence number for each project.",
    ),
    (
        1,
        Status::Done,
        "Replay the comment read model",
        "Rebuild the list from posted events in the same order.",
    ),
    (
        0,
        Status::Canceled,
        "Build a separate dashboard for issue counts",
        "The grouped issue list makes an extra dashboard unnecessary for now.",
    ),
];
const COMMENTS: &[(usize, &str)] = &[
    (0, "Let’s keep the list visible while reading the issue."),
    (0, "On a narrow screen, the details can sit below the list."),
    (
        1,
        "Remember to compare the order for comments posted in the same millisecond.",
    ),
    (7, "The issue key stayed the same after a rebuild."),
];

fn fixture_id(group: u8, index: usize) -> String {
    format!("00000000-0000-4000-80{group:02x}-{:012x}", index + 1)
}

pub fn run(db: &Sqlite) -> Result<(usize, usize, usize, usize), Error> {
    db.catch_up()?;
    let repo = Arc::new(db.clone());
    let projects = ProjectCommands::new(repo.clone());
    let issues = IssueCommands::new(repo.clone());
    let comments = CommentCommands::new(repo);
    let mut created = (0, 0, 0, 0);
    for (i, name) in ["Alex Morgan", "Jamie Chen", "Sam Rivera"]
        .into_iter()
        .enumerate()
    {
        let id = fixture_id(4, i);
        if db.get_user(&id)?.is_none() {
            kanri_command::user::create_user(db, id, name)?;
            created.3 += 1;
        }
    }
    for (i, &(key, name)) in PROJECTS.iter().enumerate() {
        let id = fixture_id(1, i);
        if db.get_project(&id)?.is_none() {
            projects.create(id, key.into(), name.into())?;
            created.0 += 1;
        }
    }
    for (i, &(project, status, title, description)) in ISSUES.iter().enumerate() {
        let id = fixture_id(2, i);
        if db.load(&id)?.is_empty() {
            issues.create_in_project(
                &id,
                &fixture_id(1, project),
                title.into(),
                description.into(),
                Default::default(),
            )?;
            let mut version = 1;
            if status != Status::Backlog {
                version =
                    issues.edit(&id, version, None, None, Some(status), Default::default())?;
            }
            if i < 2 {
                issues.set_assignee(&id, version, Some(fixture_id(4, i)))?;
            }
            created.1 += 1;
        }
    }
    db.catch_up()?;
    for (i, &(issue, body)) in COMMENTS.iter().enumerate() {
        let issue_id = fixture_id(2, issue);
        let id = fixture_id(3, i);
        if !contains_comment(db, &issue_id, &id)? {
            let timestamp = 1_796_993_400_000 + i as u64 * 60_000;
            comments.post(id, issue_id, body.into(), timestamp)?;
            created.2 += 1;
        }
    }
    db.catch_up()?;
    Ok(created)
}

fn contains_comment(db: &Sqlite, issue_id: &str, id: &str) -> Result<bool, Error> {
    let mut offset = 0;
    loop {
        let page = db.list_comments(issue_id, 100, offset)?;
        if page.iter().any(|item| item.id == id) {
            return Ok(true);
        }
        if page.len() < 100 {
            return Ok(false);
        }
        offset += 100;
    }
}
