use kanri_domain::{
    Error,
    comment::{Comment, CommentReader},
};
use std::sync::Arc;

#[derive(Clone)]
pub struct CommentQueries(Arc<dyn CommentReader>);

impl CommentQueries {
    pub fn new(reader: Arc<dyn CommentReader>) -> Self {
        Self(reader)
    }
    pub fn list(&self, issue_id: &str, limit: u32, offset: u32) -> Result<Vec<Comment>, Error> {
        if !(1..=100).contains(&limit) {
            return Err(Error::Invalid("limit must be between 1 and 100"));
        }
        self.0.list_comments(issue_id, limit, offset)
    }
}
