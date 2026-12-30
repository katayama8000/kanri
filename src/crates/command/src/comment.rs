use kanri_domain::{
    Error,
    comment::{Comment, CommentEvent, CommentRepository},
};
use std::sync::Arc;

#[derive(Clone)]
pub struct CommentCommands {
    repository: Arc<dyn CommentRepository>,
    author_id: Option<String>,
}

impl CommentCommands {
    pub fn new(repository: Arc<dyn CommentRepository>) -> Self {
        Self {
            repository,
            author_id: None,
        }
    }
    pub fn with_author(mut self, author_id: Option<String>) -> Self {
        self.author_id = author_id;
        self
    }
    pub fn post(
        &self,
        id: String,
        issue_id: String,
        body: String,
        created_at: u64,
    ) -> Result<Comment, Error> {
        let event = CommentEvent::post_as(body, created_at, self.author_id.clone())?;
        self.repository.post_comment(&id, &issue_id, &event)?;
        Ok(event.comment(id, issue_id))
    }
}
