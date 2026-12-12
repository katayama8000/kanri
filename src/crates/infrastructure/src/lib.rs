mod comment;
mod project;

use kanri_domain::{
    Error,
    issue::{
        Issue, IssueAssignment, IssueEvent, IssuePage, IssueReader, IssueRepository, ListIssues,
        Status,
    },
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

const SCHEMA: &str = include_str!("../../../../sql/create.sql");

#[derive(Clone)]
pub struct Sqlite {
    path: PathBuf,
    event_committed: Arc<dyn Fn() + Send + Sync>,
}

impl Sqlite {
    pub fn open(
        path: impl AsRef<Path>,
        event_committed: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, Error> {
        let db = Self {
            path: path.as_ref().into(),
            event_committed: Arc::new(event_committed),
        };
        let conn = db.connect()?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(storage)?;
        conn.execute_batch(SCHEMA).map_err(storage)?;
        Ok(db)
    }
    fn connect(&self) -> Result<Connection, Error> {
        let conn = Connection::open(&self.path).map_err(storage)?;
        conn.busy_timeout(Duration::from_secs(5)).map_err(storage)?;
        Ok(conn)
    }

    /// Returns the number of log positions consumed, not the number of issues changed.
    pub fn project_batch(&self) -> Result<usize, Error> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let last = tx
            .query_row(
                "SELECT position FROM issue_projection_checkpoint WHERE id = 1",
                [],
                |row| row.get::<_, i64>(0),
            )
            .map_err(storage)?;
        let events = {
            let mut stmt = tx.prepare("SELECT position, issue_id FROM issue_events WHERE position > ? ORDER BY position LIMIT 128").map_err(storage)?;
            stmt.query_map([last], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?
        };
        if let Some((position, _)) = events.last() {
            let affected: BTreeSet<_> = events.iter().map(|(_, id)| id).collect();
            for id in affected {
                let first = tx
                    .query_row(
                        "SELECT position FROM issue_events WHERE issue_id = ? AND version = 1",
                        [id],
                        |row| row.get::<_, i64>(0),
                    )
                    .map_err(storage)?;
                let history = load_events(&tx, id, Some(*position))?;
                let issue = Issue::replay(id.clone(), history)
                    .map_err(storage)?
                    .ok_or_else(|| storage(Error::NotFound))?;
                let json = serde_json::to_string(&issue).map_err(storage)?;
                tx.execute(
                    "INSERT INTO issue_views(issue_id, issue_json, created_position) VALUES (?, ?, ?)
                     ON CONFLICT(issue_id) DO UPDATE SET issue_json = excluded.issue_json",
                    params![id, json, first],
                ).map_err(storage)?;
            }
            tx.execute(
                "UPDATE issue_projection_checkpoint SET position = ? WHERE id = 1",
                [position],
            )
            .map_err(storage)?;
        }
        tx.commit().map_err(storage)?;
        Ok(events.len())
    }

    pub fn catch_up(&self) -> Result<(), Error> {
        self.project_new_projects()?;
        while self.project_batch()? != 0 {}
        while self.project_comment_batch()? != 0 {}
        Ok(())
    }

    /// Call with the HTTP server stopped. Only the derived view is reset.
    pub fn rebuild(&self) -> Result<(), Error> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        tx.execute("DELETE FROM comment_views", [])
            .map_err(storage)?;
        tx.execute("DELETE FROM project_views", [])
            .map_err(storage)?;
        tx.execute("DELETE FROM issue_views", []).map_err(storage)?;
        tx.execute(
            "UPDATE issue_projection_checkpoint SET position = 0 WHERE id = 1",
            [],
        )
        .map_err(storage)?;
        tx.commit().map_err(storage)?;
        self.catch_up()
    }
}

impl IssueRepository for Sqlite {
    fn load(&self, id: &str) -> Result<Vec<IssueEvent>, Error> {
        load_events(&self.connect()?, id, None)
    }
    fn append(&self, id: &str, expected: u64, events: &[IssueEvent]) -> Result<u64, Error> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let mut version = tx
            .query_row(
                "SELECT COALESCE(MAX(version),0) FROM issue_events WHERE issue_id = ?",
                [id],
                |row| row.get::<_, u64>(0),
            )
            .map_err(storage)?;
        if version != expected {
            return Err(Error::Conflict);
        }
        for event in events {
            version += 1;
            tx.execute(
                "INSERT INTO issue_events(issue_id, version, payload) VALUES (?, ?, ?)",
                params![id, version, serde_json::to_string(event).map_err(storage)?],
            )
            .map_err(storage)?;
        }
        tx.commit().map_err(storage)?;
        if !events.is_empty() {
            (self.event_committed)();
        }
        Ok(version)
    }
    fn create_in_project(
        &self,
        id: &str,
        project_id: &str,
        mut event: IssueEvent,
    ) -> Result<IssueAssignment, Error> {
        let IssueEvent::Created { assignment, .. } = &mut event else {
            return Err(Error::Invalid("expected an issue creation event"));
        };
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let prefix = tx
            .query_row(
                "SELECT project_key FROM project_events WHERE project_id = ?",
                [project_id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(storage)?
            .ok_or(Error::ProjectNotFound)?;
        let last: u64 = tx
            .query_row(
                "SELECT COALESCE(MAX(json_extract(payload, '$.assignment.number')), 0)
             FROM issue_events
             WHERE version = 1 AND json_type(payload, '$.assignment') = 'object'
               AND json_extract(payload, '$.assignment.project_id') = ?",
                [project_id],
                |row| row.get(0),
            )
            .map_err(storage)?;
        let number = last
            .checked_add(1)
            .filter(|number| i64::try_from(*number).is_ok())
            .ok_or_else(|| storage(std::io::Error::other("project issue number exhausted")))?;
        let chosen = IssueAssignment {
            project_id: project_id.to_owned(),
            key: format!("{prefix}-{number}"),
            number,
        };
        *assignment = Some(chosen.clone());
        tx.execute(
            "INSERT INTO issue_events(issue_id, version, payload) VALUES (?, 1, ?)",
            params![id, serde_json::to_string(&event).map_err(storage)?],
        )
        .map_err(storage)?;
        tx.commit().map_err(storage)?;
        (self.event_committed)();
        Ok(chosen)
    }
}

impl IssueReader for Sqlite {
    fn get(&self, id: &str) -> Result<Option<Issue>, Error> {
        let data = self
            .connect()?
            .query_row(
                "SELECT issue_json FROM issue_views WHERE issue_id = ?",
                [id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(storage)?;
        data.map(|value| serde_json::from_str(&value).map_err(storage))
            .transpose()
    }
    fn get_by_key(&self, key: &str) -> Result<Option<Issue>, Error> {
        let data = self
            .connect()?
            .query_row(
                "SELECT issue_json FROM issue_views WHERE json_extract(issue_json, '$.key') = ?",
                [key],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(storage)?;
        data.map(|value| serde_json::from_str(&value).map_err(storage))
            .transpose()
    }
    fn list(&self, request: ListIssues) -> Result<IssuePage, Error> {
        let conn = self.connect()?;
        let status = request.status.map(Status::as_str);
        let mut stmt = conn
            .prepare(
                "SELECT issue_json, created_position FROM issue_views
             WHERE (?1 IS NULL OR created_position < ?1)
               AND (?2 IS NULL OR (
                   CASE json_extract(issue_json, '$.status')
                       WHEN 'open' THEN 'todo'
                       WHEN 'closed' THEN 'done'
                       ELSE json_extract(issue_json, '$.status')
                   END
               ) = ?2)
               AND (?5 IS NULL OR json_extract(issue_json, '$.project_id') = ?5)
             ORDER BY created_position DESC LIMIT ?3 OFFSET ?4",
            )
            .map_err(storage)?;
        let rows = stmt
            .query_map(
                params![
                    request.cursor,
                    status,
                    i64::from(request.limit) + 1,
                    request.offset.unwrap_or(0),
                    request.project_id
                ],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
            )
            .map_err(storage)?;
        let mut issues = Vec::new();
        let mut last_position = None;
        for row in rows {
            let (json, position) = row.map_err(storage)?;
            if issues.len() == request.limit as usize {
                return Ok(IssuePage {
                    issues,
                    next_cursor: last_position,
                });
            }
            issues.push(serde_json::from_str(&json).map_err(storage)?);
            last_position = Some(position);
        }
        Ok(IssuePage {
            issues,
            next_cursor: None,
        })
    }
}

fn load_events(
    conn: &Connection,
    id: &str,
    max_position: Option<i64>,
) -> Result<Vec<IssueEvent>, Error> {
    let mut stmt = conn.prepare("SELECT payload FROM issue_events WHERE issue_id = ? AND position <= ? ORDER BY version").map_err(storage)?;
    let rows = stmt
        .query_map(params![id, max_position.unwrap_or(i64::MAX)], |row| {
            row.get::<_, String>(0)
        })
        .map_err(storage)?;
    rows.map(|row| serde_json::from_str(&row.map_err(storage)?).map_err(storage))
        .collect()
}

fn storage(error: impl std::error::Error + Send + Sync + 'static) -> Error {
    Error::Storage(Box::new(error))
}
