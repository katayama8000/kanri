use super::*;

#[test]
fn names_are_trimmed_and_validated() {
    let name = "Tatsu";
    let user = User::create("id".into(), &format!("  {name} ")).unwrap();
    assert_eq!(user.display_name, name);
    for invalid in ["   ", "First\nSecond", &"x".repeat(101)] {
        assert!(matches!(
            User::create("id".into(), invalid),
            Err(Error::Invalid(_))
        ));
    }
}
