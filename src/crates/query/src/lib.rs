pub mod project;

use kanri_domain::{Error, Issue, IssuePage, ListIssues, port::IssueReader};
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
    pub fn get_by_key(&self, key: &str) -> Result<Issue, Error> {
        self.reader.get_by_key(key)?.ok_or(Error::NotFound)
    }
    pub fn list(&self, request: ListIssues) -> Result<IssuePage, Error> {
        if !(1..=100).contains(&request.limit) {
            return Err(Error::Invalid("limit must be between 1 and 100"));
        }
        if request.cursor.is_some_and(|cursor| cursor <= 0) {
            return Err(Error::Invalid("cursor must be positive"));
        }
        if request.cursor.is_some() && request.offset.is_some() {
            return Err(Error::Invalid("cursor and offset cannot be used together"));
        }
        self.reader.list(request)
    }
}
