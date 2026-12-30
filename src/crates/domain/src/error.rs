#[derive(Debug)]
pub enum Error {
    Invalid(&'static str),
    Forbidden,
    NotFound,
    Conflict,
    ProjectNotFound,
    UserNotFound,
    ProjectKeyConflict,
    Storage(Box<dyn std::error::Error + Send + Sync>),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(message) => f.write_str(message),
            Self::Forbidden => f.write_str("insufficient project permissions"),
            Self::NotFound => f.write_str("issue not found"),
            Self::Conflict => f.write_str("issue version conflict"),
            Self::UserNotFound => f.write_str("user not found"),
            Self::ProjectNotFound => f.write_str("project not found"),
            Self::ProjectKeyConflict => f.write_str("project key already exists"),
            Self::Storage(source) => write!(f, "storage error: {source}"),
        }
    }
}
impl std::error::Error for Error {}
