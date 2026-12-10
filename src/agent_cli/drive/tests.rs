use super::*;

#[test]
fn queued_messages_are_delivered_as_the_modes_say() {
    let mut messages = Messages::<String>::default();
    for text in ["one", "two"] {
        messages.push(text.into(), false);
    }
    assert_eq!(messages.steer(Delivery::OneAtATime), ["one"]);
    assert_eq!(messages.steer(Delivery::OneAtATime), ["two"]);
    assert!(messages.steer(Delivery::OneAtATime).is_empty());
    for text in ["one", "two"] {
        messages.push(text.into(), true);
    }
    assert_eq!(messages.follow_up(Delivery::All), ["one", "two"]);
    assert!(messages.is_empty());
    messages.push("later".into(), true);
    messages.push("steer".into(), false);
    assert_eq!(messages.take(), ["steer", "later"]);
    assert!(messages.is_empty());
}

#[test]
fn bang_commands_say_whether_the_model_sees_them() {
    assert_eq!(bang(" ls -la "), Some((true, "ls -la")));
    assert_eq!(bang("! git status"), Some((false, "git status")));
    assert_eq!(bang("  "), None);
    assert_eq!(bang("! "), None);
}
