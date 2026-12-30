use super::{Sqlite, storage};
use kanri_domain::{
    Error,
    comment::{Comment, CommentEvent, CommentReader, CommentRepository},
};
use rusqlite::{TransactionBehavior, params};

impl CommentRepository for Sqlite {
    fn post_comment(&self, id: &str, issue_id: &str, event: &CommentEvent) -> Result<(), Error> {
        let CommentEvent::CommentPosted { author_id, .. } = event;
        if author_id != &self.actor {
            return Err(Error::Invalid("comment author must match the current user"));
        }
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        self.require_issue_write(&tx, issue_id)?;
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM issue_events WHERE issue_id = ? AND version = 1)",
                [issue_id],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if !exists {
            return Err(Error::NotFound);
        }
        tx.execute(
            "INSERT INTO comment_events(comment_id, issue_id, payload) VALUES (?, ?, ?)",
            params![id, issue_id, serde_json::to_string(event).map_err(storage)?],
        )
        .map_err(storage)?;
        tx.commit().map_err(storage)?;
        (self.event_committed)();
        Ok(())
    }
}

impl CommentReader for Sqlite {
    fn list_comments(
        &self,
        issue_id: &str,
        limit: u32,
        offset: u32,
    ) -> Result<Vec<Comment>, Error> {
        let mut conn = self.connect()?;
        let tx = conn.transaction().map_err(storage)?;
        self.require_issue(&tx, issue_id)?;
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM issue_views WHERE issue_id = ?)",
                [issue_id],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if !exists {
            return Err(Error::NotFound);
        }
        let mut stmt = tx
            .prepare(
                "SELECT comment_id, body, created_at, author_id FROM comment_views
             WHERE issue_id = ? ORDER BY created_at, posted_position LIMIT ? OFFSET ?",
            )
            .map_err(storage)?;
        let rows = stmt
            .query_map(params![issue_id, limit, offset], |row| {
                Ok(Comment {
                    id: row.get(0)?,
                    issue_id: issue_id.into(),
                    body: row.get(1)?,
                    created_at: row.get(2)?,
                    author_id: row.get(3)?,
                })
            })
            .map_err(storage)?;
        rows.collect::<Result<_, _>>().map_err(storage)
    }
}

impl Sqlite {
    pub(crate) fn project_comment_batch(&self) -> Result<usize, Error> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let events = {
            let mut stmt = tx
                .prepare(
                    "SELECT position, comment_id, issue_id, payload FROM comment_events
                 WHERE position > (SELECT COALESCE(MAX(posted_position), 0) FROM comment_views)
                 ORDER BY position LIMIT 128",
                )
                .map_err(storage)?;
            stmt.query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?
        };
        for (position, id, issue_id, payload) in &events {
            let event: CommentEvent = serde_json::from_str(payload).map_err(storage)?;
            let CommentEvent::CommentPosted {
                body,
                created_at,
                author_id,
            } = event;
            tx.execute(
                "INSERT INTO comment_views(comment_id, issue_id, body, created_at, posted_position,author_id)
                 VALUES (?, ?, ?, ?, ?, ?)",
                params![id, issue_id, body, created_at, position,author_id],
            )
            .map_err(storage)?;
        }
        tx.commit().map_err(storage)?;
        Ok(events.len())
    }
}
