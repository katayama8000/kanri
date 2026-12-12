use kanri_domain::{Error, Issue, port::IssueReader};
use std::sync::Arc;

#[derive(Clone)]
pub struct QueryHandler {
    reader: Arc<dyn IssueReader>,
}
impl QueryHandler {
    pub fn new(reader: Arc<dyn IssueReader>) -> Self {
        Self { reader }
    }
    pub fn get(&self, id: &str) -> Result<Issue, Error> {
        self.reader.get(id)?.ok_or(Error::NotFound)
    }
    pub fn list(&self, limit: u32, offset: u32) -> Result<Vec<Issue>, Error> {
        if !(1..=100).contains(&limit) {
            return Err(Error::Invalid("limit must be between 1 and 100"));
        }
        self.reader.list(limit, offset)
    }
}
