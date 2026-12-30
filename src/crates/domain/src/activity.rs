use crate::issue::IssueEvent;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Activity {
    pub version: u64,
    pub actor_id: Option<String>,
    pub occurred_at: Option<u64>,
    pub action: Action,
    pub summary: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Created,
    Title,
    Description,
    Status,
    Assignee,
    Priority,
    DueDate,
}

impl Activity {
    pub fn from_event(
        version: u64,
        actor_id: Option<String>,
        occurred_at: Option<u64>,
        event: IssueEvent,
    ) -> Self {
        let (action, summary) = match event {
            IssueEvent::Created { title, .. } => {
                (Action::Created, format!("Created issue: {title}"))
            }
            IssueEvent::TitleChanged { title } => {
                (Action::Title, format!("Changed title to {title}"))
            }
            IssueEvent::DescriptionChanged { .. } => {
                (Action::Description, "Updated description".into())
            }
            IssueEvent::StatusChanged { status } => (
                Action::Status,
                format!("Changed status to {}", status.as_str().replace('_', " ")),
            ),
            IssueEvent::AssigneeChanged { assignee_id } => (
                Action::Assignee,
                assignee_id.map_or_else(
                    || "Cleared assignee".into(),
                    |id| format!("Assigned to {id}"),
                ),
            ),
            IssueEvent::PriorityChanged { priority } => (
                Action::Priority,
                priority.map_or_else(
                    || "Cleared priority".into(),
                    |p| format!("Changed priority to {}", p.as_str()),
                ),
            ),
            IssueEvent::DueDateChanged { due_date } => (
                Action::DueDate,
                due_date.map_or_else(
                    || "Cleared due date".into(),
                    |date| format!("Changed due date to {}", date.as_str()),
                ),
            ),
        };
        Self {
            version,
            actor_id,
            occurred_at,
            action,
            summary,
        }
    }
}
