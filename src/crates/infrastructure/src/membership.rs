use crate::{Sqlite, storage};
use kanri_domain::project::{ProjectMember, Role};
use kanri_domain::{Error, user::User};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

impl Sqlite {
    pub fn for_user(mut self, user: &User) -> Self {
        self.actor = Some(user.id.clone());
        self
    }

    // CLI commands identify the project by its stable key.
    fn project_for_key(&self, key: &str) -> Result<String, Error> {
        self.connect()?
            .query_row(
                "SELECT project_id FROM project_events WHERE project_key = ?",
                [key.to_ascii_uppercase()],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?
            .ok_or(Error::ProjectNotFound)
    }

    pub fn set_membership(&self, key: &str, user: &str, grant: bool) -> Result<(), Error> {
        self.update_member(
            &self.project_for_key(key)?,
            user,
            grant.then_some(Role::Member),
            true,
        )
    }

    pub fn set_role(&self, key: &str, user: &str, role: Role) -> Result<(), Error> {
        self.update_member(&self.project_for_key(key)?, user, Some(role), false)
    }

    pub(crate) fn manage_member(
        &self,
        project: &str,
        user: &str,
        role: Option<Role>,
    ) -> Result<(), Error> {
        // Never grant operator privileges to anonymous demo requests.
        if self.actor.is_none() {
            return Err(Error::Forbidden);
        }
        self.update_member(project, user, role, false)
    }

    fn update_member(
        &self,
        project: &str,
        user: &str,
        role: Option<Role>,
        keep_existing: bool,
    ) -> Result<(), Error> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        if let Some(actor) = &self.actor
            && (self.project_role(&tx, project)? != Role::Admin || actor == user)
        {
            return Err(Error::Forbidden);
        }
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
        if let Some(role) = role {
            tx.execute(
                "INSERT INTO project_members(project_id,user_id,role) VALUES (?1,?2,?3)
                  ON CONFLICT(project_id,user_id) DO UPDATE SET role=excluded.role WHERE NOT ?4",
                params![project, user, role.as_str(), keep_existing],
            )
            .map_err(storage)?;
        } else {
            tx.execute(
                "DELETE FROM project_members WHERE project_id=? AND user_id=?",
                params![project, user],
            )
            .map_err(storage)?;
        }
        tx.commit().map_err(storage)
    }

    fn project_role(&self, conn: &Connection, project: &str) -> Result<Role, Error> {
        let actor = self.actor.as_ref().ok_or(Error::Forbidden)?;
        conn.query_row(
            "SELECT role FROM project_members WHERE project_id=? AND user_id=?",
            params![project, actor],
            |r| r.get::<_, String>(0),
        )
        .optional()
        .map_err(storage)?
        .ok_or(Error::ProjectNotFound)?
        .parse()
    }

    pub(crate) fn project_members(&self, project: &str) -> Result<Vec<ProjectMember>, Error> {
        let mut conn = self.connect()?;
        let tx = conn.transaction().map_err(storage)?;
        self.project_role(&tx, project)?;
        let mut stmt=tx.prepare("SELECT u.id,u.display_name,m.role FROM project_members m JOIN users u ON u.id=m.user_id
            WHERE m.project_id=? ORDER BY u.display_name COLLATE NOCASE,u.id").map_err(storage)?;
        let mut rows = stmt.query([project]).map_err(storage)?;
        let mut members = Vec::new();
        while let Some(row) = rows.next().map_err(storage)? {
            members.push(ProjectMember {
                user_id: row.get(0).map_err(storage)?,
                display_name: row.get(1).map_err(storage)?,
                role: row.get::<_, String>(2).map_err(storage)?.parse()?,
            });
        }
        Ok(members)
    }

    pub(crate) fn require_project_write(
        &self,
        conn: &Connection,
        project: &str,
    ) -> Result<(), Error> {
        if self.actor.is_some() && self.project_role(conn, project)? == Role::Viewer {
            return Err(Error::Forbidden);
        }
        Ok(())
    }

    // The creation event is authoritative even before the read model catches up.
    fn issue_role(&self, conn: &Connection, issue: &str) -> Result<Option<Role>, Error> {
        let Some(actor) = &self.actor else {
            return Ok(None);
        };
        let role = conn
            .query_row(
                "SELECT m.role FROM issue_events e JOIN project_members m
            ON m.project_id=json_extract(e.payload,'$.assignment.project_id')
            WHERE e.issue_id=? AND e.version=1 AND m.user_id=?",
                params![issue, actor],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(storage)?
            .ok_or(Error::NotFound)?;
        Ok(Some(role.parse()?))
    }

    pub(crate) fn require_issue(&self, conn: &Connection, issue: &str) -> Result<(), Error> {
        self.issue_role(conn, issue).map(|_| ())
    }

    pub(crate) fn require_issue_write(&self, conn: &Connection, issue: &str) -> Result<(), Error> {
        if self.issue_role(conn, issue)? == Some(Role::Viewer) {
            return Err(Error::Forbidden);
        }
        Ok(())
    }
}
