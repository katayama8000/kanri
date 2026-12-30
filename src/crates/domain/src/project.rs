use crate::Error;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub key: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub my_role: Option<Role>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ProjectEvent {
    Created { key: String, name: String },
}

impl ProjectEvent {
    pub fn create(key: String, name: String) -> Result<Self, Error> {
        let key = key.trim().to_ascii_uppercase();
        if !(2..=10).contains(&key.len())
            || !key.as_bytes()[0].is_ascii_uppercase()
            || !key
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            return Err(Error::Invalid(
                "project key must be 2 to 10 ASCII letters or digits and start with a letter",
            ));
        }
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 100 {
            return Err(Error::Invalid(
                "project name must contain 1 to 100 characters",
            ));
        }
        Ok(Self::Created {
            key,
            name: name.into(),
        })
    }

    pub fn project(&self, id: String) -> Project {
        let Self::Created { key, name } = self;
        Project {
            id,
            key: key.clone(),
            name: name.clone(),
            my_role: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Admin,
    Member,
    Viewer,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::Member => "member",
            Self::Viewer => "viewer",
        }
    }
}
impl std::str::FromStr for Role {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        match s {
            "admin" => Ok(Self::Admin),
            "member" => Ok(Self::Member),
            "viewer" => Ok(Self::Viewer),
            _ => Err(Error::Invalid("expected admin, member or viewer")),
        }
    }
}

#[derive(Serialize)]
pub struct ProjectMember {
    pub user_id: String,
    pub display_name: String,
    pub role: Role,
}

pub trait ProjectRepository: Send + Sync {
    fn change_member(&self, project: &str, user: &str, role: Option<Role>) -> Result<(), Error>;
    fn create_project(&self, id: &str, event: &ProjectEvent) -> Result<(), Error>;
}

pub trait ProjectReader: Send + Sync {
    fn members(&self, project: &str) -> Result<Vec<ProjectMember>, Error>;
    fn get_project(&self, id: &str) -> Result<Option<Project>, Error>;
    fn list_projects(&self, limit: u32, offset: u32) -> Result<Vec<Project>, Error>;
}
