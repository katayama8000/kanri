use kanri_domain::{
    Error,
    issue::{Issue, IssuePage, IssueReader, ListIssues},
};
use std::sync::Arc;

#[derive(Clone)]
pub struct IssueQueries {
    reader: Arc<dyn IssueReader>,
}
impl IssueQueries {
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
        validate_page(&request)?;
        self.reader.list(request)
    }
    pub fn list_subtasks(&self, parent_id: &str, request: ListIssues) -> Result<IssuePage, Error> {
        validate_page(&request)?;
        self.reader.list_subtasks(parent_id, request)
    }
}

fn validate_page(request: &ListIssues) -> Result<(), Error> {
    if !(1..=100).contains(&request.limit) {
        return Err(Error::Invalid("limit must be between 1 and 100"));
    }
    if request.cursor.is_some_and(|cursor| cursor <= 0) {
        return Err(Error::Invalid("cursor must be positive"));
    }
    if request.cursor.is_some() && request.offset.is_some() {
        return Err(Error::Invalid("cursor and offset cannot be used together"));
    }
    Ok(())
}
