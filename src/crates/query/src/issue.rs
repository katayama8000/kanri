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
    pub fn activity(
        &self,
        id: &str,
        after: u64,
        limit: u32,
    ) -> Result<Vec<kanri_domain::activity::Activity>, Error> {
        if !(1..=100).contains(&limit) || after > i64::MAX as u64 {
            return Err(Error::Invalid(
                "expected limit 1..100 and a valid after_version",
            ));
        }
        self.reader.activity(id, after, limit)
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
    if request.q.as_ref().is_some_and(|s| s.chars().count() > 200) {
        return Err(Error::Invalid("q must be at most 200 characters"));
    }
    if request
        .assignee_id
        .as_ref()
        .is_some_and(|s| s.trim().is_empty())
    {
        return Err(Error::Invalid("provide an assignee ID or unassigned"));
    }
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
