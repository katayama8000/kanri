use crate::{
    Error,
    planning::{DueDate, Planning, PlanningPatch, Priority},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Backlog,
    #[serde(alias = "open")]
    Todo,
    InProgress,
    #[serde(alias = "closed")]
    Done,
    Canceled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IssueEvent {
    Created {
        title: String,
        description: String,
        #[serde(default = "legacy_created_status")]
        initial_status: Status,
        #[serde(flatten)]
        planning: Planning,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        assignment: Option<IssueAssignment>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent_id: Option<String>,
    },
    PriorityChanged {
        priority: Option<Priority>,
    },
    DueDateChanged {
        due_date: Option<DueDate>,
    },
    TitleChanged {
        title: String,
    },
    DescriptionChanged {
        description: String,
    },
    AssigneeChanged {
        assignee_id: Option<String>,
    },
    StatusChanged {
        status: Status,
    },
}

// Events written before the workflow change started in Open, now called Todo.
fn legacy_created_status() -> Status {
    Status::Todo
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Issue {
    pub id: String,
    pub title: String,
    pub description: String,
    pub status: Status,
    pub version: u64,
    #[serde(flatten)]
    pub planning: Planning,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assignee_id: Option<String>,
}

impl Issue {
    pub fn create(title: String, description: String) -> Result<IssueEvent, Error> {
        Self::create_planned(title, description, Planning::default())
    }

    pub fn create_planned(
        title: String,
        description: String,
        planning: Planning,
    ) -> Result<IssueEvent, Error> {
        Ok(IssueEvent::Created {
            title: valid_title(title)?,
            description,
            planning,
            initial_status: Status::Backlog,
            assignment: None,
            parent_id: None,
        })
    }

    pub fn create_subtask(
        &self,
        title: String,
        description: String,
        planning: Planning,
    ) -> Result<IssueEvent, Error> {
        if self.parent_id.is_some() {
            return Err(Error::Invalid("subtasks cannot have subtasks"));
        }
        Ok(IssueEvent::Created {
            title: valid_title(title)?,
            description,
            initial_status: Status::Backlog,
            assignment: None,
            parent_id: Some(self.id.clone()),
            planning,
        })
    }

    pub fn edit(
        &self,
        title: Option<String>,
        description: Option<String>,
        status: Option<Status>,
    ) -> Result<Vec<IssueEvent>, Error> {
        let mut events = Vec::new();
        if let Some(title) = title {
            let title = valid_title(title)?;
            if title != self.title {
                events.push(IssueEvent::TitleChanged { title });
            }
        }
        if let Some(description) = description.filter(|value| *value != self.description) {
            events.push(IssueEvent::DescriptionChanged { description });
        }
        if let Some(status) = status.filter(|value| *value != self.status) {
            events.push(IssueEvent::StatusChanged { status });
        }
        Ok(events)
    }

    pub fn plan(&self, patch: PlanningPatch) -> Vec<IssueEvent> {
        let mut changes = Vec::new();
        if let Some(priority) = patch.priority
            && priority != self.planning.priority
        {
            changes.push(IssueEvent::PriorityChanged { priority });
        }
        if let Some(due_date) = patch.due_date
            && due_date != self.planning.due_date
        {
            changes.push(IssueEvent::DueDateChanged { due_date });
        }
        changes
    }

    pub fn change_assignee(&self, assignee_id: Option<String>) -> Vec<IssueEvent> {
        if self.assignee_id == assignee_id {
            return Vec::new();
        }
        vec![IssueEvent::AssigneeChanged { assignee_id }]
    }

    pub fn replay(id: String, events: Vec<IssueEvent>) -> Result<Option<Self>, Error> {
        let mut iter = events.into_iter();
        let Some(first) = iter.next() else {
            return Ok(None);
        };
        let IssueEvent::Created {
            title,
            description,
            initial_status,
            planning,
            assignment,
            parent_id,
        } = first
        else {
            return Err(Error::Invalid("issue stream must start with Created"));
        };
        let mut issue = Self {
            id,
            title,
            description,
            status: initial_status,
            version: 1,
            planning,
            project_id: assignment.as_ref().map(|a| a.project_id.clone()),
            key: assignment.map(|a| a.key),
            parent_id,
            assignee_id: None,
        };
        for event in iter {
            match event {
                IssueEvent::PriorityChanged { priority } => issue.planning.priority = priority,
                IssueEvent::DueDateChanged { due_date } => issue.planning.due_date = due_date,
                IssueEvent::TitleChanged { title } => issue.title = title,
                IssueEvent::DescriptionChanged { description } => issue.description = description,
                IssueEvent::StatusChanged { status } => issue.status = status,
                IssueEvent::AssigneeChanged { assignee_id } => issue.assignee_id = assignee_id,
                IssueEvent::Created { .. } => {
                    return Err(Error::Invalid("duplicate Created event"));
                }
            }
            issue.version += 1;
        }
        Ok(Some(issue))
    }
}

fn valid_title(title: String) -> Result<String, Error> {
    let title = title.trim();
    if title.is_empty() || title.chars().count() > 200 {
        return Err(Error::Invalid("title must contain 1 to 200 characters"));
    }
    Ok(title.to_owned())
}

#[derive(Clone, Debug)]
pub struct ListIssues {
    pub q: Option<String>,
    pub assignee_id: Option<String>,
    pub limit: u32,
    pub offset: Option<u32>,
    pub cursor: Option<i64>,
    pub status: Option<Status>,
    pub project_id: Option<String>,
}

#[derive(Debug)]
pub struct IssuePage {
    pub issues: Vec<Issue>,
    pub next_cursor: Option<i64>,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Backlog => "backlog",
            Self::Todo => "todo",
            Self::InProgress => "in_progress",
            Self::Done => "done",
            Self::Canceled => "canceled",
        }
    }
}

pub trait IssueRepository: Send + Sync {
    fn load(&self, id: &str) -> Result<Vec<IssueEvent>, Error>;
    fn append(&self, id: &str, expected: u64, events: &[IssueEvent]) -> Result<u64, Error>;
    fn create_in_project(
        &self,
        id: &str,
        project_id: &str,
        event: IssueEvent,
    ) -> Result<IssueAssignment, Error>;
    fn create_subtask(
        &self,
        id: &str,
        parent_id: &str,
        title: String,
        description: String,
    ) -> Result<Option<IssueAssignment>, Error> {
        self.create_planned_subtask(id, parent_id, title, description, Planning::default())
    }
    fn create_planned_subtask(
        &self,
        id: &str,
        parent_id: &str,
        title: String,
        description: String,
        planning: Planning,
    ) -> Result<Option<IssueAssignment>, Error>;
}

pub trait IssueReader: Send + Sync {
    fn activity(
        &self,
        id: &str,
        after: u64,
        limit: u32,
    ) -> Result<Vec<crate::activity::Activity>, Error>;
    fn get(&self, id: &str) -> Result<Option<Issue>, Error>;
    fn get_by_key(&self, key: &str) -> Result<Option<Issue>, Error>;
    fn list(&self, request: ListIssues) -> Result<IssuePage, Error>;
    fn list_subtasks(&self, parent_id: &str, request: ListIssues) -> Result<IssuePage, Error>;
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueAssignment {
    pub project_id: String,
    pub key: String,
    pub number: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trims_title_and_replays_without_read_storage() {
        let initial = Issue::create("  First  ".into(), "Notes".into()).unwrap();
        let issue = Issue::replay("a".into(), vec![initial.clone()])
            .unwrap()
            .unwrap();
        assert_eq!(issue.title, "First");
        assert_eq!(issue.status, Status::Backlog);
        assert!(
            issue
                .edit(Some("First".into()), None, None)
                .unwrap()
                .is_empty()
        );
        let edited = issue
            .edit(Some("Next".into()), None, Some(Status::Done))
            .unwrap();
        let current = Issue::replay("a".into(), [vec![initial], edited].concat())
            .unwrap()
            .unwrap();
        assert_eq!(current.title, "Next");
        assert_eq!(current.status, Status::Done);
        assert_eq!(current.version, 3);
    }
    #[test]
    fn rejects_blank_titles_and_invalid_stream_start() {
        assert!(matches!(
            Issue::create(" \t".into(), "".into()),
            Err(Error::Invalid(_))
        ));
        assert!(
            Issue::replay(
                "a".into(),
                vec![IssueEvent::StatusChanged {
                    status: Status::Done
                }]
            )
            .is_err()
        );
    }
}
