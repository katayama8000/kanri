use crate::Error;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    pub id: String,
    pub issue_id: String,
    pub body: String,
    pub created_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CommentEvent {
    CommentPosted { body: String, created_at: u64 },
}

impl CommentEvent {
    pub fn post(body: String, created_at: u64) -> Result<Self, Error> {
        if body.trim().is_empty() || body.chars().count() > 10_000 {
            return Err(Error::Invalid(
                "comment must contain 1 to 10000 characters and not be blank",
            ));
        }
        Ok(Self::CommentPosted { body, created_at })
    }

    pub fn comment(self, id: String, issue_id: String) -> Comment {
        let Self::CommentPosted { body, created_at } = self;
        Comment {
            id,
            issue_id,
            body,
            created_at,
        }
    }
}

pub trait CommentRepository: Send + Sync {
    fn post_comment(&self, id: &str, issue_id: &str, event: &CommentEvent) -> Result<(), Error>;
}

pub trait CommentReader: Send + Sync {
    fn list_comments(&self, issue_id: &str, limit: u32, offset: u32)
    -> Result<Vec<Comment>, Error>;
}
