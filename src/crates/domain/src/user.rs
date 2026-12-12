use crate::Error;
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct User {
    pub id: String,
    pub display_name: String,
}

impl User {
    pub fn create(id: String, display_name: &str) -> Result<Self, Error> {
        let name = display_name.trim();
        if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
            return Err(Error::Invalid(
                "display name must be 1 to 100 characters without control characters",
            ));
        }
        Ok(Self {
            id,
            display_name: name.into(),
        })
    }
}

pub trait UserRepository: Send + Sync {
    fn insert_user(&self, user: &User) -> Result<(), Error>;
}

pub trait UserReader: Send + Sync {
    fn get_user(&self, id: &str) -> Result<Option<User>, Error>;
    fn list_users(&self, limit: u32, offset: u32) -> Result<Vec<User>, Error>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_trimmed_and_validated() {
        let name = "Tatsu";
        let user = User::create("id".into(), &format!("  {name} ")).unwrap();
        assert_eq!(user.display_name, name);
        for invalid in ["   ", "First\nSecond", &"x".repeat(101)] {
            assert!(matches!(
                User::create("id".into(), invalid),
                Err(Error::Invalid(_))
            ));
        }
    }
}
