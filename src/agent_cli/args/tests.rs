use super::*;

fn only_tools(arguments: &[&str]) -> Option<Vec<String>> {
    let arguments = arguments.iter().map(OsString::from);
    Options::parse(arguments).unwrap().unwrap().only_tools
}

#[test]
fn sandbox_takes_codexs_modes() {
    let sandbox = |arguments: &[&str]| {
        let arguments = arguments.iter().map(OsString::from);
        Options::parse(arguments).map(|options| options.unwrap().sandbox)
    };
    assert_eq!(sandbox(&[]), Ok(None));
    assert_eq!(
        sandbox(&["-s", "read-only"]),
        Ok(Some(Some(SandboxMode::ReadOnly)))
    );
    let write = Ok(Some(Some(SandboxMode::WorkspaceWrite)));
    assert_eq!(sandbox(&["--sandbox", "workspace-write"]), write);
    assert_eq!(sandbox(&["-s", "danger-full-access"]), Ok(Some(None)));
    let refused = sandbox(&["-s", "full"]).unwrap_err();
    assert!(
        refused.starts_with("invalid --sandbox \"full\""),
        "{refused}"
    );
}

#[test]
fn tools_options_give_the_only_tools_of_the_run_as_scramjets() {
    assert_eq!(only_tools(&[]), None);
    assert_eq!(
        only_tools(&["-t", " read, grep,,subagent "]),
        Some(vec!["read".into(), "grep".into(), "subagent".into()])
    );
    assert_eq!(only_tools(&["--no-tools"]), Some(Vec::new()));
    let harness = Some(HARNESS_TOOLS.map(String::from).to_vec());
    assert_eq!(only_tools(&["-nbt"]), harness);
    assert_eq!(only_tools(&["-nt", "-nbt"]), Some(Vec::new()));
    for wins in [
        ["-nt", "--tools", "ls"],
        ["--tools", "ls", "--no-builtin-tools"],
    ] {
        assert_eq!(only_tools(&wins), Some(vec!["ls".into()]));
    }
    let missing = Options::parse(["--tools"].into_iter().map(OsString::from));
    assert!(missing.is_err_and(|error| error.starts_with("--tools requires a value")));
}

#[test]
fn tools_take_claude_codes_names_and_lists() {
    assert_eq!(
        only_tools(&["--tools", "Bash,Edit Read"]),
        Some(vec!["bash".into(), "edit".into(), "read".into()])
    );
    assert_eq!(only_tools(&["--tools", "default"]), None);
    assert_eq!(only_tools(&["--tools", ""]), Some(Vec::new()));
}

#[test]
fn resume_takes_an_id_as_claude_codes() {
    let parse = |arguments: &[&str]| Options::parse(arguments.iter().map(OsString::from));
    let start = |arguments: &[&str]| parse(arguments).unwrap().unwrap().start;
    let resumed = start(&["-p", "--resume", "1795-12", "again"]);
    assert!(matches!(resumed, Start::Session(id) if id == "1795-12"));
    let file = start(&["-r", "old.jsonl"]);
    assert!(matches!(file, Start::Session(id) if id == "old.jsonl"));
    // A message after it is not an id.
    let options = parse(&["-r", "fix the bug"]).unwrap().unwrap();
    assert!(matches!(options.start, Start::Resume));
    assert_eq!(options.messages, ["fix the bug"]);
    let error = parse(&["-r", "-p", "hi"]).err().unwrap();
    assert!(
        error.starts_with("--resume needs a session ID with -p\n"),
        "{error}"
    );
}

#[test]
fn name_names_the_session_trimmed_as_claude_codes() {
    let parse = |arguments: &[&str]| Options::parse(arguments.iter().map(OsString::from));
    let name = |arguments: &[&str]| parse(arguments).unwrap().unwrap().name;
    assert_eq!(
        name(&["-n", " Parser work ", "hi"]).as_deref(),
        Some("Parser work")
    );
    assert_eq!(name(&["-c", "--name", "Later"]).as_deref(), Some("Later"));
    assert_eq!(name(&["hi"]), None);
    let error = parse(&["--name", " "]).err().unwrap();
    assert!(error.starts_with("--name needs a name\n"), "{error}");
}

#[test]
fn mcp_config_is_repeatable_and_strict_mcp_config_a_switch() {
    let parse = |arguments: &[&str]| {
        let options = Options::parse(arguments.iter().map(OsString::from));
        let options = options.unwrap().unwrap();
        (options.mcp_configs, options.strict_mcp_config)
    };
    assert_eq!(parse(&[]), (Vec::<String>::new(), false));
    let given = [
        "--mcp-config",
        "a.json",
        "--strict-mcp-config",
        "--mcp-config",
        "{}",
    ];
    assert_eq!(parse(&given), (vec!["a.json".into(), "{}".into()], true));
    let missing = Options::parse(["--mcp-config"].into_iter().map(OsString::from));
    assert!(
        missing
            .err()
            .unwrap()
            .starts_with("--mcp-config requires a value")
    );
}

#[test]
fn no_session_and_ephemeral_start_one_not_saved_and_go_with_no_other_session_option() {
    let parse = |arguments: &[&str]| Options::parse(arguments.iter().map(OsString::from));
    let options = parse(&["--no-session", "-p", "hi"]).unwrap().unwrap();
    assert!(matches!(options.start, Start::Unsaved));
    let refused = |arguments: &[&str]| parse(arguments).err().unwrap();
    let error = refused(&["--fork", "abc", "--no-session"]);
    assert!(error.starts_with("--fork cannot be combined with --no-session\n"));
    let error = refused(&["--no-session", "-c", "--session", "abc"]);
    assert!(error.starts_with("--no-session cannot be combined with --session, --continue\n"));
    let error = refused(&["-r", "--no-session"]);
    assert!(error.starts_with("--no-session cannot be combined with --resume\n"));
    let error = refused(&["-c", "--fork", "abc"]);
    assert!(error.starts_with("--fork cannot be combined with --continue\n"));
    let options = parse(&["--ephemeral", "--bare"]).unwrap().unwrap();
    assert!(matches!(options.start, Start::Unsaved) && options.ephemeral && options.bare);
    let error = refused(&["--ephemeral", "-c"]);
    assert!(error.starts_with("--ephemeral cannot be combined with --continue\n"));
    let error = refused(&["--fork", "abc", "--ephemeral"]);
    assert!(error.starts_with("--fork cannot be combined with --ephemeral\n"));
    let options = parse(&["--no-session-persistence", "-p", "hi"])
        .unwrap()
        .unwrap();
    assert!(matches!(options.start, Start::Unsaved));
}

#[test]
fn skill_options_are_scramjets() {
    let parse = |arguments: &[&str]| {
        let arguments = arguments.iter().map(OsString::from);
        let options = Options::parse(arguments).unwrap().unwrap();
        (options.skills, options.no_skills, options.messages)
    };
    assert_eq!(parse(&[]), (vec![], false, vec![]));
    assert_eq!(
        parse(&["--skill", "a", "-ns", "--skill", "~/b.md", "go"]),
        (vec!["a".into(), "~/b.md".into()], true, vec!["go".into()])
    );
    assert!(parse(&["--no-skills"]).1);
    let missing = Options::parse(["--skill"].into_iter().map(OsString::from));
    assert!(missing.is_err_and(|error| error.starts_with("--skill requires a value")));
}

#[test]
fn theme_options_are_scramjets() {
    let parse = |arguments: &[&str]| {
        let arguments = arguments.iter().map(OsString::from);
        let options = Options::parse(arguments).unwrap().unwrap();
        (options.themes, options.no_themes, options.messages)
    };
    assert_eq!(parse(&[]), (vec![], false, vec![]));
    assert_eq!(
        parse(&["--theme", "a.json", "--no-themes", "--theme", "~/t", "go"]),
        (vec!["a.json".into(), "~/t".into()], true, vec!["go".into()])
    );
    let missing = Options::parse(["--theme"].into_iter().map(OsString::from));
    assert!(missing.is_err_and(|error| error.starts_with("--theme requires a value")));
}

#[test]
fn the_short_help_names_each_option_the_full_one_describes() {
    // Scramjet 1's options that change nothing are left to the full help.
    let quiet = "  --verbose, --mode text";
    let named = |text: &str| -> Vec<String> {
        (text.lines())
            .filter(|line| line.starts_with("  -") && !line.starts_with(quiet))
            .filter_map(|line| line[2..].split("  ").next())
            .flat_map(|column| {
                column
                    .split([' ', ','])
                    .filter(|word| word.starts_with('-'))
            })
            .map(String::from)
            .collect()
    };
    let (short, full) = (named(HELP), named(HELP_ALL));
    assert!(full.len() > 40, "{full:?}");
    for option in &full {
        assert!(short.contains(option), "{option} is not in the short help");
    }
    for option in &short {
        assert!(full.contains(option), "{option} is not in the full help");
    }
    for (arguments, help) in [(&["-h"], Help::Short), (&["--help"], Help::Short)] {
        let parsed = Options::parse(arguments.iter().map(OsString::from));
        assert_eq!(parsed.unwrap().err(), Some(help));
    }
    let parsed = Options::parse(["-p", "--help-all", "x"].into_iter().map(OsString::from));
    assert_eq!(parsed.unwrap().err(), Some(Help::All));
    let width = |text: &str| text.lines().map(|line| line.chars().count()).max();
    assert!(width(HELP) <= Some(92), "{:?}", width(HELP));
}
