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
