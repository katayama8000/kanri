use kanri_domain::Error;
use rusqlite::{Connection, TransactionBehavior};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

const SCHEMA: &str = include_str!("../../../../sql/create.sql");

#[derive(Clone)]
pub struct Sqlite {
    path: PathBuf,
    pub(crate) actor: Option<String>,
    pub(crate) event_committed: Arc<dyn Fn() + Send + Sync>,
}

impl Sqlite {
    pub fn open(
        path: impl AsRef<Path>,
        event_committed: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, Error> {
        let db = Self {
            actor: None,
            path: path.as_ref().into(),
            event_committed: Arc::new(event_committed),
        };
        let mut conn = db.connect()?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(storage)?;
        conn.execute_batch(SCHEMA).map_err(storage)?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let has_metadata: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('issue_events') WHERE name='actor_id')",
            [],
            |row| row.get(0),
        ).map_err(storage)?;
        if !has_metadata {
            tx.execute_batch(
                "ALTER TABLE issue_events ADD COLUMN actor_id TEXT;
                ALTER TABLE issue_events ADD COLUMN occurred_at INTEGER;",
            )
            .map_err(storage)?;
        }
        // Existing databases have anonymous comment rows. Leave their authors unset.
        let has_author: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('comment_views') WHERE name='author_id')",
            [],
            |row| row.get(0),
        ).map_err(storage)?;
        if !has_author {
            tx.execute("ALTER TABLE comment_views ADD COLUMN author_id TEXT", [])
                .map_err(storage)?;
        }
        let has_role: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('project_members') WHERE name='role')",
            [], |row| row.get(0),
        ).map_err(storage)?;
        if !has_role {
            tx.execute(
                "ALTER TABLE project_members ADD COLUMN role TEXT NOT NULL DEFAULT 'member'
                CHECK(role IN ('admin','member','viewer'))",
                [],
            )
            .map_err(storage)?;
        }
        tx.commit().map_err(storage)?;
        Ok(db)
    }
    pub(crate) fn connect(&self) -> Result<Connection, Error> {
        let conn = Connection::open(&self.path).map_err(storage)?;
        conn.busy_timeout(Duration::from_secs(5)).map_err(storage)?;
        Ok(conn)
    }

    pub fn catch_up(&self) -> Result<(), Error> {
        self.project_new_projects()?;
        while self.project_batch()? != 0 {}
        while self.project_activity_batch()? != 0 {}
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
        tx.execute("DELETE FROM issue_activity", [])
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

pub(crate) fn storage(error: impl std::error::Error + Send + Sync + 'static) -> Error {
    Error::Storage(Box::new(error))
}
