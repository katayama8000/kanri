use crate::{Sqlite, storage};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use kanri_domain::{Error, user::User};
use rusqlite::{OptionalExtension, params};
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub const SESSION_SECONDS: i64 = 8 * 60 * 60;

pub enum Access {
    LocalDemo,
    SignedIn(User),
    SignInRequired,
}

fn digest(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

impl Sqlite {
    pub fn set_password(&self, id: &str, username: &str, password: &str) -> Result<(), Error> {
        if username.is_empty()
            || username.len() > 64
            || !username
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        {
            return Err(Error::Invalid(
                "use 1-64 letters, digits, dots, underscores or hyphens for the username",
            ));
        }
        if password.chars().count() < 15 || password.len() > 1024 {
            return Err(Error::Invalid(
                "use at least 15 characters and at most 1024 bytes",
            ));
        }
        let salt = SaltString::encode_b64(Uuid::new_v4().as_bytes())
            .map_err(|_| Error::Invalid("salt generation failed"))?;
        let hash = Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map_err(|_| Error::Invalid("password hashing failed"))?
            .to_string();
        let mut conn = self.connect()?;
        let tx = conn.transaction().map_err(storage)?;
        let changed = tx.execute(
            "INSERT INTO password_credentials(user_id, username, password_hash)
             SELECT id, ?2, ?3 FROM users WHERE id = ?1
             ON CONFLICT(user_id) DO UPDATE SET username = excluded.username, password_hash = excluded.password_hash",
            params![id, username, hash],
        ).map_err(|e| if e.sqlite_error_code() == Some(rusqlite::ErrorCode::ConstraintViolation) {
            Error::Invalid("username already in use")
        } else { storage(e) })?;
        if changed == 0 {
            return Err(Error::UserNotFound);
        }
        tx.execute("DELETE FROM sessions WHERE user_id = ?", [id])
            .map_err(storage)?;
        tx.commit().map_err(storage)
    }

    pub fn login(&self, username: &str, password: &str) -> Result<Option<String>, Error> {
        if password.len() > 1024 || username.len() > 64 {
            return Ok(None);
        }
        let mut conn = self.connect()?;
        // Perform the same password verification for unknown names.
        let row = conn
            .query_row(
                "SELECT user_id, username, password_hash FROM password_credentials
             WHERE username = ?1 OR rowid = (SELECT MIN(rowid) FROM password_credentials)
             ORDER BY username = ?1 DESC LIMIT 1",
                [username],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                },
            )
            .optional()
            .map_err(storage)?;
        let Some((id, name, hash)) = row else {
            return Ok(None);
        };
        let parsed = PasswordHash::new(&hash)
            .map_err(|_| storage(std::io::Error::other("invalid credential record")))?;
        if Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_err()
            || name != username
        {
            return Ok(None);
        }
        let token = Uuid::new_v4().simple().to_string();
        let tx = conn.transaction().map_err(storage)?;
        tx.execute("DELETE FROM sessions WHERE expires_at <= unixepoch()", [])
            .map_err(storage)?;
        // A concurrent password reset must invalidate this login too.
        let inserted = tx.execute(
            "INSERT INTO sessions(token_hash, user_id, expires_at)
             SELECT ?1, user_id, unixepoch() + ?2 FROM password_credentials WHERE user_id = ?3 AND password_hash = ?4",
            params![digest(&token), SESSION_SECONDS, id, hash]
        ).map_err(storage)?;
        tx.commit().map_err(storage)?;
        Ok((inserted == 1).then_some(token))
    }

    pub fn access(&self, token: &str) -> Result<Access, Error> {
        let conn = self.connect()?;
        if !conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM password_credentials)",
                [],
                |r| r.get::<_, bool>(0),
            )
            .map_err(storage)?
        {
            return Ok(Access::LocalDemo);
        }
        let user = conn
            .query_row(
                "SELECT u.id, u.display_name FROM users u JOIN sessions s ON s.user_id = u.id
             WHERE s.token_hash = ? AND s.expires_at > unixepoch()",
                [digest(token)],
                |r| {
                    Ok(User {
                        id: r.get(0)?,
                        display_name: r.get(1)?,
                    })
                },
            )
            .optional()
            .map_err(storage)?;
        Ok(user.map_or(Access::SignInRequired, Access::SignedIn))
    }

    pub fn logout(&self, token: &str) -> Result<(), Error> {
        self.connect()?
            .execute("DELETE FROM sessions WHERE token_hash = ?", [digest(token)])
            .map_err(storage)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kanri_domain::user::UserRepository;

    #[test]
    fn expired_sessions_are_rejected_before_cleanup() {
        let path = std::env::temp_dir().join(format!("kanri-{}.sqlite3", Uuid::new_v4()));
        let db = Sqlite::open(&path, || {}).unwrap();
        db.insert_user(&User::create("id".into(), "Ada").unwrap())
            .unwrap();
        db.set_password("id", "ada", "a long test password")
            .unwrap();
        let token = db.login("ada", "a long test password").unwrap().unwrap();
        assert_eq!(
            db.connect()
                .unwrap()
                .execute(
                    "UPDATE sessions SET expires_at = unixepoch() WHERE token_hash = ?",
                    [digest(&token)]
                )
                .unwrap(),
            1
        );
        assert!(matches!(db.access(&token).unwrap(), Access::SignInRequired));
        std::fs::remove_file(path).unwrap();
    }
}
