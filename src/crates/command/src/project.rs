use kanri_domain::{
    Error,
    project::{Project, ProjectEvent, ProjectRepository},
};
use std::sync::Arc;

#[derive(Clone)]
pub struct ProjectCommands(Arc<dyn ProjectRepository>);

impl ProjectCommands {
    pub fn new(repository: Arc<dyn ProjectRepository>) -> Self {
        Self(repository)
    }
    pub fn create(&self, id: String, key: String, name: String) -> Result<Project, Error> {
        let event = ProjectEvent::create(key, name)?;
        self.0.create_project(&id, &event)?;
        Ok(event.project(id))
    }
}
