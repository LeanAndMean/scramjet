use super::*;

fn read(value: Value) -> (Hooks, Vec<String>) {
    let mut warnings = Vec::new();
    (Hooks::read(&value, "s.json", &mut warnings), warnings)
}

fn call(name: &str, arguments: Value) -> Call<'_> {
    Call { name, arguments }
}

fn commands<'a>(hooks: &'a Hooks, event: Event, call: &Call) -> Vec<&'a str> {
    let names = names(call);
    (hooks
        .matching(event, call, &names, Path::new("/p"))
        .into_iter())
    .map(|command| command.command.as_str())
    .collect()
}

#[test]
fn claude_codes_hooks_are_read_and_what_scramjet_does_not_run_is_named_once() {
    let (hooks, warnings) = read(json!({
        "PreToolUse": [
            {"matcher": "Bash", "hooks": [
                {"type": "command", "command": "a", "timeout": 5},
                {"type": "prompt", "prompt": "Safe?"},
                {"type": "command", "command": "a"},
                {"type": "http", "url": "http://localhost"},
            ]},
            {"matcher": "(", "hooks": [{"type": "command", "command": "b"}]},
            {"hooks": [{"type": "command", "command": "c", "timeout": 0}]},
        ],
        "PostToolBatch": [{"hooks": [{"type": "command", "command": "d"}]}],
        "TaskCreated": [{"hooks": [{"type": "command", "command": "e"}]}],
        "PostToolUse": {"matcher": "Write"},
        "BeforeEverything": [],
    }));
    assert_eq!(
        warnings,
        [
            "s.json: hooks.BeforeEverything is not one of Claude Code's events; ignored",
            "s.json: hooks.PostToolUse must be a list of matchers with their hooks; ignored",
            "s.json: hooks.PreToolUse[1].matcher is not a regular expression; ignored",
            "s.json: hooks.PreToolUse[2].hooks[0].timeout must be seconds, above 0; ignored",
            "s.json: Scramjet does not run PostToolBatch and TaskCreated hooks, nor \"prompt\" and \
             \"http\" hooks; skipped",
        ]
    );
    let bash = call("bash", json!({"command": "ls"}));
    assert_eq!(commands(&hooks, Event::PreToolUse, &bash), ["a"]);
    let names = names(&bash);
    let found = hooks.matching(Event::PreToolUse, &bash, &names, Path::new("/p"));
    assert_eq!(found[0].timeout, Some(Duration::from_secs(5)));
    assert!(commands(&hooks, Event::PostToolUse, &bash).is_empty());
    let (_, warnings) = read(json!(["no setting's type"]));
    assert_eq!(
        warnings,
        [
            "s.json: hooks must be an object of events, each a list of matchers with their hooks; \
          ignored"
        ]
    );
}

#[test]
fn prompt_and_stop_hooks_read_no_matcher_and_stop_failures_match_the_error() {
    let hook = |command: &str| json!({"type": "command", "command": command});
    let (hooks, warnings) = read(json!({
        "UserPromptSubmit": [{"matcher": "(", "hooks": [hook("p")]}],
        "Stop": [{"matcher": "nothing", "hooks": [hook("s"), {"type": "command",
            "command": "never", "if": "Bash"}]}],
        "StopFailure": [
            {"matcher": "rate_limit|server_error", "hooks": [hook("busy")]},
            {"matcher": "rate-limit", "hooks": [hook("regex")]},
            {"hooks": [hook("any")]},
        ],
    }));
    assert!(warnings.is_empty(), "{warnings:?}");
    let on = |event, value| -> Vec<&str> {
        (hooks.matching_on(event, value).into_iter())
            .map(|command| command.command.as_str())
            .collect()
    };
    assert_eq!(on(Event::UserPromptSubmit, None), ["p"]);
    assert_eq!(on(Event::Stop, None), ["s"]);
    assert_eq!(
        on(Event::StopFailure, Some("server_error")),
        ["busy", "any"]
    );
    assert_eq!(on(Event::StopFailure, Some("unknown")), ["any"]);
    assert_eq!(
        on(Event::StopFailure, Some("rate-limit!")),
        ["regex", "any"]
    );
    let bash = call("bash", json!({"command": "ls"}));
    assert!(commands(&hooks, Event::PreToolUse, &bash).is_empty());
}

#[test]
fn subagent_hooks_match_the_agents_name_and_plugin_names_by_pattern() {
    let hook = |command: &str| json!({"type": "command", "command": command});
    let (hooks, warnings) = read(json!({
        "SubagentStart": [
            {"matcher": "looker|reviewer", "hooks": [hook("named")]},
            {"matcher": "^mach12:code-.*$", "hooks": [hook("plugin")]},
            {"hooks": [hook("any")]},
        ],
        "SubagentStop": [{"matcher": "looker", "hooks": [hook("stop")]}],
    }));
    assert!(warnings.is_empty(), "{warnings:?}");
    let on = |event, value| -> Vec<&str> {
        (hooks.matching_on(event, Some(value)).into_iter())
            .map(|command| command.command.as_str())
            .collect()
    };
    assert_eq!(on(Event::SubagentStart, "looker"), ["named", "any"]);
    assert_eq!(
        on(Event::SubagentStart, "mach12:code-reviewer"),
        ["plugin", "any"]
    );
    assert_eq!(on(Event::SubagentStart, "look"), ["any"]);
    assert_eq!(on(Event::SubagentStop, "looker"), ["stop"]);
    assert!(on(Event::SubagentStop, "reviewer").is_empty());
}

#[test]
fn matchers_take_claude_codes_codexs_and_scramjets_tool_names() {
    let command = |matcher: &str| json!([{"matcher": matcher, "hooks": [{"type": "command", "command": matcher}]}]);
    let (hooks, warnings) = read(json!({"PostToolUse": [
        command("Edit|Write")[0], command("apply_patch")[0], command("edit")[0],
        command("mcp__github__.*")[0], command("Task")[0], command("Glob, LS")[0],
        command("*")[0], command("^Bash$")[0],
    ]}));
    assert!(warnings.is_empty(), "{warnings:?}");
    let post =
        |name: &str, arguments: Value| commands(&hooks, Event::PostToolUse, &call(name, arguments));
    assert_eq!(
        post("edit", json!({})),
        ["Edit|Write", "apply_patch", "edit", "*"]
    );
    assert_eq!(post("write", json!({})), ["Edit|Write", "apply_patch", "*"]);
    let mcp = json!({"server": "github", "tool": "search", "arguments": {}});
    assert_eq!(post(mcp::CALL, mcp), ["mcp__github__.*", "*"]);
    assert_eq!(post(subagent::NAME, json!({})), ["Task", "*"]);
    assert_eq!(post("find", json!({})), ["Glob, LS", "*"]);
    assert_eq!(post("bash", json!({})), ["*", "^Bash$"]);
    assert_eq!(names(&call("bash", json!({})))[0], "Bash");
}

#[test]
fn a_hooks_if_narrows_it_by_the_commands_and_paths_claude_codes_rules_name() {
    let command = |rule: &str| json!({"type": "command", "command": rule, "if": rule});
    let (hooks, warnings) = read(json!({"PreToolUse": [{"hooks": [
        command("Bash(git *)"), command("Bash(rm:*)"), command("Edit(*.ts)"),
        command("Edit(src/**)"), command("Write"), command("Read(//etc/**)"),
    ]}, {"hooks": [{"type": "command", "command": "x", "if": "Bash(git"}]}]}));
    assert_eq!(
        warnings,
        [
            "s.json: hooks.PreToolUse[1].hooks[0].if must be a permission rule, such as \
          \"Bash(git *)\"; ignored"
        ]
    );
    let pre =
        |name: &str, arguments: Value| commands(&hooks, Event::PreToolUse, &call(name, arguments));
    let bash = |command: &str| pre("bash", json!({"command": command}));
    assert_eq!(bash("FOO=bar git push"), ["Bash(git *)"]);
    assert_eq!(bash("npm test && git"), ["Bash(git *)"]);
    assert_eq!(bash("rm -rf x | cat"), ["Bash(rm:*)"]);
    assert!(bash("ls; gitk").is_empty());
    assert_eq!(bash("echo $(date)"), ["Bash(git *)", "Bash(rm:*)"]);
    let edit = |path: &str| pre("edit", json!({"path": path, "edits": []}));
    assert_eq!(edit("a/b.ts"), ["Edit(*.ts)"]);
    assert_eq!(edit("/p/src/deep/c.rs"), ["Edit(src/**)"]);
    assert!(edit("/elsewhere/src/c.rs").is_empty());
    assert!(edit("lib/c.rs").is_empty());
    assert_eq!(pre("write", json!({"path": "any"})), ["Write"]);
    assert_eq!(
        pre("read", json!({"path": "/etc/hosts"})),
        ["Read(//etc/**)"]
    );
    assert!(pre("read", json!({"path": "hosts"})).is_empty());
}

#[test]
fn hooks_are_given_claude_codes_file_fields_and_what_they_change_reaches_scramjets() {
    let root = Path::new("/p");
    let edit = call(
        "edit",
        json!({"path": "a.rs", "edits": [{"oldText": "x", "newText": "y"}]}),
    );
    let input = tool_input(&edit, root);
    let native = |path: &str| Path::new(path).components().collect::<std::path::PathBuf>();
    assert_eq!(
        input["file_path"],
        native("/p/a.rs").to_string_lossy().as_ref()
    );
    assert_eq!(
        (
            &input["old_string"],
            &input["new_string"],
            &input["replace_all"]
        ),
        (&json!("x"), &json!("y"), &json!(false))
    );
    let mut updated = input.clone();
    updated["new_string"] = json!("z");
    updated["file_path"] = json!("/p/b.rs");
    assert_eq!(
        arguments(&edit, updated, root),
        json!({"path": "/p/b.rs", "edits": [{"oldText": "x", "newText": "z", "replaceAll": false}]})
    );
    let mut updated = input;
    updated["path"] = json!("c.rs");
    assert_eq!(
        arguments(&edit, updated, root),
        json!({"path": "c.rs", "edits": [{"oldText": "x", "newText": "y"}]})
    );
    let mcp = call(
        mcp::CALL,
        json!({"server": "s", "tool": "t", "arguments": {"q": 1}}),
    );
    assert_eq!(tool_input(&mcp, root), json!({"q": 1}));
    assert_eq!(
        arguments(&mcp, json!({"q": 2}), root),
        json!({"server": "s", "tool": "t", "arguments": {"q": 2}})
    );
}

#[test]
fn a_hooks_exit_and_output_are_read_as_claude_codes_are() {
    let command = Command {
        command: "check".into(),
        args: None,
        timeout: None,
        rule: None,
        blocks: false,
        background: false,
        plugin: None,
    };
    let exited = |code: i32, stdout: &str, stderr: &str| {
        Ok(Exited {
            code: Some(code),
            stdout: stdout.into(),
            stderr: stderr.into(),
        })
    };
    let mut told = Vec::new();
    let mut said = |event, command: &Command, ran| {
        super::said(event, "PreToolUse:Bash", command, ran, &mut |text| {
            told.push(text.to_owned())
        })
    };
    let pre = Event::PreToolUse;
    let blocked = said(pre, &command, exited(2, "", "no rm"));
    assert_eq!(
        blocked.blocking.as_deref(),
        Some("PreToolUse:Bash hook error: [check]: no rm")
    );
    let allowed_but_2 = r#"{"hookSpecificOutput": {"permissionDecision": "allow"}}"#;
    assert!(
        said(pre, &command, exited(2, allowed_but_2, "x"))
            .blocking
            .is_some()
    );
    let denied = r#"{"hookSpecificOutput": {"permissionDecision": "deny", "permissionDecisionReason": "db"}, "systemMessage": "careful"}"#;
    let denied = said(pre, &command, exited(1, denied, ""));
    assert_eq!(
        denied.blocking.as_deref(),
        Some("PreToolUse:Bash hook error: [check]: db")
    );
    let failed = said(pre, &command, exited(1, "plain", "broke"));
    assert!(failed.blocking.is_none());
    let invalid = said(pre, &command, exited(0, "{not json}", ""));
    assert!(invalid.blocking.is_none());
    let blocking = Command {
        blocks: true,
        ..command.clone()
    };
    let timed_out = said(pre, &blocking, Err("timed out after 600 s".into()));
    assert_eq!(
        timed_out.blocking.as_deref(),
        Some("PreToolUse:Bash hook error: [check]: timed out after 600 s")
    );
    let replaced =
        r#"{"hookSpecificOutput": {"updatedToolOutput": {"stdout": "[redacted]", "stderr": ""}}}"#;
    let replaced = said(Event::PostToolUse, &command, exited(0, replaced, ""));
    assert_eq!(
        replaced.output.as_ref().and_then(output_text).as_deref(),
        Some("[redacted]")
    );
    let ask = Event::PermissionRequest;
    let allowed = r#"{"hookSpecificOutput": {"decision": {"behavior": "allow", "updatedInput": {"command": "ls"}, "interrupt": true}}}"#;
    let allowed = said(ask, &command, exited(0, allowed, ""));
    assert_eq!(allowed.decision, Some("allow"));
    assert_eq!(allowed.updated, Some(json!({"command": "ls"})));
    assert!(allowed.blocking.is_none() && !allowed.interrupt);
    let denied = r#"{"hookSpecificOutput": {"decision": {"behavior": "deny", "interrupt": true}}}"#;
    let denied = said(ask, &command, exited(0, denied, ""));
    assert_eq!(
        denied.blocking.as_deref(),
        Some("PreToolUse:Bash hook error: [check]: Denied by hook")
    );
    assert!(denied.interrupt);
    let two = said(ask, &blocking, exited(2, "", "not a decision"));
    assert!(two.blocking.is_none() && two.decision.is_none());
    let failed = said(ask, &blocking, exited(1, "", "broke"));
    assert!(failed.blocking.is_some(), "onFailure: block denies it");
    assert_eq!(
        told,
        [
            "careful",
            "PreToolUse:Bash hook failed: [check]: exit code 1: broke",
            "PreToolUse:Bash hook failed: [check]: its JSON output: key must be a string at line \
             1 column 2",
            "PreToolUse:Bash hook failed: [check]: timed out after 600 s",
            "PreToolUse:Bash hook error: [check]: not a decision",
            "PreToolUse:Bash hook failed: [check]: exit code 1: broke",
        ]
    );
}

#[test]
fn prompt_and_stop_hooks_output_is_read_as_claude_codes_is() {
    let command = Command {
        command: "check".into(),
        args: None,
        timeout: None,
        rule: None,
        blocks: false,
        background: false,
        plugin: None,
    };
    let exited = |code: i32, stdout: &str, stderr: &str| {
        Ok(Exited {
            code: Some(code),
            stdout: stdout.into(),
            stderr: stderr.into(),
        })
    };
    let mut told = Vec::new();
    let mut said = |event: Event, ran| {
        super::said(event, event.name(), &command, ran, &mut |text| {
            told.push(text.to_owned())
        })
    };
    let prompt = Event::UserPromptSubmit;
    let plain = said(prompt, exited(0, "branch: main\n", ""));
    assert_eq!(plain.plain.as_deref(), Some("branch: main"));
    assert!(plain.blocking.is_none());
    let block = r#"{"decision": "block", "reason": "no secrets", "hookSpecificOutput": {"suppressOriginalPrompt": true}}"#;
    let block = said(prompt, exited(0, block, ""));
    assert_eq!(block.why.as_deref(), Some("no secrets"));
    assert!(block.suppress && block.plain.is_none());
    let stopped = said(
        prompt,
        exited(0, r#"{"continue": false, "stopReason": "later"}"#, ""),
    );
    assert_eq!(stopped.stop.as_deref(), Some("later"));
    let stop = Event::Stop;
    let feedback = said(stop, exited(2, "", "run the tests"));
    assert_eq!(
        feedback.blocking.as_deref(),
        Some("Stop hook error: [check]: run the tests")
    );
    let missing = said(stop, exited(2, "", "bash: x.sh: No such file or directory"));
    assert!(missing.blocking.is_none());
    let context = r#"{"hookSpecificOutput": {"additionalContext": "lint first"}}"#;
    assert_eq!(
        said(stop, exited(0, context, "")).context.as_deref(),
        Some("lint first")
    );
    let failure = said(Event::StopFailure, exited(2, r#"{"continue": false}"#, "x"));
    assert!(failure.blocking.is_none() && failure.stop.is_none());
    assert_eq!(
        told,
        ["Stop hook failed: [check]: exit code 2: bash: x.sh: No such file or directory"]
    );
}

#[test]
fn a_hook_in_exec_form_gets_its_arguments_unquoted_and_the_project_directory() {
    if crate::agent::tests::missing("sh") {
        return;
    }
    let command = Command {
        command: "sh".into(),
        args: Some(vec![
            "-c".into(),
            "cat; printf ' %s %s' \"$1\" \"$CLAUDE_PROJECT_DIR\"".into(),
            // Git for Windows' sh, as every Cygwin program, reads a ' in its command line as a quote.
            if cfg!(windows) { "its" } else { "it's" }.into(),
            "${CLAUDE_PROJECT_DIR}/x y".into(),
        ]),
        timeout: None,
        rule: None,
        blocks: false,
        background: false,
        plugin: None,
    };
    let cwd = std::env::temp_dir();
    let ran = run_hook(
        &command,
        b"{}",
        &cwd,
        Path::new("/proj"),
        TIMEOUT,
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(ran.code, Some(0));
    assert_eq!(ran.stdout, "{} /proj/x y /proj");
}

#[test]
fn a_plugins_hooks_get_its_directories_and_make_its_data_directory_once_named() {
    if crate::agent::tests::missing("sh") {
        return;
    }
    let scratch =
        std::env::temp_dir().join(format!("scramjet-plugin-hooks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    let (root, data) = (scratch.join("plugin"), scratch.join("data"));
    std::fs::create_dir_all(root.join("hooks")).unwrap();
    let file = json!({"description": "Lints", "hooks": {"PostToolUse": [{"hooks": [
        {"type": "command", "command": "sh",
            "args": ["-c", "printf '%s %s' \"$1\" \"$CLAUDE_PLUGIN_ROOT\"", "_", "${CLAUDE_PLUGIN_DATA}/x"]},
        {"type": "command", "command": "sh", "args": ["-c", "printenv | grep ^CLAUDE_PLUGIN_D"]},
    ]}]}});
    std::fs::write(root.join("hooks/hooks.json"), file.to_string()).unwrap();
    let plugin = Plugin {
        root: root.clone(),
        data: Some(data.clone()),
    };
    let mut warnings = Vec::new();
    let hooks = Hooks::of_plugin(plugin.clone(), &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    let found = hooks.matching_on(Event::PostToolUse, None);
    assert_eq!(found.len(), 2);
    let run = |command: &Command| {
        let cancel = AtomicBool::new(false);
        run_hook(
            command,
            b"{}",
            &scratch,
            Path::new("/proj"),
            TIMEOUT,
            &cancel,
        )
        .unwrap()
    };
    let printed = run(found[1]).stdout;
    assert_eq!(printed, format!("CLAUDE_PLUGIN_DATA={}\n", data.display()));
    assert!(
        !data.exists(),
        "made though no hook names it in its command"
    );
    let ran = run(found[0]);
    assert_eq!(
        ran.stdout,
        format!("{}/x {}", data.display(), root.display())
    );
    assert!(data.is_dir());
    let mut settings = found[0].clone();
    settings.plugin = None;
    assert!(
        !settings.same(found[0]),
        "a plugin's copy of a handler runs apart"
    );
    std::fs::write(root.join("hooks/hooks.json"), "{\"PostToolUse\": [").unwrap();
    assert!(Hooks::of_plugin(plugin, &mut warnings).is_empty());
    assert!(warnings[0].contains("hooks.json: EOF"), "{warnings:?}");
    std::fs::remove_dir_all(&scratch).unwrap();
}

#[test]
fn a_terminal_sequence_is_written_again_only_from_claude_codes_allowlist() {
    let none = |_: &str| None;
    let sequence = |text: &str| terminal_sequence(text, none);
    assert_eq!(sequence("\x07").as_deref(), Some("\x07"));
    assert_eq!(
        sequence("\x1b]777;notify;Scramjet;Done\x1b\\\x07").as_deref(),
        Some("\x1b]777;notify;Scramjet;Done\x07\x07")
    );
    assert_eq!(sequence("\x1b]0\x07").as_deref(), Some("\x1b]0;\x07"));
    assert_eq!(
        sequence("\x1b]2;a\tb\u{9b}c\x07").as_deref(),
        Some("\x1b]2;abc\x07")
    );
    assert_eq!(
        sequence("\x1b]99;;Hi\x07").as_deref(),
        Some("\x1b]99;;Hi\x1b\\")
    );
    assert_eq!(
        sequence("\x1b]9;4;1;50\x07").as_deref(),
        Some("\x1b]9;4;1;50\x07")
    );
    assert_eq!(
        sequence("\x1b]9;Build done\x07").as_deref(),
        Some("\x1b]9;Build done\x07")
    );
    for rejected in [
        "",
        "plain",
        "\x1b[31m",
        "\x1b]52;c;aGk=\x07",
        "\x1b]8;;http://x\x07",
        "\x1b]1337;File=x\x07",
        "\x1b]2;unterminated",
        "\x1b]2;a\x1b[0m\x07",
        "\x1b]x;a\x07",
        "\x1b]9;1;2\x07",
        "\x1b]9; -3 apples\x07",
        "\x1b]9;4;5\x07",
        "\x07\x1b]0;ok\x07\x1b[2J",
    ] {
        assert_eq!(sequence(rejected), None, "{rejected:?}");
    }
    assert_eq!(sequence(&format!("\x1b]2;{}\x07", "a".repeat(4096))), None);
}

#[test]
fn a_terminal_sequence_passes_through_tmux_and_screen_and_ends_as_kitty_takes_it() {
    let with = |name: &'static str, value: &'static str| {
        move |asked: &str| (asked == name).then(|| value.to_owned())
    };
    assert_eq!(
        terminal_sequence("\x1b]0;t\x07\x07", with("TMUX", "/tmp/tmux-1/default,1,0")).as_deref(),
        Some("\x1bPtmux;\x1b\x1b]0;t\x07\x1b\\\x07")
    );
    assert_eq!(
        terminal_sequence("\x1b]99;;Hi\x07", with("STY", "1.pts-0")).as_deref(),
        Some("\x1bP\x1b\x1b]99;;Hi\x07\x1b\\")
    );
    assert_eq!(
        terminal_sequence("\x1b]0;t\x07", with("TERM", "xterm-kitty")).as_deref(),
        Some("\x1b]0;t\x1b\\")
    );
    assert_eq!(
        terminal_sequence("\x1b]0;t\x07", with("TMUX", "")).as_deref(),
        Some("\x1b]0;t\x07")
    );
}
