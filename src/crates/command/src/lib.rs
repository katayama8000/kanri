use kanri_domain::{Error, Issue, Status, port::IssueRepository};
use std::sync::Arc;

#[derive(Clone)]
pub struct CommandHandler {
    repository: Arc<dyn IssueRepository>,
}

impl CommandHandler {
    pub fn new(repository: Arc<dyn IssueRepository>) -> Self {
        Self { repository }
    }
    pub fn create(&self, id: &str, title: String, description: String) -> Result<u64, Error> {
        self.repository
            .append(id, 0, &[Issue::create(title, description)?])
    }
    pub fn edit(
        &self,
        id: &str,
        version: u64,
        title: Option<String>,
        description: Option<String>,
        status: Option<Status>,
    ) -> Result<u64, Error> {
        let issue =
            Issue::replay(id.to_owned(), self.repository.load(id)?)?.ok_or(Error::NotFound)?;
        if issue.version != version {
            return Err(Error::Conflict);
        }
        self.repository
            .append(id, version, &issue.edit(title, description, status)?)
    }
}
