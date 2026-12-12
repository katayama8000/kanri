use kanri_command::issue::IssueCommands;
use kanri_domain::{Error, issue::Status};

const FIXTURES: &[(Status, &str)] = &[
    (Status::Backlog, "Explore issue search"),
    (Status::Todo, "Write an onboarding checklist"),
    (Status::InProgress, "Review task wording"),
    (Status::Done, "Set up the issue workflow"),
    (Status::Canceled, "Remove the duplicate proposal"),
];

pub fn run(commands: &IssueCommands) -> Result<usize, Error> {
    let mut created = 0;
    for (index, &(status, title)) in FIXTURES.iter().enumerate() {
        let id = format!("00000000-0000-4000-8000-{:012x}", index + 1);
        match commands.create_fixture(&id, title, status) {
            Ok(()) => created += 1,
            Err(Error::Conflict) => continue,
            Err(error) => return Err(error),
        }
    }
    Ok(created)
}
