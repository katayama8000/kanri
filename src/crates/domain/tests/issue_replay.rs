use IssueEvent::*;
use kanri_domain::{
    Error,
    issue::{Issue, IssueAssignment, IssueEvent, Status},
    planning::{DueDate, Planning, Priority},
};

#[test]
fn replay_checks_every_sequence_up_to_four_events() {
    let mut examples = vec![
        Issue::create("Initial".into(), String::new()).unwrap(),
        Created {
            title: "Child".into(),
            description: "Details".into(),
            initial_status: Status::Todo,
            planning: Planning::default(),
            assignment: Some(IssueAssignment {
                project_id: "project-1".into(),
                key: "APP-2".into(),
                number: 2,
            }),
            parent_id: Some("parent-1".into()),
        },
        PriorityChanged {
            priority: Some(Priority::High),
        },
        PriorityChanged { priority: None },
        DueDateChanged {
            due_date: Some(DueDate::try_from("2028-02-29".to_string()).unwrap()),
        },
        DueDateChanged { due_date: None },
        TitleChanged {
            title: "Updated".into(),
        },
        DescriptionChanged {
            description: "New description".into(),
        },
        AssigneeChanged {
            assignee_id: Some("user-1".into()),
        },
        AssigneeChanged { assignee_id: None },
    ];
    for status in [
        Status::Backlog,
        Status::Todo,
        Status::InProgress,
        Status::Done,
        Status::Canceled,
    ] {
        examples.push(StatusChanged { status });
    }
    assert_eq!(check_sequences(&examples, &mut Vec::new()), 54_241);
}

fn check_sequences(examples: &[IssueEvent], events: &mut Vec<IssueEvent>) -> usize {
    check_replay(events);
    let mut count = 1;
    if events.len() < 4 {
        for event in examples {
            events.push(event.clone());
            count += check_sequences(examples, events);
            events.pop();
        }
    }
    count
}

fn check_replay(events: &[IssueEvent]) {
    let actual = Issue::replay("issue-1".into(), events.to_vec());
    let Some((first, changes)) = events.split_first() else {
        assert_eq!(actual.unwrap(), None);
        return;
    };
    let Created {
        title,
        description,
        initial_status,
        planning,
        assignment,
        parent_id,
    } = first
    else {
        assert!(
            matches!(
                actual,
                Err(Error::Invalid("issue stream must start with Created"))
            ),
            "{events:?}: {actual:?}"
        );
        return;
    };
    if changes.iter().any(|event| matches!(event, Created { .. })) {
        assert!(
            matches!(actual, Err(Error::Invalid("duplicate Created event"))),
            "{events:?}: {actual:?}"
        );
        return;
    }

    // Read the last value of each field directly from history.
    let expected = Issue {
        id: "issue-1".into(),
        version: events.len() as u64,
        planning: Planning {
            priority: changes
                .iter()
                .rev()
                .find_map(|e| match e {
                    PriorityChanged { priority } => Some(*priority),
                    _ => None,
                })
                .unwrap_or(planning.priority),
            due_date: changes
                .iter()
                .rev()
                .find_map(|e| match e {
                    DueDateChanged { due_date } => Some(due_date.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| planning.due_date.clone()),
        },
        project_id: assignment.as_ref().map(|a| a.project_id.clone()),
        key: assignment.as_ref().map(|a| a.key.clone()),
        parent_id: parent_id.clone(),
        title: changes
            .iter()
            .rev()
            .find_map(|event| match event {
                TitleChanged { title } => Some(title),
                _ => None,
            })
            .unwrap_or(title)
            .clone(),
        description: changes
            .iter()
            .rev()
            .find_map(|event| match event {
                DescriptionChanged { description } => Some(description),
                _ => None,
            })
            .unwrap_or(description)
            .clone(),
        status: changes
            .iter()
            .rev()
            .find_map(|event| match event {
                StatusChanged { status } => Some(*status),
                _ => None,
            })
            .unwrap_or(*initial_status),
        assignee_id: changes
            .iter()
            .rev()
            .find_map(|event| match event {
                AssigneeChanged { assignee_id } => Some(assignee_id.clone()),
                _ => None,
            })
            .flatten(),
    };
    assert_eq!(
        actual.unwrap_or_else(|e| panic!("{events:?}: {e}")),
        Some(expected),
        "{events:?}"
    );
}
