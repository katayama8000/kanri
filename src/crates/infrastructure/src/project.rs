use super::{Sqlite, storage};
use kanri_domain::{
    Error,
    project::{Project, ProjectEvent, ProjectMember, ProjectReader, ProjectRepository, Role},
};
use rusqlite::{OptionalExtension, TransactionBehavior, params};

impl ProjectRepository for Sqlite {
    fn change_member(&self, project: &str, user: &str, role: Option<Role>) -> Result<(), Error> {
        self.manage_member(project, user, role)
    }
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
                "INSERT INTO project_members(project_id,user_id,role) VALUES (?,?,'admin')",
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
    fn members(&self, project: &str) -> Result<Vec<ProjectMember>, Error> {
        self.project_members(project)
    }
    fn get_project(&self, id: &str) -> Result<Option<Project>, Error> {
        let data = self
            .connect()?
            .query_row(
                "SELECT json_set(p.project_json,'$.my_role',m.role) FROM project_views p
                 LEFT JOIN project_members m ON m.project_id=p.project_id AND m.user_id=?2
                 WHERE p.project_id=?1 AND (?2 IS NULL OR m.role IS NOT NULL)",
                params![id, self.actor],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(storage)?;
        data.map(|value| serde_json::from_str(&value).map_err(storage))
            .transpose()
    }
    fn list_projects(&self, limit: u32, offset: u32) -> Result<Vec<Project>, Error> {
        let conn = self.connect()?;
        let mut stmt = conn
            .prepare(
                "SELECT json_set(p.project_json,'$.my_role',m.role) FROM project_views p
             LEFT JOIN project_members m ON m.project_id=p.project_id AND m.user_id=?1
             WHERE ?1 IS NULL OR m.role IS NOT NULL
             ORDER BY created_position DESC LIMIT ?2 OFFSET ?3",
            )
            .map_err(storage)?;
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
