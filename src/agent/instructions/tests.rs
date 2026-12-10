use super::super::ProblemFile;
use super::*;
use crate::agent::ClaudeCode;

#[test]
fn a_project_s_key_is_claude_code_s_with_a_hash_past_200() {
    assert_eq!(
        claude_project_key("/home/u/my repo.é\u{1F600}x"),
        "-home-u-my-repo----x"
    );
    let long = claude_project_key(&format!("/home/u/{}", "a".repeat(250)));
    // From Claude Code's own function, run in Node.
    assert_eq!(&long[195..], "aaaaa-bkw3mj");
}

#[test]
fn memory_is_its_first_200_lines_within_25000_bytes_with_a_warning() {
    let short = "# Memory\n- [A](a.md)\n";
    assert_eq!(memory_index(short), "# Memory\n- [A](a.md)");
    let many: String = (0..250).map(|n| format!("- line {n}\n")).collect();
    let index = memory_index(&many);
    assert!(index.contains("- line 199\n\n> WARNING: MEMORY.md is 250 lines"));
    assert!(index.ends_with("Only its first 200 lines were loaded."));
    let wide = format!("{}\n{}\n", "x".repeat(20_000), "y".repeat(10_000));
    assert!(memory_index(&wide).starts_with(&format!("{}\n\n> WARNING", "x".repeat(20_000))));
}

#[test]
fn claude_code_s_memory_is_the_main_worktree_s_and_read_only_when_on() {
    let scratch = std::env::temp_dir().join(format!("sjrs-memory-{}", std::process::id()));
    let _scratch = super::super::tests::ScratchDir::new(scratch.clone());
    let main = crate::os::canonicalize(&scratch).unwrap().join("main");
    let worktree = scratch.join("wt");
    std::fs::create_dir_all(main.join(".git/worktrees/wt")).unwrap();
    std::fs::write(main.join(".git/worktrees/wt/commondir"), "../..\n").unwrap();
    std::fs::create_dir_all(worktree.join("sub")).unwrap();
    std::fs::write(worktree.join(".git"), "gitdir: ../main/.git/worktrees/wt\n").unwrap();
    let claude = super::super::login::claude_directory().unwrap();
    let directory = (claude.join("projects"))
        .join(claude_project_key(&main.to_string_lossy()))
        .join("memory");
    let _projects = super::super::tests::ScratchDir::new(directory.parent().unwrap().into());
    std::fs::create_dir_all(&directory).unwrap();
    assert_eq!(claude_memory(&worktree), None);
    std::fs::write(
        directory.join("MEMORY.md"),
        "- [Tests](tests.md) run slow\n",
    )
    .unwrap();
    let file = directory.join("MEMORY.md");
    assert_eq!(claude_memory(&worktree.join("sub")), Some(file.clone()));
    assert_eq!(claude_memory(&main), Some(file.clone()));
    let prompt = SystemPrompt::default();
    let hidden = Hidden::default();
    let off = load(&prompt, &worktree, None, ClaudeCode::default(), &hidden);
    assert!(!off.context.iter().any(|(path, _)| *path == file));
    let on = ClaudeCode {
        memory: true,
        ..ClaudeCode::default()
    };
    let loaded = load(&prompt, &worktree, None, on, &hidden);
    assert_eq!(
        loaded.context.last(),
        Some(&(file, "- [Tests](tests.md) run slow".to_owned()))
    );
}

fn agent(
    root: &Path,
    tools: &[&str],
    commands: &Commands,
    agents: &[subagent::Definition],
    skills: &Skills,
    loaded: &Loaded,
) -> String {
    joined(&super::agent(root, tools, commands, agents, skills, loaded))
}

#[test]
fn the_parts_are_the_instructions_in_order_each_marked() {
    let loaded = Loaded {
        context: vec![
            (PathBuf::from("/p/CLAUDE.md"), "one\n".into()),
            (PathBuf::from("/p/AGENTS.md"), "two".into()),
        ],
        ..Loaded::default()
    };
    let commands = Commands::parsed(&[("set:go", "---\ndescription: Go\n---\nGo.")]);
    let parts = super::agent(
        Path::new("/p"),
        &["read"],
        &commands,
        &[],
        &Skills::default(),
        &loaded,
    );
    let sections: Vec<_> = parts
        .iter()
        .map(|part| (part.section, &*part.name))
        .collect();
    assert_eq!(
        sections,
        [
            (Section::Opening, "Opening"),
            (Section::ContextFile, "/p/CLAUDE.md"),
            (Section::ContextFile, "/p/AGENTS.md"),
            (Section::Directives, "Scramjet's directives"),
            (Section::Commands, "Commands"),
        ]
    );
    assert!(parts[1].text.starts_with("\n# Project Context\n"));
    assert_eq!(parts[2].text, "\n## /p/AGENTS.md\n\ntwo\n");
    assert!(
        parts[4].text.ends_with("- /set:go: Go"),
        "{}",
        parts[4].text
    );
}
#[test]
fn the_tools_and_guidelines_listed_are_the_configured_ones() {
    let root = Path::new("/nonexistent/scramjet-rs-instructions");
    let commands = Commands::default();
    let harness =
        (super::super::tools::HARNESS_TOOLS.into_iter()).filter(|tool| !mcp::TOOLS.contains(tool));
    let tools: Vec<&str> = ["read", "bash", "edit", "write"]
        .into_iter()
        .chain(harness)
        .collect();
    let text = agent(
        root,
        &tools,
        &commands,
        &[],
        &Skills::default(),
        &Loaded::default(),
    );
    let listed = "Available tools:\n- read: Read file contents\n- bash: Execute bash commands \
(ls, grep, find, etc.)\n- edit: Make precise file edits with exact text replacement, including \
multiple disjoint edits in one call\n- write: Create or overwrite files\n- handoff:";
    assert!(text.contains(listed), "{text}");
    let guidelines = "Guidelines:\n- Use bash for file operations like ls, rg, find, and for \
git, builds and tests\n- Use read to examine files instead of cat or sed.\n- Use edit for precise";
    assert!(text.contains(guidelines), "{text}");
    assert!(
        text.contains("- Use write only for new files or complete rewrites.\n- Prefer editing")
    );

    let text = agent(
        root,
        &super::super::tools::HARNESS_TOOLS,
        &commands,
        &[],
        &Skills::default(),
        &Loaded::default(),
    );
    assert!(text.contains("Available tools:\n- handoff:"));
    let guidelines = format!("Guidelines:\n{}\n- Be concise", suggest::GUIDELINE);
    assert!(text.contains(&guidelines), "{text}");
    let listed = format!(
        "- {}: {}\n- {}: {}\n- {}: {}\n\nGuidelines:",
        switch::NAME,
        switch::SNIPPET,
        mcp::SEARCH,
        mcp::SEARCH_SNIPPET,
        mcp::CALL,
        mcp::CALL_SNIPPET
    );
    assert!(text.contains(&listed), "{text}");
    let all = ["read", "bash", "edit", "write", "grep", "find", "ls"];
    let text = agent(
        root,
        &all,
        &commands,
        &[],
        &Skills::default(),
        &Loaded::default(),
    );
    assert!(text.contains(
        "Guidelines:\n- Prefer grep/find/ls tools over bash for file exploration (faster, \
respects .gitignore)\n- Use read"
    ));
    let text = |tools: &[&str]| {
        let (skills, loaded) = (Skills::default(), Loaded::default());
        agent(root, tools, &commands, &[], &skills, &loaded)
    };
    let windows = text(&["read", "powershell", "cmd", "grep"]);
    assert!(
        !cfg!(windows) || windows.contains("- powershell: Execute PowerShell commands\n- cmd: ")
    );
    assert!(windows.contains("- Prefer grep/find/ls tools over powershell or cmd for file"));
    let alone = text(&["powershell"]);
    assert!(alone.contains("- Use powershell for file operations like ls, rg, find, and for"));
}

#[test]
fn the_model_identity_names_models_as_their_cards_do_and_by_id_without_one() {
    let known = std::collections::HashMap::from([(
        "anthropic/c".to_owned(),
        Identity {
            id: "c".into(),
            name: Some("Claude C".into()),
            provider: Some("anthropic".into()),
        },
    )]);
    let text = identity("x", &["anthropic/c".to_owned()], &known);
    let expected = "\n\n# Model Identity\nYour model for the imminent response is: x (ID: x).\n\
Models with material responses in this session branch, the imminent one included:\n- Claude C (ID: \
c, provider: anthropic)\n- x (ID: x)\nWhen posting to GitHub, use honest contribution-aware \
attribution:\n- Credit the current model for work in the imminent response.\n- Credit prior \
models only when their material responses contributed to the published work.\n- Single credited \
model: \"Reviewed by x\"\n- Multiple credited models: describe each model's contribution (e.g., \
\"Reviewed by X (analysis) and Y (posting)\")";
    assert_eq!(text, expected);
    let current = identity("anthropic/c", &[], &known);
    assert!(current.contains("is: Claude C (ID: c, provider: anthropic)."));
}

#[test]
fn the_directives_follow_the_context_and_skills_and_the_catalogs_follow_them() {
    let root = Path::new("/nonexistent/scramjet-rs-directives");
    let commands = Commands::parsed(&[("set:pr-pre-merge", "Merge.")]);
    let text = agent(
        root,
        &[],
        &commands,
        &[],
        &Skills::default(),
        &Loaded::default(),
    );
    let text = &text[..text.find("\n\n# Available commands").unwrap()];
    let at = |heading: &str| text.find(&format!("\n# {heading}\n")).unwrap();
    assert!(at("Scramjet") < at("Prior-session fallback"));
    assert!(at("Command framing") < at("Executing actions with care"));
    assert!(text.ends_with(
        "\n# Release preparation timing\n - Version bumps, changelog \
entries, and release-preparation tasks belong at the end of a PR's lifecycle — after feature \
work is complete, after review, and after the default branch has been merged in. Never include \
them in implementation plans, never flag their absence in reviews, and never perform them during \
feature implementation. A dedicated pre-merge step handles them at the correct time; doing them \
earlier causes version conflicts between parallel PRs."
    ));
    let readme = match crate::agent::builtin::readme() {
        Some(readme) => format!("{}; ", readme.display()),
        None => String::new(),
    };
    assert!(text.contains(&format!(
        "about Scramjet itself — its commands, command sets, \
next steps, handoffs, settings, keys or the /autopilot on/off flag): {readme}`{} --help-all` \
(every option, key and built-in command)\n",
        std::env::current_exe().unwrap().display()
    )));
}

#[test]
fn each_directive_is_given_only_where_it_applies_and_none_without_directives() {
    let root = Path::new("/nonexistent/scramjet-rs-directives");
    let mapper = subagent::Definition {
        name: "mach12:structural-mapper".into(),
        description: "Maps.".into(),
        tools: None,
        disallowed: Vec::new(),
        model: None,
        worktree: false,
        prompt: String::new(),
        source: "installed",
        path: PathBuf::from("/sets/mach12/agents/structural-mapper.md"),
        digest: String::new(),
        diagnostics: Vec::new(),
    };
    let given = |tools: &[&str], commands: &Commands, agents: &[subagent::Definition]| {
        agent(
            root,
            tools,
            commands,
            agents,
            &Skills::default(),
            &Loaded::default(),
        )
    };
    let (framing, release) = ("\n# Command framing\n", "\n# Release preparation timing\n");
    let planning = "dispatch `mach12:structural-mapper`";
    let asking = "When you ask through a tool, say it in the question itself.";
    let bare = given(&[], &Commands::default(), &[]);
    for absent in [framing, release, planning, asking] {
        assert!(!bare.contains(absent), "{absent}");
    }
    assert!(bare.contains("\n# Tool results and external content\n"));
    assert!(bare.contains("IMPORTANT: You must NEVER generate or guess URLs"));
    assert!(bare.contains(" - Prefer editing existing files to creating new ones.\n"));
    assert!(bare.contains("not a gate to clear."), "{bare}");
    let commands = Commands::parsed(&[("set:go", "Go.")]);
    let text = given(
        &[question::NAME, subagent::NAME],
        &commands,
        std::slice::from_ref(&mapper),
    );
    for present in [framing, planning, asking] {
        assert!(text.contains(present), "{present}");
    }
    assert!(!text.contains(release));
    // The mapper offered without the subagent tool is not offered.
    assert!(!given(&[], &commands, &[mapper]).contains(planning));

    let loaded = Loaded {
        no_directives: true,
        ..Loaded::default()
    };
    let parts = super::agent(root, &["read"], &commands, &[], &Skills::default(), &loaded);
    let sections: Vec<_> = parts.iter().map(|part| part.section).collect();
    assert_eq!(sections, [Section::Opening, Section::Commands]);
    assert!(!joined(&parts).contains("# Scramjet\n"));
}

#[test]
fn system_md_and_append_system_md_are_found_and_the_options_replace_them() {
    let scratch = std::env::temp_dir().join(format!("sjrs-system-md-{}", std::process::id()));
    let _scratch = super::super::tests::ScratchDir::new(scratch.clone());
    let (root, home) = (scratch.join("project"), scratch.join("agent"));
    let write = |path: &Path, text: &str| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let prompt = SystemPrompt::default();
    let loaded = load(
        &prompt,
        &root,
        Some(&home),
        ClaudeCode::ALL,
        &Hidden::default(),
    );
    assert_eq!(
        (loaded.opening, loaded.appended),
        (None, Vec::<String>::new())
    );
    write(&home.join("SYSTEM.md"), "Global.");
    write(&home.join("APPEND_SYSTEM.md"), "Global after.");
    let loaded = load(
        &prompt,
        &root,
        Some(&home),
        ClaudeCode::ALL,
        &Hidden::default(),
    );
    assert_eq!(loaded.opening.as_deref(), Some("Global."));
    assert_eq!(loaded.appended, ["Global after."]);
    write(&root.join(".scramjet/SYSTEM.md"), "Project.");
    let loaded = load(
        &prompt,
        &root,
        Some(&home),
        ClaudeCode::ALL,
        &Hidden::default(),
    );
    assert_eq!(loaded.opening.as_deref(), Some("Project."));
    assert_eq!(
        loaded.files,
        [
            (root.join(".scramjet/SYSTEM.md"), true),
            (home.join("APPEND_SYSTEM.md"), false)
        ]
    );
    // The options' texts and files win; an empty one leaves the default opening.
    let given = scratch.join("given.md");
    write(&given, "From a file.");
    let prompt = SystemPrompt {
        system: Some("Be terse.".into()),
        append: vec![given.display().to_string(), "Inline.".into()],
        no_context_files: false,
        ..SystemPrompt::default()
    };
    let loaded = load(
        &prompt,
        &root,
        Some(&home),
        ClaudeCode::ALL,
        &Hidden::default(),
    );
    assert_eq!(loaded.opening.as_deref(), Some("Be terse."));
    assert_eq!(loaded.appended, ["From a file.", "Inline."]);
    assert_eq!(loaded.files, [(given, false)]);
    let prompt = SystemPrompt {
        system: Some(String::new()),
        ..SystemPrompt::default()
    };
    assert_eq!(
        load(
            &prompt,
            &root,
            Some(&home),
            ClaudeCode::ALL,
            &Hidden::default()
        )
        .opening,
        None
    );
    // A file that cannot be read is a problem, and left out.
    std::fs::create_dir(root.join(".scramjet/APPEND_SYSTEM.md")).unwrap();
    let loaded = load(
        &SystemPrompt::default(),
        &root,
        Some(&home),
        ClaudeCode::ALL,
        &Hidden::default(),
    );
    assert!(loaded.appended.is_empty());
    let unread = crate::os::join(&root, ".scramjet/APPEND_SYSTEM.md");
    assert_eq!(loaded.problems.len(), 1);
    assert_eq!(
        loaded.problems[0].file,
        Some(ProblemFile::Path(unread.clone()))
    );
    // Linux opens a directory and fails the read; Windows refuses to open it.
    assert!(
        (loaded.problems[0].text).contains(&format!("{}: ", unread.display())),
        "{:?}",
        loaded.problems
    );
}

#[test]
fn the_opening_given_replaces_the_tools_and_guidelines_and_the_appended_texts_follow_it() {
    let scratch = std::env::temp_dir().join(format!("sjrs-opening-{}", std::process::id()));
    let _scratch = super::super::tests::ScratchDir::new(scratch.clone());
    std::fs::write(scratch.join("AGENTS.md"), "Be careful.\n").unwrap();
    let prompt = SystemPrompt {
        system: Some("You review code.".into()),
        append: vec!["First.".into(), "Second.\n".into()],
        no_context_files: false,
        ..SystemPrompt::default()
    };
    let loaded = load(&prompt, &scratch, None, ClaudeCode::ALL, &Hidden::default());
    let tools = super::super::tools::offered(
        &super::super::tools::DEFAULT_TOOLS.map(String::from),
        &[],
        None,
        false,
        false,
    );
    let text = agent(
        &scratch,
        &tools,
        &Commands::default(),
        &[],
        &Skills::default(),
        &loaded,
    );
    let context = format!(
        "You review code.\n\nFirst.\n\nSecond.\n\n# Project Context\n\nProject-specific \
instructions and guidelines:\n\n## {}\n\nBe careful.\n\n# Scramjet\n",
        scratch.join("AGENTS.md").display()
    );
    assert!(text.starts_with(&context), "{text}");
    assert!(!text.contains("Available tools:"));
    let prompt = SystemPrompt {
        append: vec!["After.".into()],
        no_context_files: true,
        ..SystemPrompt::default()
    };
    let loaded = load(&prompt, &scratch, None, ClaudeCode::ALL, &Hidden::default());
    assert!(loaded.context.is_empty());
    let text = agent(
        &scratch,
        &tools,
        &Commands::default(),
        &[],
        &Skills::default(),
        &loaded,
    );
    assert!(
        text.contains(
            "- Show file paths clearly when working with files\n\nAfter.\n\n# Scramjet\n"
        )
    );
    assert!(!text.contains("# Project Context"));
}

#[test]
fn context_files_are_the_agent_directory_s_then_outermost_first_claude_md_before_agents_md_and_rules_last()
 {
    let scratch = std::env::temp_dir().join(format!("sjrs-context-{}", std::process::id()));
    let _scratch = super::super::tests::ScratchDir::new(scratch.clone());
    let (outer, root, home) = (
        scratch.join("a"),
        scratch.join("a/b"),
        scratch.join("agent"),
    );
    for directory in [&root, &home] {
        std::fs::create_dir_all(directory).unwrap();
    }
    let write = |path: PathBuf, text: &str| std::fs::write(path, text).unwrap();
    write(home.join("AGENTS.md"), "Home.");
    write(outer.join("AGENTS.md"), "Outer agents.");
    write(outer.join("CLAUDE.MD"), "Outer claude.");
    write(root.join("CLAUDE.md"), "Same.");
    write(root.join("AGENTS.md"), "Same.");
    write(outer.join("CLAUDE.local.md"), "Outer local.");
    write(root.join("CLAUDE.local.md"), "Same.");
    let rules = root.join(".claude/rules");
    std::fs::create_dir_all(rules.join("sub")).unwrap();
    write(root.join(".claude/CLAUDE.md"), "Dot claude.");
    write(rules.join("b.md"), "Rule b.");
    write(
        rules.join("sub/a.md"),
        "---\ndescription: x\n---\n\nRule a.\n",
    );
    write(
        rules.join("scoped.md"),
        "---\npaths:\n  - \"**/*.rs\"\n---\nScoped.",
    );
    write(
        rules.join("listed.md"),
        "---\npaths: \"src/**\"\n---\nScoped.",
    );
    write(rules.join("broken.md"), "---\npaths: [\n---\nBroken.");
    write(rules.join("notes.txt"), "Not a rule.");
    let found: Vec<(PathBuf, String)> = context_files(
        &root,
        Some(&home),
        true,
        &Hidden::default(),
        &mut Vec::new(),
    )
    .into_iter()
    .filter(|(path, _)| path.starts_with(&scratch))
    .collect();
    // A file system that ignores case (Windows', macOS's by default) finds it as CLAUDE.md.
    let claude = match outer.join("CLAUDE.md").is_file() {
        true => "CLAUDE.md",
        false => "CLAUDE.MD",
    };
    let expected = [
        (home.join("AGENTS.md"), "Home."),
        (outer.join(claude), "Outer claude."),
        (outer.join("AGENTS.md"), "Outer agents."),
        (outer.join("CLAUDE.local.md"), "Outer local."),
        (root.join("CLAUDE.md"), "Same."),
        (root.join(".claude/CLAUDE.md"), "Dot claude."),
        (root.join("CLAUDE.local.md"), "Same."),
        (rules.join("b.md"), "Rule b."),
        (rules.join("broken.md"), "Broken."),
        (rules.join("sub/a.md"), "Rule a."),
    ]
    .map(|(path, text)| (path, text.to_owned()));
    assert_eq!(found, expected);
    // Without Claude Code's instructions, none of its own files, and a CLAUDE.md as it is.
    write(root.join("CLAUDE.md"), "Root. <!-- x -->\n\n@notes.md\n");
    write(root.join("notes.md"), "Imported.");
    let found: Vec<(PathBuf, String)> = context_files(
        &root,
        Some(&home),
        false,
        &Hidden::default(),
        &mut Vec::new(),
    )
    .into_iter()
    .filter(|(path, _)| path.starts_with(&scratch))
    .collect();
    let expected = [
        (home.join("AGENTS.md"), "Home."),
        (outer.join(claude), "Outer claude."),
        (outer.join("AGENTS.md"), "Outer agents."),
        (outer.join("CLAUDE.local.md"), "Outer local."),
        (root.join("CLAUDE.md"), "Root. <!-- x -->\n\n@notes.md\n"),
        (root.join("AGENTS.md"), "Same."),
        (root.join("CLAUDE.local.md"), "Same."),
    ]
    .map(|(path, text)| (path, text.to_owned()));
    assert_eq!(found, expected);
}

#[test]
fn memory_files_lose_their_block_comments_and_import_paths_outside_code() {
    let text = "<!-- For maintainers. -->\n\n# Rules\n\nSee @README and @docs/a\\ b.md#part, \
                    `@not` nor \"@quoted\" nor me@mail.\n\n```\n<!-- kept -->\n@fenced\n```\n\n\
                    <!-- a\nb --> after @tail\n\n- item @./item.md @~/home.md @/abs.md @/ @@x\n\n\
                    Inline <!-- kept --> too. <!-- open";
    let (kept, imports) = claude_markdown(text);
    assert_eq!(
        kept,
        "# Rules\n\nSee @README and @docs/a\\ b.md#part, `@not` nor \"@quoted\" nor me@mail.\n\n\
             ```\n<!-- kept -->\n@fenced\n```\n\n after @tail\n\n- item @./item.md @~/home.md \
             @/abs.md @/ @@x\n\nInline <!-- kept --> too. <!-- open"
    );
    let expected = [
        "README",
        "docs/a b.md",
        "tail",
        "./item.md",
        "~/home.md",
        "/abs.md",
    ];
    assert_eq!(imports, expected);
    assert_eq!(claude_markdown("<!-- only -->\n").0, "");
}

#[test]
fn imports_follow_the_file_importing_them_four_hops_deep_each_once() {
    let scratch = std::env::temp_dir().join(format!("sjrs-imports-{}", std::process::id()));
    let _scratch = super::super::tests::ScratchDir::new(scratch.clone());
    let root = scratch.join("project");
    std::fs::create_dir_all(root.join("docs/deep")).unwrap();
    let write = |path: &str, text: &str| std::fs::write(root.join(path), text).unwrap();
    write(
        "CLAUDE.md",
        "@AGENTS.md\n@docs/one.md @missing.md @logo.png @docs/one.md",
    );
    write("AGENTS.md", "Agents.");
    write("logo.png", "Not text.");
    write("docs/one.md", "One @deep/two.md");
    write("docs/deep/two.md", "Two @../../CLAUDE.md @three");
    write("docs/deep/three", "Three @four.md");
    write("docs/deep/four.md", "Four @five.md");
    write("docs/deep/five.md", "Five, too deep.");
    write("CLAUDE.local.md", "<!-- Only a note. -->\n@docs/one.md");
    let found: Vec<(PathBuf, String)> =
        context_files(&root, None, true, &Hidden::default(), &mut Vec::new())
            .into_iter()
            .filter(|(path, _)| path.starts_with(&scratch))
            .collect();
    let expected = [
        (
            "CLAUDE.md",
            "@AGENTS.md\n@docs/one.md @missing.md @logo.png @docs/one.md",
        ),
        ("AGENTS.md", "Agents."),
        ("docs/one.md", "One @deep/two.md"),
        ("docs/deep/two.md", "Two @../../CLAUDE.md @three"),
        ("docs/deep/three", "Three @four.md"),
        ("docs/deep/four.md", "Four @five.md"),
        ("CLAUDE.local.md", "@docs/one.md"),
    ]
    .map(|(path, text)| (root.join(path), text.to_owned()));
    assert_eq!(found, expected);
}

#[cfg(unix)]
#[test]
fn files_that_lead_into_a_credential_store_are_left_out_and_said() {
    let scratch = std::env::temp_dir().join(format!("sjrs-hidden-md-{}", std::process::id()));
    let _scratch = super::super::tests::ScratchDir::new(scratch.clone());
    let (root, home) = (scratch.join("project"), scratch.join("home"));
    std::fs::create_dir_all(root.join(".scramjet")).unwrap();
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    let key = home.join(".ssh/id_x");
    std::fs::write(&key, "SECRET-key").unwrap();
    std::fs::write(root.join("AGENTS.md"), "Kept.").unwrap();
    let link = |at: &str| std::os::unix::fs::symlink(&key, root.join(at)).unwrap();
    link("CLAUDE.md");
    link(".scramjet/SYSTEM.md");
    let hidden = Hidden::under(&home, Vec::new());
    let loaded = load(
        &SystemPrompt::default(),
        &root,
        None,
        ClaudeCode::ALL,
        &hidden,
    );
    let context: Vec<&str> = (loaded.context.iter())
        .filter(|(path, _)| path.starts_with(&scratch))
        .map(|(_, text)| text.as_str())
        .collect();
    assert_eq!(context, ["Kept."]);
    assert_eq!(loaded.opening, None);
    let said: Vec<String> = (loaded.problems.iter()).map(|p| p.text.clone()).collect();
    let hidden_at = |at: &str| {
        let path = root.join(at);
        format!("{}: hidden, as it holds credentials", path.display())
    };
    assert_eq!(
        said,
        [hidden_at("CLAUDE.md"), hidden_at(".scramjet/SYSTEM.md")]
    );
    // A subagent's instructions leave it out too.
    let context = context_files(&root, None, true, &hidden, &mut Vec::new());
    let text = child(
        &root,
        &["read"],
        "",
        &Skills::in_directory(&scratch),
        &context,
        false,
        None,
    );
    assert!(text.contains("Kept.") && !text.contains("SECRET"), "{text}");
}

#[test]
fn children_that_can_read_are_told_of_the_skills() {
    let scratch = std::env::temp_dir().join(format!("sjrs-child-skills-{}", std::process::id()));
    let _scratch = super::super::tests::ScratchDir::new(scratch.clone());
    let file = crate::os::join(&scratch, "pdf/SKILL.md");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "---\ndescription: PDFs.\n---\nBody").unwrap();
    let skills = Skills::in_directory(&scratch);
    let cwd = Path::new("/nonexistent/scramjet-rs-child");
    let text = child(
        cwd,
        &["read", "bash"],
        "Be brief.",
        &skills,
        &[],
        false,
        None,
    );
    let listed = "Be brief.\n\nThe following skills provide specialized instructions for \
specific tasks.\n";
    assert!(text.contains(listed), "{text}");
    let end = format!(
        "<location>{}</location>\n  </skill>\n</available_skills>\n\nCurrent date: ",
        file.display()
    );
    assert!(text.contains(&end), "{text}");
    assert!(!child(cwd, &["bash"], "", &skills, &[], false, None).contains("<available_skills>"));
}

#[test]
fn a_rule_s_paths_are_read_as_claude_code_reads_them() {
    let read = |frontmatter: &str| globs(frontmatter);
    assert_eq!(read("description: x"), None);
    assert_eq!(read("paths: [\n"), None);
    assert_eq!(read("paths: \"**\""), None);
    assert_eq!(read("paths:\n  - \"**/**\"\n  - \"**\""), None);
    assert_eq!(
        read("paths: \"src/**, *.{ts,tsx}\""),
        Some(vec!["src".into(), "*.ts".into(), "*.tsx".into()])
    );
    assert_eq!(
        read("paths:\n  - \"lib/{a,b}/*.rs\"\n  - docs/**"),
        Some(vec![
            "lib/a/*.rs".into(),
            "lib/b/*.rs".into(),
            "docs".into()
        ])
    );
}

#[test]
fn a_file_worked_on_brings_in_the_rules_it_matches_and_the_claude_md_files_down_to_it() {
    let scratch = std::env::temp_dir().join(format!("sjrs-guidance-{}", std::process::id()));
    let _scratch = super::super::tests::ScratchDir::new(scratch.clone());
    let (outer, root) = (scratch.join("a"), scratch.join("a/b"));
    let (sub, deeper) = (root.join("sub"), root.join("sub/deeper"));
    for directory in [
        outer.join(".claude/rules"),
        root.join(".claude/rules"),
        sub.join(".claude/rules"),
        deeper.clone(),
    ] {
        std::fs::create_dir_all(directory).unwrap();
    }
    let write = |path: PathBuf, text: &str| std::fs::write(path, text).unwrap();
    let scoped = |glob: &str, text: &str| format!("---\npaths: \"{glob}\"\n---\n{text}\n");
    write(root.join("CLAUDE.md"), "Root, in the instructions already.");
    write(
        root.join(".claude/rules/always.md"),
        "In the instructions already.",
    );
    write(
        root.join(".claude/rules/rust.md"),
        &scoped("**/*.rs", "Rust."),
    );
    write(
        root.join(".claude/rules/docs.md"),
        &scoped("docs/**", "Docs."),
    );
    write(
        outer.join(".claude/rules/outer.md"),
        &scoped("b/sub/**", "Outer."),
    );
    write(
        outer.join(".claude/rules/other.md"),
        &scoped("c/**", "Other."),
    );
    write(sub.join("CLAUDE.md"), "Sub <!-- unseen -->.\n");
    write(sub.join("CLAUDE.local.md"), "Sub local.");
    write(sub.join(".claude/rules/sub.md"), "Sub rule.");
    write(
        sub.join(".claude/rules/here.md"),
        &scoped("deeper/*.rs", "Here."),
    );
    write(sub.join(".claude/rules/not.md"), &scoped("/*.rs", "Not."));
    write(deeper.join("AGENTS.md"), "Not Claude Code's.");
    let real = crate::os::canonicalize(&scratch).unwrap();
    let found = |file: &Path| -> Vec<(PathBuf, String)> {
        (guidance(&root, file, &Hidden::default(), &mut Vec::new()).into_iter())
            .filter(|(path, _)| path.starts_with(&scratch) || path.starts_with(&real))
            .map(|(path, text)| (path, text.trim().to_owned()))
            .collect()
    };
    let expected = [
        (sub.join("CLAUDE.md"), "Sub <!-- unseen -->."),
        (sub.join("CLAUDE.local.md"), "Sub local."),
        (sub.join(".claude/rules/sub.md"), "Sub rule."),
        (sub.join(".claude/rules/here.md"), "Here."),
        (outer.join(".claude/rules/outer.md"), "Outer."),
        (root.join(".claude/rules/rust.md"), "Rust."),
    ];
    let expected: Vec<(PathBuf, String)> = (expected.into_iter())
        .map(|(path, text)| (path, text.to_owned()))
        .collect();
    assert_eq!(found(&deeper.join("x.rs")), expected);
    assert_eq!(
        found(&root.join("docs/guide/a.md")),
        [(root.join(".claude/rules/docs.md"), "Docs.".to_owned())]
    );
    assert!(found(&root.join("README.md")).is_empty());
    // Outside the project, an outer directory's rules still match by their own paths, the
    // file and the directories found where they really are (macOS's temporary directory is
    // under a link).
    assert_eq!(
        found(&outer.join("c/x.rs")),
        [(
            crate::os::join(&real, "a/.claude/rules/other.md"),
            "Other.".to_owned()
        )]
    );
}
