use crate::{Sqlite, storage};
use kanri_domain::{Error, user::User};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

impl Sqlite {
    pub fn for_user(mut self, user: &User) -> Self {
        self.actor = Some(user.id.clone());
        self
    }

    // Local operator commands only. Membership is independent of issue assignment.
    pub fn set_membership(&self, key: &str, user: &str, grant: bool) -> Result<(), Error> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let project: String = tx
            .query_row(
                "SELECT project_id FROM project_events WHERE project_key = ?",
                [key.to_ascii_uppercase()],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?
            .ok_or(Error::ProjectNotFound)?;
        if !tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM users WHERE id = ?)",
                [user],
                |r| r.get::<_, bool>(0),
            )
            .map_err(storage)?
        {
            return Err(Error::UserNotFound);
        }
        let sql = if grant {
            "INSERT INTO project_members(project_id,user_id) VALUES (?,?) ON CONFLICT DO NOTHING"
        } else {
            "DELETE FROM project_members WHERE project_id = ? AND user_id = ?"
        };
        tx.execute(sql, params![project, user]).map_err(storage)?;
        tx.commit().map_err(storage)
    }

    pub(crate) fn require_project(&self, conn: &Connection, project: &str) -> Result<(), Error> {
        if let Some(actor) = &self.actor {
            let member: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM project_members WHERE project_id = ? AND user_id = ?)",
                params![project,actor], |r| r.get(0)
            ).map_err(storage)?;
            if !member {
                return Err(Error::ProjectNotFound);
            }
        }
        Ok(())
    }

    // Use the immutable creation event even when the read model has not caught up.
    pub(crate) fn require_issue(&self, conn: &Connection, issue: &str) -> Result<(), Error> {
        if let Some(actor) = &self.actor {
            let member: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM issue_events e JOIN project_members m
                 ON m.project_id = json_extract(e.payload, '$.assignment.project_id')
                 WHERE e.issue_id = ? AND e.version = 1 AND m.user_id = ?)",
                    params![issue, actor],
                    |r| r.get(0),
                )
                .map_err(storage)?;
            if !member {
                return Err(Error::NotFound);
            }
        }
        Ok(())
    }
}
