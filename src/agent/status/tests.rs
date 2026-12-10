use super::*;

fn commands() -> Commands {
    Commands::parsed(&[
        (
            "rs:loop.md",
            "---\nnext:\n  mode: closed\n  candidates:\n    - name: rs:loop\n    - name: rs:steer\n---\nLoop",
        ),
        ("rs:steer.md", "Steer"),
        (
            "rs:open.md",
            "---\nnext:\n  mode: open\n  candidates: []\n  blacklist: [rs:steer]\n---\nOpen",
        ),
        (
            "rs:forced.md",
            "---\nnext:\n  mode: forced\n  target: rs:steer\n---\nForced",
        ),
        ("rs:ask.md", "---\nnext:\n  mode: ask\n---\nAsk"),
        ("rs:helper.md", "---\nuser-invocable: false\n---\nHelp"),
        (
            "rs:forced-helper.md",
            "---\nnext:\n  mode: forced\n  target: rs:helper\n---\nForced",
        ),
    ])
}

#[test]
fn status_checks_keep_scramjets_next_step_guidance() {
    let reference: Value = serde_json::from_str(include_str!("../scramjet_probes.json")).unwrap();
    let candidate = |name: &str, hint: Option<&str>| Candidate {
        name: name.into(),
        hint: hint.map(str::to_owned),
    };
    let closed = Policy::Closed {
        candidates: vec![
            candidate("rs:loop", Some("Continue with the\n  next one.")),
            candidate("rs:steer", None),
        ],
    };
    let open = Policy::Open {
        candidates: Vec::new(),
        blacklist: vec!["rs:x".into(), "a</SCRAMJET-next-step>b".into()],
    };
    let forced = Policy::Forced {
        target: "rs:review".into(),
    };
    let ask = Policy::Ask {
        hint: Some("  Ask them.  ".into()),
    };
    // What follows the choices, as Scramjet's status check ends.
    let guidance = |check: &str| {
        let at = (check.find("\n\n<scramjet-next-step>"))
            .or(check.find("\n\nThis command has no next-step policy."))
            .unwrap();
        check[at..].to_owned()
    };
    for (key, policy, command) in [
        ("closed", Some(&closed), "rs:loop"),
        ("open", Some(&open), "rs:o"),
        ("forced", Some(&forced), "rs:f"),
        ("ask", Some(&ask), "rs:a"),
        ("none", None, "rs:n"),
    ] {
        let check = probe_message(policy, command, false);
        let expected = guidance(reference[key].as_str().unwrap());
        assert_eq!(guidance(&check), expected, "{key}");
        assert!(check.starts_with(&format!("Status check for `/{command}`: ")));
        for choice in ["Keep working.", "Ask the user.", "Finish."] {
            assert!(check.contains(&format!("\n- {choice} ")), "{key}: {choice}");
        }
        let preamble = &check[..check.len() - expected.len()];
        for gone in ["continuing", "blocked", "incomplete", "dormant", "park"] {
            assert!(!preamble.contains(gone), "{key}: {gone}");
        }
    }
}

#[test]
fn a_saved_command_is_restored_waiting_for_the_user() {
    let commands = commands();
    let restored = |line: Value| Lifecycle::restored(Some(&line));
    let mut lifecycle = Lifecycle::default();
    assert_eq!(
        lifecycle.saved(),
        json!({"type":"command_state","command":null})
    );
    assert_eq!(Lifecycle::restored(Some(&lifecycle.saved())).active, None);
    assert_eq!(Lifecycle::restored(None).active, None);
    lifecycle.prompted(Prompt::Command("rs:loop"));
    let started = json!({"type":"command_state","command":"rs:loop"});
    assert_eq!(lifecycle.saved(), started);
    assert!(matches!(
        lifecycle.turn_ended(&commands, false),
        Ended::Probe(_)
    ));
    assert_eq!(lifecycle.saved(), started);
    let completed = json!({"summary":"Done.","status":"completed"});
    lifecycle.report(&completed);
    assert_eq!(lifecycle.saved(), started);

    // Working, waiting or reported, and older lines' states: waiting, which a reply resumes.
    let older = ["parked", "resumable", "dormant"]
        .map(|state| json!({"type":"command_state","command":"rs:loop","state":state}));
    for line in [lifecycle.saved()].into_iter().chain(older) {
        let mut resumed = restored(line);
        assert_eq!(resumed.active(), Some("rs:loop"));
        assert_eq!(resumed.turn_ended(&commands, false), Ended::Nothing);
        let Reported::Answer(text, false, false) = resumed.report(&completed) else {
            panic!("a waiting command took a report");
        };
        assert_eq!(
            text,
            "/rs:loop is waiting for the user's reply. Report only once they have answered."
        );
        resumed.prompted(Prompt::Reply);
        assert!(matches!(
            resumed.turn_ended(&commands, false),
            Ended::Probe(_)
        ));
    }
    assert!(matches!(
        lifecycle.turn_ended(&commands, false),
        Ended::Completed(_)
    ));
    assert_eq!(restored(lifecycle.saved()).active, None);
}

#[test]
fn a_command_runs_until_it_completes_is_abandoned_or_left() {
    let commands = commands();
    let answer = |text: &str, failed, ends| Reported::Answer(text.to_owned(), failed, ends);
    let completed = json!({"summary":"Did it.","status":"completed"});
    let mut lifecycle = Lifecycle::default();
    assert_eq!(
        lifecycle.report(&completed),
        answer(NO_ACTIVE_COMMAND, false, false)
    );

    // Status checks: at most three in a row without the user's input, then it waits.
    lifecycle.prompted(Prompt::Command("rs:loop"));
    let ended = |lifecycle: &mut Lifecycle, count| {
        (0..count)
            .map(|_| match lifecycle.turn_ended(&commands, false) {
                Ended::Probe(check) => {
                    let command = lifecycle.active().unwrap();
                    assert!(check.starts_with(&format!("Status check for `/{command}`: ")));
                    "check".to_owned()
                }
                Ended::Notice(notice) => notice,
                other => format!("{other:?}"),
            })
            .collect::<Vec<_>>()
    };
    let waiting = "/rs:loop is waiting for you: it was checked on 3 times in a row and did \
not finish or ask you anything. Reply to continue.";
    assert_eq!(
        ended(&mut lifecycle, 5),
        ["check", "check", "check", waiting, "Nothing"]
    );
    // A reply resumes it; the user's input, a reply or an answer, counts the checks again.
    lifecycle.prompted(Prompt::Reply);
    assert_eq!(ended(&mut lifecycle, 2), ["check", "check"]);
    lifecycle.prompted(Prompt::Reply);
    assert_eq!(ended(&mut lifecycle, 2), ["check", "check"]);
    lifecycle.answered();
    assert_eq!(
        ended(&mut lifecycle, 4),
        ["check", "check", "check", waiting]
    );

    // Scramjet's other statuses are refused, as errors, and change nothing.
    lifecycle.prompted(Prompt::Reply);
    for status in ["blocked", "incomplete", "continuing"] {
        let Reported::Answer(text, true, false) =
            lifecycle.report(&json!({"summary":"Stuck.","status":status}))
        else {
            panic!("{status} was not refused");
        };
        assert!(text.starts_with(&format!("`{status}` is not a status a command reports.")));
        assert!(text.contains("keep working") && text.contains("`abandoned`"));
    }
    assert_eq!(ended(&mut lifecycle, 1), ["check"]);

    // Completed: its next steps are routed when the turn ends; a reply meanwhile keeps it.
    let with_next = json!({"summary":"Did it.","status":"completed","recommended_next_step":1,
        "next_steps":[{"message":"text","fresh_session":false,"reason":"r"},
            {"message":" /rs:steer now ","fresh_session":true,"reason":"r"}]});
    assert_eq!(
        lifecycle.report(&with_next),
        answer("→ /rs:steer now, in a new session", false, true)
    );
    assert_eq!(
        lifecycle.report(&completed),
        answer(ALREADY_REPORTED, false, false)
    );
    lifecycle.prompted(Prompt::Reply);
    lifecycle.answered();
    assert!(matches!(
        lifecycle.turn_ended(&commands, false),
        Ended::Completed(_)
    ));
    assert_eq!(lifecycle.turn_ended(&commands, false), Ended::Nothing);

    // Abandoned, for the user to confirm: kept running, waiting, or ended without even a
    // forced next step.
    lifecycle.prompted(Prompt::Command("rs:forced"));
    let abandoned = json!({"summary":"Half done.\n","status":"abandoned",
        "next_steps":[{"message":"/rs:steer","fresh_session":false}]});
    let Reported::Abandon(abandon) = lifecycle.report(&abandoned) else {
        panic!("not asked");
    };
    assert_eq!(abandon.title(), "Abandon /rs:forced?");
    assert_eq!(
        abandon.message(),
        "Half done.\n\nAbandoning ends `/rs:forced` now. No next step will run."
    );
    assert_eq!(
        lifecycle.abandon(&abandon, Some(1)),
        (
            "The user chose to keep /rs:forced running: go on with its work.".into(),
            false,
            false
        )
    );
    assert_eq!(ended(&mut lifecycle, 1), ["check"]);
    assert_eq!(
        lifecycle.abandon(&abandon, None),
        (
            "The user dismissed the question: /rs:forced is waiting for their reply.".into(),
            false,
            true
        )
    );
    assert_eq!(lifecycle.turn_ended(&commands, false), Ended::Nothing);
    lifecycle.prompted(Prompt::Reply);
    assert!(matches!(lifecycle.report(&abandoned), Reported::Abandon(_)));
    assert_eq!(
        lifecycle.abandon(&abandon, Some(0)),
        (
            "The user confirmed: /rs:forced is abandoned, and no next step will run.".into(),
            false,
            true
        )
    );
    assert_eq!(lifecycle.active(), None);
    assert_eq!(lifecycle.turn_ended(&commands, false), Ended::Nothing);

    // A question for the user leaves it waiting, dropping a report; an unknown slash
    // command leaves it.
    lifecycle.prompted(Prompt::Command("rs:loop"));
    lifecycle.report(&completed);
    assert!(lifecycle.wait());
    assert_eq!(lifecycle.turn_ended(&commands, false), Ended::Nothing);
    lifecycle.prompted(Prompt::Unknown);
    assert_eq!(lifecycle.active(), None);
    assert!(!lifecycle.wait());

    // A cancelled or failed turn leaves it waiting, dropping a report, and says so.
    assert_eq!(lifecycle.interrupted(), None);
    lifecycle.prompted(Prompt::Command("rs:loop"));
    assert_eq!(
        lifecycle.interrupted().as_deref(),
        Some("/rs:loop is waiting for you. Reply to continue.")
    );
    lifecycle.prompted(Prompt::Reply);
    lifecycle.report(&completed);
    assert_eq!(
        lifecycle.interrupted().as_deref(),
        Some("/rs:loop is waiting for you; its completed report was dropped. Reply to continue.")
    );
    assert_eq!(lifecycle.turn_ended(&commands, false), Ended::Nothing);

    let invalid = json!({"summary":" ","status":"done","next_steps":[{"message":1}],
        "recommended_next_step":-1});
    let Reported::Answer(text, true, false) = lifecycle.report(&invalid) else {
        panic!("invalid arguments taken");
    };
    let received = serde_json::to_string_pretty(&invalid).unwrap();
    let errors = [
        "summary: must be a non-empty string with a non-blank character",
        "status: must be completed or abandoned",
        "next_steps: each entry must have a string message, a boolean fresh_session and an \
optional string reason",
        "recommended_next_step: must be an integer of at least 0",
    ];
    let errors: Vec<_> = errors.iter().map(|error| format!("  - {error}")).collect();
    assert_eq!(
        text,
        format!(
            "Validation failed for tool \"handoff\":\n{}\n\n\
Received arguments:\n{received}",
            errors.join("\n")
        )
    );
}

fn completed(command: &str, report: Value) -> Completed {
    let mut lifecycle = Lifecycle::default();
    lifecycle.prompted(Prompt::Command(command));
    let mut report = report;
    report["summary"] = json!("Done.");
    report["status"] = json!("completed");
    assert!(matches!(
        lifecycle.report(&report),
        Reported::Answer(_, false, true)
    ));
    match lifecycle.turn_ended(&commands(), false) {
        Ended::Completed(completed) => completed,
        other => panic!("{other:?}"),
    }
}

fn run(step: Step) -> Next {
    Next::Run {
        steps: vec![step],
        chosen: 0,
    }
}

fn step(message: &str, reason: Option<&str>, fresh: bool) -> Value {
    let mut step = json!({"message":message,"fresh_session":fresh});
    if let Some(reason) = reason {
        step["reason"] = json!(reason);
    }
    step
}

#[test]
fn next_steps_are_routed_as_scramjet_routes_them_without_autopilot() {
    let commands = commands();
    let none = Edges::default();
    let route = |done: &Completed, edges: &Edges, interactive| {
        let routing = route(done, &commands, edges, interactive, false);
        (routing.notices, routing.next)
    };
    let again = Step {
        index: 0,
        message: "/rs:loop  more".into(),
        reason: "again".into(),
        fresh_session: true,
        command: Some("/rs:loop more".into()),
    };
    let looped = completed(
        "rs:loop",
        json!({"recommended_next_step":0,"next_steps":[
            step("/rs:loop  more", Some("again"), true),
            step("/rs:other", Some("r"), false),
            step("/rs:steer", Some(" "), false),
            step("plain text", Some("r"), false)]}),
    );
    let skipped = "scramjet: skipped invalid next step(s): /rs:other (rs:other is not in \
closed candidates [rs:loop, rs:steer]), /rs:steer (selector-visible next steps must include \
reason), plain text (non-command messages are valid only for open policies)";
    assert_eq!(
        route(&looped, &none, true),
        (
            vec![skipped.to_owned()],
            Next::Offer {
                steps: vec![again.clone()],
                recommended: Some(0),
                autoselect: false,
            }
        )
    );
    let chain = Edges::parse("edges:\n  rs:loop:\n    rs:loop: chain\n");
    assert_eq!(route(&looped, &chain, false).1, run(again.clone()));
    let next = "scramjet: next would be /rs:loop more (fresh session)";
    assert_eq!(
        route(&looped, &none, false),
        (
            vec![
                skipped.to_owned(),
                format!("{next}; /autopilot on to chain")
            ],
            Next::Nothing
        )
    );
    let pause = Edges::parse("edges:\n  rs:loop:\n    '*': pause\n");
    assert_eq!(
        route(&looped, &pause, false).0[1],
        format!("{next}; edge setting: pause")
    );

    let misdirected = completed(
        "rs:loop",
        json!({"recommended_next_step":1,"next_steps":[
            step("/rs:loop", Some("again"), false), step("/rs:other", Some("r"), false)]}),
    );
    let (notices, next) = route(&misdirected, &chain, true);
    assert_eq!(
        notices[1],
        "scramjet: recommended_next_step 1 points to invalid next step /rs:other: rs:other is \
not in closed candidates [rs:loop, rs:steer]; valid option(s): /rs:loop"
    );
    assert!(matches!(
        next,
        Next::Offer {
            recommended: None,
            ..
        }
    ));
    let unrecommended = completed(
        "rs:loop",
        json!({"next_steps":[step("/rs:loop", Some("again"), false)]}),
    );
    assert_eq!(
        route(&unrecommended, &chain, false),
        (
            vec![
                "scramjet: missing recommended_next_step; no automatic next-step dispatch; \
valid option(s): /rs:loop"
                    .to_owned()
            ],
            Next::Nothing
        )
    );
    let invalid = completed(
        "rs:loop",
        json!({"next_steps":[step("/rs:x", None, false)]}),
    );
    assert_eq!(
        route(&invalid, &none, true),
        (
            vec!["scramjet: rs:x is not in closed candidates [rs:loop, rs:steer]".to_owned()],
            Next::Nothing
        )
    );

    // Open: text goes to the editor; blacklisted and unknown commands are left out.
    let opened = completed(
        "rs:open",
        json!({"recommended_next_step":0,"next_steps":[
            step("Write the tests", Some("next"), false),
            step("/rs:steer", Some("r"), false),
            step("/rs:nope", Some("r"), false),
            step("/rs:helper", Some("r"), false)]}),
    );
    let (notices, next) = route(&opened, &none, true);
    assert_eq!(
        notices,
        [
            "scramjet: skipped invalid next step(s): /rs:steer (rs:steer is blacklisted), \
/rs:nope (rs:nope is not registered), /rs:helper (rs:helper is not user-invocable (its \
instructions are for other commands to get))"
        ]
    );
    let Next::Offer { steps, .. } = next else {
        panic!("{next:?}")
    };
    assert_eq!(steps[0].command, None);
    assert_eq!(
        route(&opened, &none, false).0[1],
        "scramjet: next would be Write the tests; /autopilot on only auto-dispatches command \
next steps"
    );

    // Forced: the target runs, with the arguments of a matching first step.
    let forced = |steps: Value| {
        route(
            &completed("rs:forced", json!({"next_steps":steps})),
            &none,
            false,
        )
    };
    let target = |command: &str, fresh| Step {
        index: 0,
        message: command.into(),
        reason: String::new(),
        fresh_session: fresh,
        command: Some(command.into()),
    };
    assert_eq!(forced(json!([])), (vec![], run(target("/rs:steer", false))));
    assert_eq!(
        forced(json!([step("/rs:steer 5", None, true)])),
        (vec![], run(target("/rs:steer 5", true)))
    );
    assert_eq!(
        forced(json!([step("/rs:loop", None, true)])),
        (
            vec![
                "scramjet: forced target is \"rs:steer\"; agent supplied next_steps name \
\"rs:loop\" — ignoring supplied forced handoff"
                    .to_owned()
            ],
            run(target("/rs:steer", false))
        )
    );
    assert_eq!(
        route(
            &completed("rs:forced-helper", json!({"next_steps":[]})),
            &none,
            false
        ),
        (
            vec![
                "scramjet: forced target \"rs:helper\" is not user-invocable; auto-continue \
skipped"
                    .to_owned()
            ],
            Next::Nothing
        )
    );
    let asked = completed(
        "rs:ask",
        json!({"next_steps":[step("/rs:loop", Some("r"), false)]}),
    );
    assert_eq!(
        route(&asked, &none, true),
        (
            vec![
                "scramjet: ask-mode command; agent proposed next steps — ignored, waiting \
for user"
                    .to_owned()
            ],
            Next::Nothing
        )
    );
    let unpoliced = completed(
        "rs:steer",
        json!({"next_steps":[step("/rs:loop", Some("r"), false)]}),
    );
    assert_eq!(route(&unpoliced, &none, true), (vec![], Next::Nothing));
}

#[test]
fn autopilot_runs_the_recommended_command_as_scramjet_does() {
    let commands = commands();
    let none = Edges::default();
    let pause = Edges::parse("edges:\n  rs:loop:\n    rs:loop: pause\n");
    let route = |done: &Completed, edges: &Edges, interactive| {
        let routing = route(done, &commands, edges, interactive, true);
        (routing.notices, routing.next)
    };
    let autoselect = |next: Next| match next {
        Next::Offer { autoselect, .. } => autoselect,
        other => panic!("{other:?}"),
    };
    let looped = completed(
        "rs:loop",
        json!({"recommended_next_step":0,"next_steps":[
            step("/rs:loop 2", Some("again"), false), step("/rs:steer", Some("r"), false)]}),
    );
    // The list chooses the recommended command after a countdown, unless its edge pauses.
    assert!(autoselect(route(&looped, &none, true).1));
    assert!(!autoselect(route(&looped, &pause, true).1));
    let (notices, next) = route(&looped, &none, false);
    assert!(notices.is_empty(), "{notices:?}");
    let Next::Run { steps, chosen: 0 } = next else {
        panic!("{next:?}")
    };
    let offered: Vec<_> = steps.iter().map(|step| step.command.as_deref()).collect();
    assert_eq!(offered, [Some("/rs:loop 2"), Some("/rs:steer")]);
    assert_eq!(
        route(&looped, &pause, false),
        (
            vec!["scramjet: next would be /rs:loop 2; edge setting: pause".to_owned()],
            Next::Nothing
        )
    );
    // Without a recommendation, or with text recommended, nothing is chosen.
    let unrecommended = completed(
        "rs:loop",
        json!({"next_steps":[step("/rs:loop", Some("again"), false)]}),
    );
    assert!(!autoselect(route(&unrecommended, &none, true).1));
    assert_eq!(route(&unrecommended, &none, false).1, Next::Nothing);
    let text = completed(
        "rs:open",
        json!({"recommended_next_step":0,"next_steps":[
            step("Write the tests", Some("next"), false)]}),
    );
    assert!(!autoselect(route(&text, &none, true).1));
    assert_eq!(
        route(&text, &none, false),
        (
            vec![
                "scramjet: recommended next step is not a slash command (Write the tests); \
automatic dispatch skipped"
                    .to_owned()
            ],
            Next::Nothing
        )
    );
    // The status check tells the model.
    let policy = commands.get("rs:loop").and_then(|c| c.next.as_ref());
    let on = probe_message(policy, "rs:loop", true);
    let off = probe_message(policy, "rs:loop", false);
    assert_eq!(
        on,
        off.replace(
            "With `/autopilot off`, set it to highlight the best option for the user; \
Scramjet will not auto-dispatch it.",
            "With `/autopilot on`, set it to highlight the selected entry; Scramjet \
auto-dispatches it only when its message is a slash command."
        )
    );
    assert_ne!(on, off);
}

#[test]
fn choices_are_recorded_as_scramjet_records_them_with_fresh_sessions_marked() {
    let steps = [
        Step {
            index: 0,
            message: "/rs:loop".into(),
            reason: "Continue\nnow.".into(),
            fresh_session: true,
            command: Some("/rs:loop".into()),
        },
        Step {
            index: 2,
            message: "/rs:steer".into(),
            reason: String::new(),
            fresh_session: false,
            command: Some("/rs:steer".into()),
        },
    ];
    assert_eq!(
        record(Source::Completion("rs:loop"), &steps, Some(1)),
        "Next step (from rs:loop):\n  /rs:loop (fresh session) — Continue now.\n→ /rs:steer"
    );
    assert_eq!(
        record(Source::Completion("rs:loop"), &steps, None),
        "Next step (from rs:loop):\n- /rs:loop (fresh session) — Continue now.\n- /rs:steer\n\
Cancelled"
    );
    let arguments = record_arguments(Source::Completion("rs:loop"), &steps, Some(1), Some(0));
    assert_eq!(
        arguments["options"],
        json!([{"message":"/rs:loop","reason":"Continue\nnow.","freshSession":true},
            {"message":"/rs:steer","index":2}])
    );
    assert_eq!(arguments["recommendedIndex"], 1);
    // The record keeps the list as it was offered.
    let reopened = Reopened::of(&arguments).unwrap();
    assert_eq!(reopened.steps, steps);
    assert_eq!(reopened.recommended, Some(1));
    assert_eq!(reopened.source(), Source::Completion("rs:loop"));
    // A text step goes into the editor, in this session.
    let text = Step {
        command: None,
        message: "write the notes".into(),
        ..steps[0].clone()
    };
    assert_eq!(
        record(Source::Suggestion, &[text], Some(0)),
        "Agent-suggested next step:\n→ write the notes — Continue now."
    );
    assert_eq!(steps[1].label(), "2: /rs:steer");
    assert_eq!(
        clean_notice(&"x".repeat(250)),
        format!("{}…", "x".repeat(199))
    );
    assert_eq!(clean_notice(&"x".repeat(200)), "x".repeat(200));
}
