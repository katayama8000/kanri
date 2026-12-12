use kanri_domain::{
    Error,
    comment::{Comment, CommentEvent, CommentRepository},
};
use std::sync::Arc;

#[derive(Clone)]
pub struct CommentCommands(Arc<dyn CommentRepository>);

impl CommentCommands {
    pub fn new(repository: Arc<dyn CommentRepository>) -> Self {
        Self(repository)
    }
    pub fn post(
        &self,
        id: String,
        issue_id: String,
        body: String,
        created_at: u64,
    ) -> Result<Comment, Error> {
        let event = CommentEvent::post(body, created_at)?;
        self.0.post_comment(&id, &issue_id, &event)?;
        Ok(event.comment(id, issue_id))
    }
}
