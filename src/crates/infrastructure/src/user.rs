use super::{Sqlite, storage};
use kanri_domain::{
    Error,
    user::{User, UserReader, UserRepository},
};
use rusqlite::{OptionalExtension, params};

impl UserRepository for Sqlite {
    fn insert_user(&self, user: &User) -> Result<(), Error> {
        self.connect()?
            .execute(
                "INSERT INTO users(id, display_name) VALUES (?, ?)",
                params![user.id, user.display_name],
            )
            .map_err(storage)?;
        Ok(())
    }
}

impl UserReader for Sqlite {
    fn get_user(&self, id: &str) -> Result<Option<User>, Error> {
        self.connect()?
            .query_row(
                "SELECT id, display_name FROM users WHERE id = ?",
                [id],
                |row| {
                    Ok(User {
                        id: row.get(0)?,
                        display_name: row.get(1)?,
                    })
                },
            )
            .optional()
            .map_err(storage)
    }

    fn list_users(&self, limit: u32, offset: u32) -> Result<Vec<User>, Error> {
        let conn = self.connect()?;
        let mut statement = conn.prepare(
            "SELECT id, display_name FROM users ORDER BY display_name COLLATE NOCASE, id LIMIT ? OFFSET ?",
        ).map_err(storage)?;
        let rows = statement
            .query_map(params![limit, offset], |row| {
                Ok(User {
                    id: row.get(0)?,
                    display_name: row.get(1)?,
                })
            })
            .map_err(storage)?;
        rows.collect::<Result<_, _>>().map_err(storage)
    }
}
