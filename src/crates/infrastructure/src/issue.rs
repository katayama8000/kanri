use super::{Sqlite, storage};
use kanri_domain::{
    Error,
    issue::{
        Issue, IssueAssignment, IssueEvent, IssuePage, IssueReader, IssueRepository, ListIssues,
        Status,
    },
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::collections::BTreeSet;

impl Sqlite {
    fn insert_event(
        &self,
        tx: &Connection,
        id: &str,
        version: u64,
        event: &IssueEvent,
    ) -> Result<(), Error> {
        tx.execute(
            "INSERT INTO issue_events(issue_id,version,payload,actor_id,occurred_at)
            VALUES (?,?,?,?,CAST(unixepoch('subsec') * 1000 AS INTEGER))",
            params![
                id,
                version,
                serde_json::to_string(event).map_err(storage)?,
                self.actor
            ],
        )
        .map_err(storage)?;
        Ok(())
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
}

impl IssueRepository for Sqlite {
    fn load(&self, id: &str) -> Result<Vec<IssueEvent>, Error> {
        let conn = self.connect()?;
        self.require_issue(&conn, id)?;
        load_events(&conn, id, None)
    }
    fn append(&self, id: &str, expected: u64, events: &[IssueEvent]) -> Result<u64, Error> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        if expected == 0 && self.actor.is_some() {
            return Err(Error::Invalid("project_id is required when signed in"));
        }
        self.require_issue_write(&tx, id)?;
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
            if let IssueEvent::AssigneeChanged {
                assignee_id: Some(user_id),
            } = event
            {
                let exists: bool = tx
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM users WHERE id = ?)",
                        [user_id],
                        |row| row.get(0),
                    )
                    .map_err(storage)?;
                if !exists {
                    return Err(Error::UserNotFound);
                }
            }
            version += 1;
            self.insert_event(&tx, id, version, event)?;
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
        self.require_project_write(&tx, project_id)?;
        let chosen = allocate_assignment(&tx, project_id)?;
        *assignment = Some(chosen.clone());
        self.insert_event(&tx, id, 1, &event)?;
        tx.commit().map_err(storage)?;
        (self.event_committed)();
        Ok(chosen)
    }

    fn create_planned_subtask(
        &self,
        id: &str,
        parent_id: &str,
        title: String,
        description: String,
        planning: kanri_domain::planning::Planning,
    ) -> Result<Option<IssueAssignment>, Error> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        // Parent and project come from the command-side history, not a potentially stale view.
        self.require_issue_write(&tx, parent_id)?;
        let history = load_events(&tx, parent_id, None)?;
        let parent = Issue::replay(parent_id.into(), history)
            .map_err(storage)?
            .ok_or(Error::NotFound)?;
        let mut event = parent.create_subtask(title, description, planning)?;
        let chosen = parent
            .project_id
            .as_deref()
            .map(|project| allocate_assignment(&tx, project))
            .transpose()?;
        if let IssueEvent::Created { assignment, .. } = &mut event {
            *assignment = chosen.clone();
        }
        self.insert_event(&tx, id, 1, &event)?;
        tx.commit().map_err(storage)?;
        (self.event_committed)();
        Ok(chosen)
    }
}

fn allocate_assignment(tx: &Connection, project_id: &str) -> Result<IssueAssignment, Error> {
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
    Ok(IssueAssignment {
        project_id: project_id.to_owned(),
        key: format!("{prefix}-{number}"),
        number,
    })
}

impl IssueReader for Sqlite {
    fn activity(
        &self,
        id: &str,
        after: u64,
        limit: u32,
    ) -> Result<Vec<kanri_domain::activity::Activity>, Error> {
        self.read_activity(id, after, limit)
    }
    fn get(&self, id: &str) -> Result<Option<Issue>, Error> {
        let data = self
            .connect()?
            .query_row(
                "SELECT issue_json FROM issue_views WHERE issue_id = ?1
                 AND (?2 IS NULL OR json_extract(issue_json, '$.project_id') IN
                      (SELECT project_id FROM project_members WHERE user_id = ?2))",
                params![id, self.actor],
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
                "SELECT issue_json FROM issue_views WHERE json_extract(issue_json, '$.key') = ?1
                 AND (?2 IS NULL OR json_extract(issue_json, '$.project_id') IN
                      (SELECT project_id FROM project_members WHERE user_id = ?2))",
                params![key, self.actor],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(storage)?;
        data.map(|value| serde_json::from_str(&value).map_err(storage))
            .transpose()
    }
    fn list(&self, request: ListIssues) -> Result<IssuePage, Error> {
        list_views(&self.connect()?, request, None, self.actor.as_deref())
    }

    fn list_subtasks(&self, parent_id: &str, request: ListIssues) -> Result<IssuePage, Error> {
        let mut conn = self.connect()?;
        let tx = conn.transaction().map_err(storage)?;
        self.require_issue(&tx, parent_id)?;
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM issue_views WHERE issue_id = ?)",
                [parent_id],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if !exists {
            return Err(Error::NotFound);
        }
        list_views(&tx, request, Some(parent_id), self.actor.as_deref())
    }
}

fn list_views(
    conn: &Connection,
    request: ListIssues,
    parent_id: Option<&str>,
    actor: Option<&str>,
) -> Result<IssuePage, Error> {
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
               AND (?6 IS NULL OR json_extract(issue_json, '$.parent_id') = ?6)
               AND (?7 IS NULL OR json_extract(issue_json, '$.project_id') IN
                    (SELECT project_id FROM project_members WHERE user_id = ?7))
               AND (?8 IS NULL OR instr(lower(json_extract(issue_json, '$.title')),lower(?8)) > 0)
               AND (?9 IS NULL OR
                    (?9 = 'unassigned' AND json_extract(issue_json, '$.assignee_id') IS NULL)
                    OR json_extract(issue_json, '$.assignee_id') = ?9)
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
                request.project_id,
                parent_id,
                actor,
                request.q,
                request.assignee_id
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
