use super::*;
use serde_json::json;

fn commands() -> Commands {
    Commands::parsed(&[
        ("rs:loop.md", "Loop"),
        ("rs:steer.md", "Steer"),
        ("rs:helper.md", "---\nuser-invocable: false\n---\nHelp"),
    ])
}

fn step(message: &str, reason: Option<&str>) -> Value {
    let mut step = json!({"message":message,"fresh_session":false});
    if let Some(reason) = reason {
        step["reason"] = json!(reason);
    }
    step
}

#[test]
fn a_suggestion_is_checked_as_scramjets_tool_checks_it() {
    let commands = commands();
    let run = |arguments: &Value, shows| run(arguments, &commands, shows, &Pending::Nothing);
    let arguments = json!({"next_steps":[
        step("/rs:helper", Some("Help.")),
        step("/rs:loop 5", Some("Go on.")),
        step("Tell me more", Some("Explain.")),
    ],"recommended_next_step":1});
    let (suggested, text) = run(&arguments, true).unwrap();
    assert_eq!(
        text,
        "Handed off: the user sees the list of next steps with /rs:loop 5, in this session \
recommended, and accepts or dismisses it. The turn ends here."
    );
    // A helper is left out; a text step goes into the editor when chosen.
    let shown: Vec<_> = (suggested.steps.iter())
        .map(|step| (step.index, step.command.as_deref()))
        .collect();
    assert_eq!(shown, [(1, Some("/rs:loop 5")), (2, None)]);
    assert_eq!(suggested.recommended, Some(0));
    assert_eq!(summary(&arguments), "/rs:loop 5");

    let fresh = json!({"next_steps":[{"message":"/rs:loop","fresh_session":true,
        "reason":"Go on."}]});
    assert!((run(&fresh, true).unwrap().1).contains("/rs:loop, in a new session recommended"),);

    // Printed output cannot show the list; with no command, there is no status to give.
    let (text, failed) = run(&arguments, false).unwrap_err();
    assert!(
        !failed && text.contains("needs an interactive session"),
        "{text}"
    );
    let mut completed = arguments.clone();
    completed["status"] = json!("completed");
    assert_eq!(
        run(&completed, true).unwrap_err(),
        (status::NO_ACTIVE_COMMAND.into(), false)
    );

    // With no step to offer, the first reason; an unknown command lists those there are.
    let unknown = json!({"next_steps":[step("/rs:nope", Some("Why.")), step("/rs:loop", None)]});
    assert_eq!(
        run(&unknown, true).unwrap_err(),
        (
            "Suggestion rejected: unknown command \"rs:nope\" — available: /rs:loop, /rs:steer"
                .into(),
            false
        )
    );
    let reasonless = json!({"next_steps":[step("/rs:loop", Some(" "))]});
    assert_eq!(
        run(&reasonless, true).unwrap_err().0,
        "Suggestion rejected: selector-visible next steps must include reason"
    );

    // Arguments outside the schema fail whatever the session is.
    for (arguments, error) in [
        (json!({}), "next_steps: is required"),
        (
            json!({"next_steps":[]}),
            "next_steps: must have at least 1 item",
        ),
        (
            json!({"next_steps":vec![step("/rs:loop", Some("a")); 4]}),
            "next_steps: must have at most 3 items",
        ),
        (
            json!({"next_steps":[{"message":"/rs:loop"}]}),
            "each entry must have a string message, a boolean fresh_session",
        ),
        (
            json!({"next_steps":[step("/rs:loop", Some("a"))],"recommended_next_step":-1}),
            "recommended_next_step: must be an integer of at least 0",
        ),
    ] {
        let (text, failed) = run(&arguments, false).unwrap_err();
        assert!(failed && text.contains(error), "{text}");
        assert!(text.starts_with("Validation failed for tool \"handoff\""));
    }
}
