use super::*;
use crate::agent::{forge::tests::Script, tests::Recorder, tests::ScratchDir};

fn commands() -> Commands {
    Commands::parsed(&[
        (
            "rs:post.md",
            "---\nallowed-tools: [create_issue, add_pr_comment]\n---\nPost",
        ),
        ("rs:plain.md", "Plain"),
    ])
}

#[test]
fn a_fields_fence_is_longer_than_any_backticks_in_it() {
    assert_eq!(fenced(""), "```\n\n```");
    assert_eq!(fenced("a `b` c"), "```\na `b` c\n```");
    assert_eq!(
        fenced("```\n## Body\n`````x"),
        "``````\n```\n## Body\n`````x\n``````"
    );
}

fn issue() -> Value {
    json!({"title":"Fix it","body":"It **breaks**."})
}

/// `Script::github` with an issue it creates as `issue()` asks.
fn creating() -> Script {
    let url = "https://github.com/o/r/issues/5";
    Script::github().created(
        "repos/o/r/issues",
        json!({"number":5,"html_url":url}),
        (
            "repos/o/r/issues/5",
            json!({"number":5,"html_url":url,"title":"Fix it","body":"It **breaks**."}),
        ),
    )
}

fn policy<'a>(commands: &'a Commands, active: Option<&'a str>, autonomy: &'a Path) -> Policy<'a> {
    Policy {
        commands,
        active,
        root: autonomy.parent().unwrap_or(autonomy),
        autonomy: Some(autonomy),
    }
}

#[test]
fn the_user_approves_the_exact_payload_before_it_is_published() {
    let commands = commands();
    let none = Path::new("/nonexistent/autonomy.yaml");
    let policy = policy(&commands, None, none);
    let mut ui = Recorder {
        choices: vec![Some(0)],
        ..Recorder::default()
    };
    let mut script = creating();
    let cancel = AtomicBool::new(false);
    let output = run(
        "create_issue",
        &issue(),
        &policy,
        &mut ui,
        &mut script,
        &cancel,
    );
    assert_eq!(
        (output.text.as_str(), output.failed),
        (
            "Create issue publication verified: https://github.com/o/r/issues/5",
            false
        )
    );
    // What was approved stays with the result, for Ctrl+O.
    let fields = "## Title\n\n```\nFix it\n```\n\n## Body\n\n```\nIt **breaks**.\n```";
    assert_eq!(output.detail, Some(ToolDetail::Publication(fields.into())));
    assert_eq!(payload("create_issue", &issue()), output.detail);
    assert_eq!(payload("create_issue", &json!({"title":"x"})), None);
    assert_eq!(
        ui.shown,
        [
            "question **Create issue**\nProvider: github\nRepository: o/r\nConsequence: \
publish a new issue\n\n## Title\n\n```\nFix it\n```\n\n## Body\n\n```\nIt **breaks**.\n```",
            "choose Create issue in o/r — publish a new issue [\"Approve publication\", \
\"Cancel\"] None",
        ]
    );
    // Checked before the question and again after it, then written once.
    let reads = |script: &Script| {
        (script.ran.iter())
            .filter(|(line, _)| line == "gh api --hostname github.com repos/o/r")
            .count()
    };
    assert_eq!((reads(&script), script.posts().len()), (2, 1));

    // Cancelled, nothing is written, and it is not a failure.
    let mut ui = Recorder {
        choices: vec![Some(1)],
        ..Recorder::default()
    };
    let mut script = creating();
    let output = run(
        "create_issue",
        &issue(),
        &policy,
        &mut ui,
        &mut script,
        &cancel,
    );
    assert_eq!(
        (output.text.as_str(), output.failed),
        (
            "Create issue publication cancelled. No remote write was performed.",
            false
        )
    );
    assert!(script.posts().is_empty());
}

#[test]
fn a_top_level_command_publishes_by_the_users_setting_without_asking() {
    let scratch = ScratchDir::new(
        std::env::temp_dir().join(format!("scramjet-publish-policy-{}", std::process::id())),
    );
    let autonomy = scratch.0.join("autonomy.yaml");
    let commands = commands();
    let cancel = AtomicBool::new(false);
    // What asks: a choice that the recorder cancels.
    let asked = |active: Option<&str>, arguments: Value| {
        let mut ui = Recorder::default();
        let mut script = creating();
        let policy = policy(&commands, active, &autonomy);
        let output = run(
            "create_issue",
            &arguments,
            &policy,
            &mut ui,
            &mut script,
            &cancel,
        );
        let asked = ui.shown.iter().any(|shown| shown.starts_with("choose "));
        assert!(!output.failed, "{}", output.text);
        (asked, script.posts().len())
    };
    // Without a setting, or a running command, the user is asked.
    assert_eq!(asked(Some("rs:post"), issue()), (true, 0));
    std::fs::write(
        &autonomy,
        "publications:\n  rs:post:\n    create_issue: auto-approve\n",
    )
    .unwrap();
    assert_eq!(asked(Some("rs:post"), issue()), (false, 1));
    assert_eq!(asked(None, issue()), (true, 0));
    // Whatever its allowed-tools say, by its own setting or its set's, the project's first.
    std::fs::write(
        &autonomy,
        "publications:\n  rs:plain:\n    create_issue: auto-approve\n",
    )
    .unwrap();
    assert_eq!(asked(Some("rs:plain"), issue()), (false, 1));
    std::fs::write(
        &autonomy,
        "publications:\n  rs:*:\n    create_issue: auto-approve\n",
    )
    .unwrap();
    assert_eq!(asked(Some("rs:plain"), issue()), (false, 1));
    let project = scratch.0.join(".scramjet/autonomy.yaml");
    std::fs::create_dir_all(project.parent().unwrap()).unwrap();
    std::fs::write(
        &project,
        "publications:\n  rs:plain:\n    create_issue: always-ask\n",
    )
    .unwrap();
    assert_eq!(asked(Some("rs:plain"), issue()), (true, 0));
    assert_eq!(asked(Some("rs:post"), issue()), (false, 1));
    std::fs::remove_file(&project).unwrap();
    // Another repository is always asked about, named by its URL.
    std::fs::write(
        &autonomy,
        "publications:\n  rs:post:\n    create_issue: auto-approve\n",
    )
    .unwrap();
    let mut elsewhere = issue();
    elsewhere["repository"] = json!("https://github.com/x/y");
    let mut ui = Recorder::default();
    let policy = policy(&commands, Some("rs:post"), &autonomy);
    let mut script = creating().reply(
        "gh api --hostname github.com repos/x/y",
        json!({"id":8,"full_name":"x/y","html_url":"https://github.com/x/y"}),
    );
    run(
        "create_issue",
        &elsewhere,
        &policy,
        &mut ui,
        &mut script,
        &cancel,
    );
    assert!(ui.shown[0].starts_with(
        "question **Create issue**\nProvider: github\nRepository: \
x/y\nConsequence: publish a new issue\n\n## Repository\n\n```\nhttps://github.com/x/y\n```\n\n## Title"
    ));
    // The same repository by its URL keeps the policy.
    let mut same = issue();
    same["repository"] = json!("https://github.com/o/r");
    assert_eq!(asked(Some("rs:post"), same), (false, 1));
    // A user setting that cannot be read asks.
    std::fs::write(
        &autonomy,
        "publications:\n  rs:post:\n    create_issue: sure\n",
    )
    .unwrap();
    assert_eq!(asked(Some("rs:post"), issue()), (true, 0));
    std::fs::write(
        &autonomy,
        "publications:\n  rs:post:\n    create_issue: always-ask\n",
    )
    .unwrap();
    assert_eq!(asked(Some("rs:post"), issue()), (true, 0));
}

#[test]
fn what_cannot_be_published_says_why_before_anything_is_written() {
    let commands = commands();
    let none = Path::new("/nonexistent/autonomy.yaml");
    let policy = policy(&commands, None, none);
    let cancel = AtomicBool::new(false);
    let run = |name: &str, arguments: Value, script: &mut Script| {
        let mut ui = Recorder {
            choices: vec![Some(0)],
            ..Recorder::default()
        };
        let output = run(name, &arguments, &policy, &mut ui, script, &cancel);
        assert!(output.failed);
        assert!(script.posts().is_empty());
        output.text
    };
    assert_eq!(
        run(
            "create_issue",
            json!({"title":"a\nb","body":""}),
            &mut creating()
        ),
        "Create issue publication did not begin: publication titles must contain exactly one \
line."
    );
    let mut no_origin = Script::default();
    assert_eq!(
        run("create_issue", issue(), &mut no_origin),
        "Create issue publication did not begin: Unable to read the current repository origin."
    );
    assert_eq!(
        run(
            "add_pr_comment",
            json!({"number":41,"body":"x"}),
            &mut Script::github()
        ),
        "Add pull request comment publication did not begin: Publication target does not \
match the requested GitHub artifact type."
    );
    assert_eq!(
        run(
            "create_pr",
            json!({"title":"t","body":"","head":"gone","base":"main","draft":false}),
            &mut Script::github()
        ),
        "Create pull request publication did not begin: Remote branch does not exist: gone."
    );
    let received = serde_json::to_string_pretty(&json!({"number":0,"body":3})).unwrap();
    assert_eq!(
        run(
            "add_issue_comment",
            json!({"number":0,"body":3}),
            &mut Script::github()
        ),
        format!(
            "Validation failed for tool \"add_issue_comment\":\n  - number: must be >= 1\n  \
- body: must be string\n\nReceived arguments:\n{received}"
        )
    );
    let received = serde_json::to_string_pretty(&json!({"title":""})).unwrap();
    assert_eq!(
        run("create_pr", json!({"title":""}), &mut Script::github()),
        format!(
            "Validation failed for tool \"create_pr\":\n  - title: must NOT have fewer than 1 \
characters\n  - body: must have required property\n  - head: must have required property\n  - \
base: must have required property\n  - draft: must have required property\n\nReceived \
arguments:\n{received}"
        )
    );
    // An origin that changed while the user was asked is not written to.
    let mut moving = creating();
    moving.replies.insert(
        0,
        ("git remote get-url origin".into(), forge::Ran::default()),
    );
    let mut ui = Recorder {
        choices: vec![Some(0)],
        ..Recorder::default()
    };
    let mut once = MovesAfterFirst(Some(creating()), moving);
    let output = super::run(
        "create_issue",
        &issue(),
        &policy,
        &mut ui,
        &mut once,
        &cancel,
    );
    assert_eq!(
        output.text,
        "Create issue publication did not begin: origin-could-not-be-revalidated."
    );
    // A turn cancelled while the user was asked writes nothing.
    let cancelled = AtomicBool::new(true);
    let mut ui = Recorder {
        choices: vec![Some(0)],
        ..Recorder::default()
    };
    let mut script = creating();
    let output = super::run(
        "create_issue",
        &issue(),
        &policy,
        &mut ui,
        &mut script,
        &cancelled,
    );
    assert_eq!(
        output.text,
        "Create issue publication did not begin: the turn was cancelled."
    );
    assert!(script.posts().is_empty());
}

/// Runs the first script's first command, then the second script's.
struct MovesAfterFirst(Option<Script>, Script);

impl Exec for MovesAfterFirst {
    fn run(&mut self, program: &str, args: &[&str], input: Option<&str>) -> forge::Ran {
        match self.0.take() {
            Some(mut first) => first.run(program, args, input),
            None => self.1.run(program, args, input),
        }
    }
}

#[test]
fn ambiguous_writes_say_so_and_are_failures() {
    let commands = commands();
    let none = Path::new("/nonexistent/autonomy.yaml");
    let policy = policy(&commands, None, none);
    let mut ui = Recorder {
        choices: vec![Some(0)],
        ..Recorder::default()
    };
    let mut script =
        Script::github().fail("gh api --hostname github.com --method POST", "gh: HTTP 502");
    let output = run(
        "add_pr_comment",
        &json!({"number":42,"body":"LGTM"}),
        &policy,
        &mut ui,
        &mut script,
        &AtomicBool::new(false),
    );
    assert_eq!(
        (output.text.as_str(), output.failed),
        (
            "Add pull request comment publication may have occurred; automatic retry is \
prohibited. Reconcile deliberately. (mutation-process-failed-after-spawn (gh: HTTP 502))",
            true
        )
    );
    assert_eq!(script.posts().len(), 1);
}

#[test]
fn call_lines_show_the_title_branches_or_target() {
    assert_eq!(summary("create_issue", &issue()), "Fix it");
    let pull = json!({"title":"Add","head":"feature","base":"main","draft":true});
    assert_eq!(summary("create_pr", &pull), "Add (feature → main, draft)");
    assert_eq!(summary("add_pr_comment", &json!({"number":42})), "#42");
}
