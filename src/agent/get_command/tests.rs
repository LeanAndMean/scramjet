use super::*;

fn commands() -> Commands {
    Commands::parsed(&[
        (
            "rs:top.md",
            "---\nallowed-tools:\n  - bash\n  - get_command\n---\nTop",
        ),
        (
            "rs:read.md",
            "---\nuser-invocable: false\nallowed-tools: bash, read\n---\nRead <caller-context>$1 \
then ${@:2}</caller-context>",
        ),
        (
            "rs:edit.md",
            "---\nallowed-tools: [edit]\n---\nEdit $ARGUMENTS",
        ),
    ])
}

fn call(command: &str, args: &str) -> Value {
    json!({"command":command,"args":args})
}

fn no_agent(_: &str) -> bool {
    false
}

#[test]
fn a_commands_instructions_come_framed_for_the_running_one_with_the_arguments() {
    let commands = commands();
    let mut retrieved = Vec::new();
    let run = |arguments: Value, retrieved: &mut Vec<_>| {
        let output = run(&arguments, &commands, Some("rs:top"), retrieved, &no_agent);
        (output.text, output.failed)
    };
    // Delegate-only commands are got here, which is what they are for.
    assert_eq!(
        run(call("rs:read", "'a b' c d"), &mut retrieved),
        (
            "<scramjet-command-instructions name=\"rs:read\" for=\"rs:top\">\nRead \
<caller-context>a b then c d</caller-context>\n</scramjet-command-instructions>"
                .into(),
            false
        )
    );
    // A sibling with other arguments runs; the same arguments again are refused.
    assert!(!run(call("rs:read", "other"), &mut retrieved).1);
    assert_eq!(
        run(call("rs:read", "'a b' c d"), &mut retrieved),
        (
            "ERROR: 'rs:read' was already retrieved with these arguments in this turn; its \
instructions are in that earlier result."
                .into(),
            true
        )
    );
    assert_eq!(retrieved.len(), 2);
    // Scopes that share no tool are not warned about: `allowed-tools` is the running
    // command's, for publications.
    assert!(
        !run(call("rs:edit", "x"), &mut retrieved)
            .0
            .contains("WARNING")
    );
    assert_eq!(
        run(call("rs:nope", ""), &mut retrieved),
        (
            "ERROR: unknown command 'rs:nope'. Check the registry or fix the name.".into(),
            true
        )
    );
    let received = serde_json::to_string_pretty(&json!({"command":3})).unwrap();
    assert_eq!(
        run(json!({"command":3}), &mut retrieved),
        (
            format!(
                "Validation failed for tool \"get_command\":\n  - command: must be string\n  \
- args: must have required property\n\nReceived arguments:\n{received}"
            ),
            true
        )
    );
    assert_eq!(retrieved.len(), 3);
}

#[test]
fn with_no_command_running_it_points_to_handoff_and_the_file() {
    let commands = commands();
    let mut retrieved = Vec::new();
    let output = run(
        &call("rs:edit", "x"),
        &commands,
        None,
        &mut retrieved,
        &no_agent,
    );
    assert!(output.failed);
    assert_eq!(
        output.text,
        "ERROR: no command is running, so there is none to get instructions for. To run \
/rs:edit, hand it off: `handoff` with it as a next step, which the user accepts. To read it, its \
file is rs:edit.md."
    );
    assert!(retrieved.is_empty());
}

#[test]
fn an_agents_name_points_to_subagent() {
    let output = run(
        &call("mach12:code-reviewer", ""),
        &commands(),
        Some("rs:top"),
        &mut Vec::new(),
        &|name| name == "mach12:code-reviewer",
    );
    assert!(output.failed);
    assert_eq!(
        output.text,
        "ERROR: 'mach12:code-reviewer' is an agent, not a command: give it a task with \
`subagent`."
    );
}

#[test]
fn the_call_line_shows_the_command_and_its_arguments_on_one_line() {
    assert_eq!(summary(&call("mach12:push", "")), "/mach12:push");
    assert_eq!(
        summary(&call("mach12:gh-issue-read", " 42\n  --repo\to/r ")),
        "/mach12:gh-issue-read 42 --repo o/r"
    );
    let long = "é".repeat(70);
    assert_eq!(
        summary(&call("a:b", &long)),
        format!("/a:b {}…", "é".repeat(60))
    );
    assert_eq!(summary(&json!({"args":"x"})), "x");
}
