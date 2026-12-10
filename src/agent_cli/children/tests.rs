use super::*;

fn run(agent: &str, state: ChildState, items: Vec<ChildItem>) -> ChildRun {
    ChildRun {
        agent: agent.into(),
        source: "user".into(),
        model: "gpt-6-luna".into(),
        effort: Some("low".into()),
        task: "Look at the parser\nand say what breaks.".into(),
        state,
        items,
        usage: ChildUsage {
            turns: 3,
            input_tokens: 12_400,
            cached_input_tokens: 8_000,
            cache_write_tokens: 0,
            output_tokens: 950,
            cost: None,
        },
        responses: Vec::new(),
        warnings: Vec::new(),
        worktree: None,
        seconds: Some(4.25),
        started: None,
    }
}

fn call(name: &str, summary: &str) -> ChildItem {
    ran(name, summary, Some(false))
}

fn ran(name: &str, summary: &str, failed: Option<bool>) -> ChildItem {
    ChildItem::Call {
        name: name.into(),
        summary: summary.into(),
        failed,
        since: None,
    }
}

fn shown(children: &Children, full: bool) -> Vec<String> {
    let look = Look {
        width: 50,
        color: false,
        marked: false,
        full,
        hint: ", Ctrl+O to expand".to_owned(),
        design: Design::default(),
    };
    rows(children, &look, true)
}

fn single(run: ChildRun) -> Children {
    Children {
        mode: Delegation::Single,
        runs: vec![run],
    }
}

#[test]
fn usage_is_said_in_words_with_the_cost_when_it_is_known() {
    let usage = ChildUsage {
        turns: 2,
        input_tokens: 12_400,
        cached_input_tokens: 8_000,
        cache_write_tokens: 2_400,
        output_tokens: 950,
        cost: Some(0.01234),
    };
    assert_eq!(
        usage_line(&usage, Some("claude-haiku-5-5")),
        "2 turns · 2.0k in · 950 out · 8.0k cached · 2.4k written to cache · $0.0123 · \
             claude-haiku-5-5"
    );
    let priced = |cost| ChildRun {
        usage: ChildUsage { cost, ..usage },
        ..run("scout", ChildState::Done, Vec::new())
    };
    let total = |runs| {
        let children = Children {
            mode: Delegation::Parallel,
            runs,
        };
        let rows = shown(&children, false);
        let at = rows
            .iter()
            .position(|row| row.starts_with("Total: "))
            .unwrap();
        rows[at..].join(" ")
    };
    assert_eq!(
        total(vec![priced(Some(0.01)), priced(Some(0.02))]),
        "Total: 4 turns · 4.0k in · 1.9k out · 16k cached · 4.8k written to cache · $0.0300"
    );
    // A child whose cost is not known leaves the total's out.
    assert!(!total(vec![priced(Some(0.01)), priced(None)]).contains('$'));
}

#[test]
fn the_heading_names_the_agent_its_model_and_effort_or_how_far_several_got() {
    let done = run("scout", ChildState::Done, Vec::new());
    let heading = |mode, runs, summary| heading(&Children { mode, runs }, summary);
    assert_eq!(
        heading(Delegation::Single, vec![done.clone()], ""),
        ("scout".into(), "gpt-6-luna · low".into())
    );
    let unknown = ChildRun {
        model: String::new(),
        effort: None,
        ..done.clone()
    };
    assert_eq!(
        heading(Delegation::Single, vec![unknown], "").1,
        String::new()
    );
    let running = run("critic", ChildState::Running, Vec::new());
    let both = vec![done.clone(), running.clone()];
    assert_eq!(
        heading(Delegation::Parallel, both.clone(), ""),
        ("parallel".into(), "1 of 2 done".into())
    );
    assert_eq!(
        heading(Delegation::Parallel, vec![done.clone(), done.clone()], "").1,
        "2 tasks"
    );
    let chain = "chain (3 steps)\n1. scout one\n2. critic two\n3. scout three";
    assert_eq!(
        heading(Delegation::Chain, both, chain),
        ("chain".into(), "step 2 of 3".into())
    );
    let failed = ChildRun {
        state: ChildState::Failed {
            reason: None,
            message: "No".into(),
        },
        ..running
    };
    assert_eq!(
        heading(Delegation::Chain, vec![done.clone(), failed], chain).1,
        "stopped at step 2 of 3"
    );
    assert_eq!(
        heading(Delegation::Chain, vec![done; 3], chain).1,
        "3 steps"
    );
}

fn found() -> Vec<ChildItem> {
    vec![
        call("read", "src/parser.rs:1-40"),
        ChildItem::Text("First look.".into()),
        call("bash", "rg -n parse src\n| head"),
        ChildItem::Text(
            "**Tabs** break it.\nLine 2\nLine 3\nLine 4\nLine 5\nLine 6\nLine 7".into(),
        ),
    ]
}

#[test]
fn a_child_shows_its_task_latest_calls_and_reply_until_expanded() {
    let mut items: Vec<ChildItem> = (1..=4).map(|n| call("ls", &format!("d{n}"))).collect();
    items.extend(found());
    let child = single(run("scout", ChildState::Done, items));
    assert_eq!(
        shown(&child, false),
        [
            "Look at the parser",
            "and say what breaks.",
            "",
            "  … 1 earlier call, Ctrl+O to expand",
            "  ✓ ls d2",
            "  ✓ ls d3",
            "  ✓ ls d4",
            "  ✓ read src/parser.rs:1-40",
            "  ✓ bash rg -n parse src",
            "",
            "**Tabs** break it.",
            "Line 2",
            "Line 3",
            "Line 4",
            "Line 5",
            "Line 6",
            "… (1 more line, Ctrl+O to expand)",
            "3 turns · 4.4k in · 950 out · 8.0k cached",
        ]
    );
    // Expanded: every call and the texts between them, then the whole reply.
    let rows = shown(&child, true);
    assert_eq!(
        rows[2..11],
        [
            "",
            "  ✓ ls d1",
            "  ✓ ls d2",
            "  ✓ ls d3",
            "  ✓ ls d4",
            "  ✓ read src/parser.rs:1-40",
            "First look.",
            "  ✓ bash rg -n parse src",
            ""
        ]
    );
    assert_eq!(rows[rows.len() - 2], "Line 7");
    let long = ChildRun {
        task: "1\n2\n3\n4\n5".into(),
        ..run("scout", ChildState::Done, Vec::new())
    };
    assert_eq!(
        shown(&single(long), false)[..4],
        ["1", "2", "3", "… (2 more lines, Ctrl+O to expand)"]
    );
}

#[test]
fn a_failed_running_or_silent_child_says_so() {
    let mut failed = run(
        "scout",
        ChildState::Failed {
            reason: Some("aborted".into()),
            message: "Subagent was aborted".into(),
        },
        Vec::new(),
    );
    failed.warnings = vec!["write: left out".into()];
    failed.usage = ChildUsage::default();
    assert_eq!(
        shown(&single(failed.clone()), false),
        [
            "Look at the parser",
            "and say what breaks.",
            "Subagent was aborted",
            "Agent invocation warnings:",
            "- write: left out",
        ]
    );
    // What came before the failure follows it.
    failed.items = vec![
        ran("bash", "make", Some(true)),
        ChildItem::Text("Half done.".into()),
    ];
    assert_eq!(
        shown(&single(failed), false)[5..],
        ["", "Before it failed:", "  ✗ bash make", "", "Half done."]
    );
    let running = ChildRun {
        usage: ChildUsage::default(),
        ..run("scout", ChildState::Running, vec![ran("ls", ".", None)])
    };
    assert_eq!(shown(&single(running), false)[1..], ["", "  ○ ls ."]);
    // A provider's error body shows its message, and whole once results are.
    let mut busy = run(
        "scout",
        ChildState::Failed {
            reason: None,
            message: "provider: p/m: HTTP 503 Service Unavailable: \
                    {\"error\":{\"message\":\"Busy.\",\"type\":\"overloaded\"}}"
                .into(),
        },
        Vec::new(),
    );
    busy.usage = ChildUsage::default();
    assert_eq!(
        shown(&single(busy.clone()), false)[2..],
        [
            "provider: p/m: HTTP 503 Service Unavailable: Busy.",
            "(overloaded)"
        ]
    );
    assert!(shown(&single(busy), true).concat().contains("{\"error\""));
    let silent = ChildRun {
        usage: ChildUsage::default(),
        ..run("scout", ChildState::Done, Vec::new())
    };
    assert_eq!(shown(&single(silent), false)[2..], ["", "No reply"]);
}

#[test]
fn a_child_names_the_worktree_it_kept() {
    let note = "Worktree kept with 1 commits: /s/wt/a, branch worktree-a from 0123abcd.";
    let kept = ChildRun {
        worktree: Some(note.into()),
        usage: ChildUsage::default(),
        ..run(
            "writer",
            ChildState::Done,
            vec![ChildItem::Text("Done.".into())],
        )
    };
    let tail = [
        "Worktree kept with 1 commits: /s/wt/a, branch",
        "worktree-a from 0123abcd.",
    ];
    for full in [false, true] {
        assert_eq!(
            shown(&single(kept.clone()), full)[2..],
            ["", "Done.", "", tail[0], tail[1]]
        );
    }
    let chain = Children {
        mode: Delegation::Chain,
        runs: vec![run("scout", ChildState::Done, Vec::new()), kept],
    };
    // A chain's shared worktree shows once, under the step that ran last.
    for full in [false, true] {
        let rows = shown(&chain, full);
        let step = rows
            .iter()
            .position(|row| row.starts_with(" ─ ✓ 2. writer"));
        let at = rows.iter().position(|row| row.trim() == tail[0]);
        assert!(step < at && step.is_some(), "{rows:?}");
        assert_eq!(rows.iter().filter(|row| row.trim() == tail[0]).count(), 1);
    }
}

#[test]
fn each_of_several_children_is_under_a_rule_with_its_latest_calls_live() {
    let unknown = ChildRun {
        source: "unknown".into(),
        model: String::new(),
        effort: None,
        usage: ChildUsage::default(),
        seconds: Some(0.01),
        started: None,
        task: "Do nothing".into(),
        ..run(
            "nope",
            ChildState::Failed {
                reason: None,
                message: "Unknown agent: \"nope\".".into(),
            },
            Vec::new(),
        )
    };
    let mut items = found();
    items.insert(0, call("ls", "."));
    items.push(ChildItem::Call {
        name: "grep".into(),
        summary: "parse src".into(),
        failed: None,
        since: Some(std::time::Instant::now() - std::time::Duration::from_secs(3)),
    });
    let running = ChildRun {
        seconds: None,
        started: Some(std::time::Instant::now() - std::time::Duration::from_secs(12)),
        usage: ChildUsage::default(),
        ..run("scout", ChildState::Running, items)
    };
    let waiting = ChildRun {
        agent: "critic".into(),
        seconds: None,
        started: None,
        usage: ChildUsage::default(),
        ..run("critic", ChildState::Waiting, Vec::new())
    };
    let parallel = Children {
        mode: Delegation::Parallel,
        runs: vec![running, unknown.clone(), waiting.clone()],
    };
    let look = Look {
        width: 50,
        color: false,
        marked: false,
        full: false,
        hint: ", Ctrl+O to expand".to_owned(),
        design: Design::default(),
    };
    // While it runs: the task's first line and the latest three calls, the running one
    // with its time; the texts between them, and the reply, only once expanded or ended.
    assert_eq!(
        rows(&parallel, &look, false),
        [
            " ─ ○ scout ─────────────── gpt-6-luna · low · 12s",
            "  Look at the parser",
            "    … 1 earlier call, Ctrl+O to expand",
            "    ✓ read src/parser.rs:1-40",
            "    ✓ bash rg -n parse src",
            "    ○ grep parse src  3s",
            "",
            " ─ ✗ nope ───────────────────────────────────────",
            "  Do nothing",
            "  Unknown agent: \"nope\".",
            "",
            " ─ · critic ────────── gpt-6-luna · low · waiting",
            "  Look at the parser",
        ]
    );
    let full = Look {
        full: true,
        ..look.clone()
    };
    let expanded = rows(&parallel, &full, false);
    assert!(
        expanded.contains(&"  First look.".to_owned()),
        "{expanded:?}"
    );
    assert!(
        expanded.contains(&"  and say what breaks.".to_owned()),
        "{expanded:?}"
    );
    // A chain's steps after the one that failed were not run.
    let chain = Children {
        mode: Delegation::Chain,
        runs: vec![
            run("scout", ChildState::Done, found()),
            ChildRun {
                agent: "critic".into(),
                ..unknown
            },
            waiting,
        ],
    };
    let rows = shown(&chain, false);
    assert_eq!(rows[0], " ─ ✓ 1. scout ─────────── gpt-6-luna · low · 4.2s");
    assert!(
        rows.contains(&" ─ ✗ 2. critic ──────────────────────────────────".to_owned()),
        "{rows:?}"
    );
    assert!(
        rows.contains(&" ─ · 3. critic ─────── gpt-6-luna · low · not run".to_owned()),
        "{rows:?}"
    );
    assert_eq!(heading(&chain, "").1, "stopped at step 2 of 3");
    // Narrow, the right is cut before the name is.
    let narrow = Look {
        width: 24,
        ..look.clone()
    };
    let rows = super::rows(&chain, &narrow, true);
    assert_eq!(rows[0], " ─ ✓ 1. scout ─ gpt-6-…");
    assert_eq!(
        activity(&parallel, 30),
        ["○ scout → grep parse src", "✗ nope", "· critic"]
    );
}

#[test]
fn rows_are_styled_and_marked_for_the_full_screen() {
    let child = single(run("scout", ChildState::Done, found()));
    let look = Look {
        width: 12,
        color: true,
        marked: true,
        full: true,
        hint: String::new(),
        design: Design::default(),
    };
    let rows = rows(&child, &look, true);
    assert!(
        rows.iter()
            .any(|row| row.starts_with("  \x1b[32m✓\x1b[0m \x1b[1mread")),
        "{rows:?}"
    );
    // A wrapped row is marked as joined to the one before.
    assert!(
        rows.iter()
            .any(|row| row.contains(super::super::text::JOINED)),
        "{rows:?}"
    );
    assert!(
        rows.iter().any(|row| row.contains("\x1b[1mTabs\x1b[0m")),
        "{rows:?}"
    );
    // Each row of a wrapped note keeps its style.
    let kept = single(ChildRun {
        worktree: Some("Worktree kept with uncommitted changes".into()),
        ..run("scout", ChildState::Done, found())
    });
    let warning = Design::default().tone(WARNING).to_string();
    let kept = super::rows(&kept, &look, true);
    let noted: Vec<&String> = (kept.iter())
        .filter(|row| {
            ["Worktree", "kept", "uncommitted", "changes"]
                .iter()
                .any(|w| row.contains(w))
        })
        .collect();
    assert_eq!(noted.len(), 4, "{noted:?}");
    assert!(
        noted.iter().all(|row| row.starts_with(&warning)),
        "{noted:?}"
    );
}
