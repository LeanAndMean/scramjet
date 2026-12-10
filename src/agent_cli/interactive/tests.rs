use super::*;

#[test]
fn effort_note_says_as_scramjet_does_when_no_levels_and_nothing_for_a_level() {
    assert_eq!(
        effort_note(Ok(None), false),
        Some(Note::Info(
            "Current model does not support thinking".to_owned()
        ))
    );
    assert_eq!(
        effort_note(Ok(None), true),
        Some(Note::Info(TAKES_NO_LEVEL.to_owned()))
    );
    assert_eq!(effort_note(Ok(Some("high".to_owned())), false), None);
}
