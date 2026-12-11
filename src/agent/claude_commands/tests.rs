use super::super::tests::ScratchDir;
use super::*;

fn scratch(name: &str) -> ScratchDir {
    let path = std::env::temp_dir().join(format!(
        "scramjet-claude-commands-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&path);
    ScratchDir::new(path)
}

fn none() -> Variables {
    Variables {
        project: PathBuf::from("/p"),
        session: "s".to_owned(),
        effort: "high".to_owned(),
    }
}

#[test]
fn the_sessions_variables_follow_the_arguments() {
    let variables = Variables {
        project: PathBuf::from("/work/repo"),
        session: "1795-42".to_owned(),
        effort: "low".to_owned(),
    };
    let body = substitute(
        "In ${CLAUDE_PROJECT_DIR} (${CLAUDE_SESSION_ID}, ${CLAUDE_EFFORT}): $0; \\${CLAUDE_EFFORT} ${CLAUDE_OTHER} $CLAUDE_EFFORT",
        "${CLAUDE_SESSION_ID}",
        &[],
    );
    assert_eq!(
        variables.substitute(&body),
        "In /work/repo (1795-42, low): 1795-42; \\low ${CLAUDE_OTHER} $CLAUDE_EFFORT"
    );
}

#[test]
fn arguments_are_substituted_as_claude_code_does() {
    let names = ["file".to_owned(), "mode".to_owned()];
    let cases = [
        ("Review $ARGUMENTS.", "a b", "Review a b."),
        ("$0 then $1, $2", "a 'b c'", "a then b c, $2"),
        (
            "$ARGUMENTS[1] of $ARGUMENTS[0]; $ARGUMENTS[5]",
            "x y",
            "y of x; $ARGUMENTS[5]",
        ),
        (
            "Open $file in $mode, not $filex or $file[0]",
            "f.rs",
            "Open f.rs in , not $filex or $file[0]",
        ),
        (
            "Costs \\$1 and \\$ARGUMENTS, $1x",
            "a b",
            "Costs $1 and $ARGUMENTS, $1x\n\nARGUMENTS: a b",
        ),
        (
            "No placeholders.",
            "a b",
            "No placeholders.\n\nARGUMENTS: a b",
        ),
        ("No placeholders.", "", "No placeholders."),
        ("Price: $ alone, \\$x", "", "Price: $ alone, \\$x"),
        ("Given: $ARGUMENTS", "", "Given: "),
        (
            "$0 is \"$ARGUMENTS\"",
            "$1 $ARGUMENTS",
            "$1 is \"$1 $ARGUMENTS\"",
        ),
    ];
    for (body, args, expected) in cases {
        assert_eq!(
            substitute(body, args, &names),
            expected,
            "{body} with {args}"
        );
    }
}

#[test]
fn commands_are_found_from_the_project_up_to_its_git_root_then_the_users() {
    let scratch = scratch("places");
    let top = scratch.0.join("repo");
    let root = top.join("sub");
    let home = scratch.0.join("home");
    let write = |path: PathBuf, text: &str| {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    fs::create_dir_all(top.join(".git")).unwrap();
    write(
        root.join(COMMANDS).join("review.md"),
        "---\ndescription: \"Project review\"\nargument-hint: \"[issue]\"\n---\n\nReview $ARGUMENTS",
    );
    write(
        root.join(COMMANDS).join("ops/deploy.md"),
        "# Deploy it\n\nnow",
    );
    write(root.join(COMMANDS).join(".hidden.md"), "no");
    write(root.join(COMMANDS).join("notes.txt"), "no");
    write(top.join(COMMANDS).join("review.md"), "another");
    write(
        top.join(COMMANDS).join("top.md"),
        "---\nbad: x\n[\n---\nFrom the top",
    );
    write(
        scratch.0.join(COMMANDS).join("above.md"),
        "above the Git root",
    );
    write(home.join(COMMANDS).join("mine.md"), "Mine");
    write(
        home.join(COMMANDS).join("ops/deploy.md"),
        "# Deploy it\n\nnow",
    );
    let found = ClaudeCommands::load(&places(&root, Some(&home.join(".claude"))), &root);
    let names: Vec<_> = found.list().iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "claude:ops:deploy",
            "claude:review",
            "claude:top",
            "claude:mine"
        ]
    );
    // Not read, none of them is found.
    assert!(
        ClaudeCommands::discover(&root, &[], false)
            .list()
            .is_empty()
    );
    let review = &found.list()[1];
    assert_eq!(review.description, "Project review");
    assert_eq!(review.argument_hint.as_deref(), Some("[issue]"));
    assert_eq!(found.list()[0].description, "Deploy it");
    assert_eq!(found.list()[2].description, "From the top");
    // The other review.md and the top's frontmatter warn; an identical copy does not.
    let warnings: Vec<_> = found.warnings().iter().map(|w| w.to_string()).collect();
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(warnings[0].contains("name already loaded"), "{warnings:?}");
    assert!(warnings[1].contains("frontmatter ignored"), "{warnings:?}");
    assert_eq!(
        found.expand("/claude:review  42 now\n", &none()),
        Some(Ok("Review 42 now".to_owned()))
    );
    assert_eq!(
        found.expand("/claude:top 7", &none()),
        Some(Ok("From the top\n\nARGUMENTS: 7".to_owned()))
    );
    assert_eq!(found.expand("/claude:reviews", &none()), None);
    assert_eq!(found.expand("claude:review", &none()), None);
    // Never by the bare name, which hides where it comes from.
    assert_eq!(found.expand("/review 42", &none()), None);
    fs::remove_file(root.join(COMMANDS).join("review.md")).unwrap();
    assert!(
        found
            .expand("/claude:review", &none())
            .unwrap()
            .unwrap_err()
            .contains("cannot read")
    );
    // The home as the project lists its commands once, as the user's.
    let mine: Vec<PathBuf> = (places(&home, Some(&home.join(".claude"))).into_iter())
        .map(|place| place.directory)
        .collect();
    assert_eq!(mine.last(), Some(&home.join(COMMANDS)));
    assert_eq!(
        mine.iter().filter(|p| **p == home.join(COMMANDS)).count(),
        1
    );
}

#[test]
fn shell_commands_are_found_as_claude_code_finds_them() {
    let found = |body: &str| -> Vec<(String, String)> { shell_commands(body) };
    let pair = |raw: &str, command: &str| (raw.to_owned(), command.to_owned());
    assert_eq!(
        found("Status: !`git status`\n!`git diff`, and !`  `."),
        [
            pair("!`git status`", "git status"),
            pair("!`git diff`", "git diff")
        ]
    );
    assert_eq!(
        found("Log: !`git log`\n```!\ngit log -3\ngit tag\n```\nthen !`date`"),
        [
            pair("!`git log`", "git log"),
            pair("```!\ngit log -3\ngit tag\n```", "git log -3\ngit tag"),
            pair("!`date`", "date")
        ]
    );
    // Not after a word, nor in a code span, nor unclosed; a span right after `!` is one.
    assert_eq!(found("Hi!`no` and `!`no`` and !`open"), []);
    assert_eq!(found("`code` !`yes` `x`"), [pair("!`yes`", "yes")]);
    assert_eq!(found("é !`echo ü`"), [pair("!`echo ü`", "echo ü")]);
    assert_eq!(found("```!```"), []);
}

#[test]
fn arguments_cannot_start_a_shell_command() {
    assert_eq!(inert("!`rm -rf x`"), "\\! `rm -rf x`");
    assert_eq!(inert("a `!b` c! !d"), "a ` \\!b` c! \\!d");
    let body = substitute("Look at $ARGUMENTS", "!`touch x`", &[]);
    assert_eq!(body, "Look at \\! `touch x`");
    assert_eq!(shell_commands(&body), []);
    let body = substitute("No placeholders.", "x !`id`", &[]);
    assert_eq!(shell_commands(&body), []);
}

#[test]
fn named_arguments_come_from_the_frontmatter() {
    let scratch = scratch("named");
    let directory = scratch.0.join(COMMANDS);
    fs::create_dir_all(&directory).unwrap();
    let text = "---\narguments: [issue, \"2\", branch]\n---\nFix $issue on $branch";
    fs::write(directory.join("fix.md"), text).unwrap();
    let found = ClaudeCommands::load(&[Place::plain(directory)], &scratch.0);
    assert_eq!(
        found.expand("/claude:fix 12 main", &none()),
        Some(Ok("Fix 12 on main".to_owned()))
    );
}

#[test]
fn a_plugins_commands_are_named_by_it_and_given_its_directory() {
    let scratch = scratch("plugin");
    let directory = scratch.0.join("dev").join("1.0.0");
    fs::create_dir_all(directory.join("commands/sub")).unwrap();
    let text = "---\ndescription: Develop\n---\nRun ${CLAUDE_PLUGIN_ROOT}/go.sh $ARGUMENTS";
    fs::write(directory.join("commands/feature.md"), text).unwrap();
    fs::write(directory.join("commands/sub/deep.md"), "Deep").unwrap();
    let sets = [
        Set {
            name: "dev".into(),
            directory: directory.clone(),
            origin: Origin::ClaudeCode,
            skills: None,
            data: None,
        },
        Set {
            name: "other".into(),
            directory: directory.clone(),
            origin: Origin::Installed,
            skills: None,
            data: None,
        },
    ];
    let found = ClaudeCommands::load(&plugins(&sets).collect::<Vec<_>>(), &scratch.0);
    let names: Vec<_> = found.list().iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["dev:feature", "dev:sub:deep"]);
    assert_eq!(found.list()[0].description, "Develop");
    assert_eq!(found.list()[0].plugin.as_ref(), Some(&directory));
    let run = format!("Run {}/go.sh now", directory.display()).replace('\\', "/");
    assert_eq!(found.expand("/dev:feature now", &none()), Some(Ok(run)));
    assert_eq!(found.expand("/feature", &none()), None);
}
