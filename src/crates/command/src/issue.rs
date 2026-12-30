use kanri_domain::{
    Error,
    issue::{Issue, IssueAssignment, IssueEvent, IssueRepository, Status},
    planning::{Planning, PlanningPatch},
};
use std::sync::Arc;

#[derive(Clone)]
pub struct IssueCommands {
    repository: Arc<dyn IssueRepository>,
}

impl IssueCommands {
    pub fn new(repository: Arc<dyn IssueRepository>) -> Self {
        Self { repository }
    }
    pub fn create(
        &self,
        id: &str,
        title: String,
        description: String,
        planning: Planning,
    ) -> Result<u64, Error> {
        self.repository.append(
            id,
            0,
            &[Issue::create_planned(title, description, planning)?],
        )
    }
    pub fn create_in_project(
        &self,
        id: &str,
        project_id: &str,
        title: String,
        description: String,
        planning: Planning,
    ) -> Result<IssueAssignment, Error> {
        self.repository.create_in_project(
            id,
            project_id,
            Issue::create_planned(title, description, planning)?,
        )
    }

    pub fn create_subtask(
        &self,
        id: &str,
        parent_id: &str,
        title: String,
        description: String,
        planning: Planning,
    ) -> Result<Option<IssueAssignment>, Error> {
        self.repository
            .create_planned_subtask(id, parent_id, title, description, planning)
    }

    pub fn create_fixture(&self, id: &str, title: &str, status: Status) -> Result<(), Error> {
        let mut events = vec![Issue::create(
            title.into(),
            "Synthetic Kanri demo data.".into(),
        )?];
        if status != Status::Backlog {
            events.push(IssueEvent::StatusChanged { status });
        }
        self.repository.append(id, 0, &events)?;
        Ok(())
    }

    pub fn set_assignee(
        &self,
        id: &str,
        version: u64,
        user_id: Option<String>,
    ) -> Result<u64, Error> {
        let issue =
            Issue::replay(id.to_owned(), self.repository.load(id)?)?.ok_or(Error::NotFound)?;
        if issue.version != version {
            return Err(Error::Conflict);
        }
        self.repository
            .append(id, version, &issue.change_assignee(user_id))
    }

    pub fn edit(
        &self,
        id: &str,
        version: u64,
        title: Option<String>,
        description: Option<String>,
        status: Option<Status>,
        planning: PlanningPatch,
    ) -> Result<u64, Error> {
        let issue =
            Issue::replay(id.to_owned(), self.repository.load(id)?)?.ok_or(Error::NotFound)?;
        if issue.version != version {
            return Err(Error::Conflict);
        }
        let mut events = issue.edit(title, description, status)?;
        events.extend(issue.plan(planning));
        self.repository.append(id, version, &events)
    }
}
