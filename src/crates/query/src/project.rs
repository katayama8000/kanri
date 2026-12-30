use kanri_domain::{
    Error,
    project::{Project, ProjectMember, ProjectReader},
};
use std::sync::Arc;

#[derive(Clone)]
pub struct ProjectQueries(Arc<dyn ProjectReader>);

impl ProjectQueries {
    pub fn new(reader: Arc<dyn ProjectReader>) -> Self {
        Self(reader)
    }
    pub fn members(&self, project: &str) -> Result<Vec<ProjectMember>, Error> {
        self.0.members(project)
    }
    pub fn get(&self, id: &str) -> Result<Project, Error> {
        self.0.get_project(id)?.ok_or(Error::ProjectNotFound)
    }
    pub fn list(&self, limit: u32, offset: u32) -> Result<Vec<Project>, Error> {
        if !(1..=100).contains(&limit) {
            return Err(Error::Invalid("limit must be between 1 and 100"));
        }
        self.0.list_projects(limit, offset)
    }
}
