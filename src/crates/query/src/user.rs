use kanri_domain::{
    Error,
    user::{User, UserReader},
};
use std::sync::Arc;

#[derive(Clone)]
pub struct UserQueries(Arc<dyn UserReader>);

impl UserQueries {
    pub fn new(reader: Arc<dyn UserReader>) -> Self {
        Self(reader)
    }
    pub fn list(&self, limit: u32, offset: u32) -> Result<Vec<User>, Error> {
        if !(1..=100).contains(&limit) {
            return Err(Error::Invalid("limit must be between 1 and 100"));
        }
        self.0.list_users(limit, offset)
    }
}
