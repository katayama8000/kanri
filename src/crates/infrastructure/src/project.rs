use super::{Sqlite, storage};
use kanri_domain::{
    Error,
    project::{Project, ProjectEvent, ProjectReader, ProjectRepository},
};
use rusqlite::{OptionalExtension, TransactionBehavior, params};

impl ProjectRepository for Sqlite {
    fn create_project(&self, id: &str, event: &ProjectEvent) -> Result<(), Error> {
        let ProjectEvent::Created { key, .. } = event;
        let mut conn = self.connect()?;
        let tx = conn.transaction().map_err(storage)?;
        let inserted = tx
            .execute(
                "INSERT INTO project_events(project_id, project_key, payload) VALUES (?, ?, ?)
             ON CONFLICT(project_key) DO NOTHING",
                params![id, key, serde_json::to_string(event).map_err(storage)?],
            )
            .map_err(storage)?;
        if inserted == 0 {
            return Err(Error::ProjectKeyConflict);
        }
        if let Some(actor) = &self.actor {
            tx.execute(
                "INSERT INTO project_members(project_id,user_id) VALUES (?,?)",
                params![id, actor],
            )
            .map_err(storage)?;
        }
        tx.commit().map_err(storage)?;
        (self.event_committed)();
        Ok(())
    }
}

impl ProjectReader for Sqlite {
    fn get_project(&self, id: &str) -> Result<Option<Project>, Error> {
        let data = self
            .connect()?
            .query_row(
                "SELECT project_json FROM project_views WHERE project_id = ?1
                 AND (?2 IS NULL OR project_id IN (SELECT project_id FROM project_members WHERE user_id = ?2))",
                params![id,self.actor],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(storage)?;
        data.map(|value| serde_json::from_str(&value).map_err(storage))
            .transpose()
    }
    fn list_projects(&self, limit: u32, offset: u32) -> Result<Vec<Project>, Error> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT project_json FROM project_views
             WHERE ?1 IS NULL OR project_id IN (SELECT project_id FROM project_members WHERE user_id = ?1)
             ORDER BY created_position DESC LIMIT ? OFFSET ?"
        ).map_err(storage)?;
        let rows = stmt
            .query_map(params![self.actor, limit, offset], |row| {
                row.get::<_, String>(0)
            })
            .map_err(storage)?;
        rows.map(|row| serde_json::from_str(&row.map_err(storage)?).map_err(storage))
            .collect()
    }
}

impl Sqlite {
    pub(crate) fn project_new_projects(&self) -> Result<(), Error> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let rows = {
            let mut stmt = tx
                .prepare(
                    "SELECT position, project_id, payload FROM project_events
                 WHERE position > (SELECT COALESCE(MAX(created_position), 0) FROM project_views)
                 ORDER BY position",
                )
                .map_err(storage)?;
            stmt.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?
        };
        for (position, id, payload) in rows {
            let event: ProjectEvent = serde_json::from_str(&payload).map_err(storage)?;
            let project = event.project(id);
            tx.execute("INSERT INTO project_views(project_id, created_position, project_json) VALUES (?, ?, ?)",
                params![project.id, position, serde_json::to_string(&project).map_err(storage)?]).map_err(storage)?;
        }
        tx.commit().map_err(storage)
    }
}
