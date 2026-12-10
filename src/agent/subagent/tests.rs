use super::*;
#[cfg(unix)]
use crate::agent::{ProblemFile, tests::ScratchDir};

#[cfg(unix)]
fn write(path: &Path, content: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

#[cfg(unix)]
fn agent_file(name: &str, extra: &str) -> String {
    format!("---\nname: {name}\ndescription: {name} agent\n{extra}---\n\nBe {name}.\n")
}

#[test]
fn agent_files_are_read_as_scramjet_reads_them() {
    let path = Path::new("/a/x.md");
    let agent = parse(
        path,
        "\u{feff}---\nname: x\ndescription:  Does x \ntools: read, , ls ,bash\nmodel: m2\n\
disallowedTools: bash\n---\n\nBody\n",
        "user",
    )
    .unwrap();
    assert_eq!(
        (
            agent.name.as_str(),
            agent.description.as_str(),
            agent.prompt.as_str()
        ),
        ("x", "Does x", "Body")
    );
    assert_eq!(
        agent.tools,
        Some(vec!["read".into(), "ls".into(), "bash".into()])
    );
    assert_eq!(agent.model.as_deref(), Some("m2"));
    assert_eq!(agent.disallowed, ["bash"]);
    assert!(agent.diagnostics.is_empty());
    let odd = parse(
        path,
        "---\nname: x\ndescription: d\ntools: [read, 2]\nmodel: 3\ndisallowedTools: 1\n---\n",
        "user",
    )
    .unwrap();
    assert_eq!((odd.tools, odd.model), (None, None));
    assert!(odd.disallowed.is_empty());
    let claude = parse(
        path,
        "---\nname: x\ndescription: d\ntools: Read, Grep, Glob, LS, Bash, WebFetch\n\
disallowedTools: Write, MultiEdit\n---\n",
        "user",
    )
    .unwrap();
    let tools = ["read", "grep", "find", "ls", "bash", "WebFetch"];
    assert_eq!(claude.tools, Some(tools.map(str::to_owned).to_vec()));
    assert_eq!(claude.disallowed, ["write", "edit"]);
    let listed = parse(
        path,
        "---\nname: x\ndescription: d\ntools: [Read, \" Bash \"]\nmodel: Inherit\n\
disallowedTools: [Write]\n---\n",
        "user",
    )
    .unwrap();
    assert_eq!(listed.tools, Some(vec!["read".into(), "bash".into()]));
    assert_eq!(
        (listed.disallowed, listed.model),
        (vec!["write".into()], None)
    );
    let all = parse(
        path,
        "---\nname: x\ndescription: d\ntools: \"*\"\n---\n",
        "user",
    );
    assert_eq!(all.unwrap().tools, None);
    assert_eq!(
        odd.diagnostics,
        [
            "/a/x.md: ignoring non-string tools frontmatter",
            "/a/x.md: ignoring non-string disallowedTools frontmatter",
            "/a/x.md: ignoring non-string model frontmatter"
        ]
    );
    for content in [
        "---\nname: x\n---\nBody",
        "no frontmatter",
        "---\nname: x\ndescription: \" \"\n---\n",
    ] {
        assert_eq!(
            parse(path, content, "user").unwrap_err(),
            "/a/x.md: frontmatter must include string name and description"
        );
    }
    let error = parse(path, "---\nname: x\n[\n---\n", "user").unwrap_err();
    assert!(
        error.starts_with("/a/x.md: invalid YAML frontmatter ("),
        "{error}"
    );
}

#[cfg(unix)]
#[test]
fn discovery_follows_the_scope_and_command_sets_replace_loose_agents() {
    let base = std::env::temp_dir().join(format!("scramjet-subagents-{}", std::process::id()));
    let _scratch = ScratchDir::new(base.clone());
    let (user, global, root) = (base.join("user"), base.join("sets"), base.join("project"));
    let installed = base.join("installed/mach12");
    write(&user.join("a.md"), &agent_file("a", ""));
    write(
        &user.join("shared.md"),
        &agent_file("shared", "tools: read\n"),
    );
    write(&user.join("mach12:kept.md"), &agent_file("mach12:kept", ""));
    write(&user.join("mach10:old.md"), &agent_file("mach10:old", ""));
    write(&user.join("renamed.md"), &agent_file("x:renamed", ""));
    write(&user.join("notes.txt"), "not an agent");
    write(&user.join("bad.md"), "---\nname: bad\n---\n");
    std::os::unix::fs::symlink(base.join("missing.md"), user.join("gone.md")).unwrap();
    std::os::unix::fs::symlink(base.join("missing.md"), user.join("mach12:gone.md")).unwrap();
    std::os::unix::fs::symlink(user.join("a.md"), user.join("mach12:linked.md")).unwrap();
    write(
        &root.join(".scramjet/agents/shared.md"),
        &agent_file("shared", "tools: ls\n"),
    );
    write(&root.join(".scramjet/agents/b.md"), &agent_file("b", ""));
    write(
        &installed.join("agents/mach12:reviewer.md"),
        &agent_file("mach12:reviewer", ""),
    );
    // A link to the set's own file is the set's agent: it is left out without a warning.
    std::os::unix::fs::symlink(
        installed.join("agents/mach12:reviewer.md"),
        user.join("mach12:reviewer.md"),
    )
    .unwrap();
    write(&global.join("x/agents/x:c.md"), &agent_file("x:c", ""));
    write(&global.join("x/agents/y:d.md"), &agent_file("y:d", ""));
    write(&global.join("x/agents/x:e.md"), &agent_file("e", ""));
    write(
        &root.join(".scramjet/z/agents/z:a.md"),
        &agent_file("z:a", ""),
    );
    let sets = Sets::find(
        &[installed.clone(), global.join("x")],
        &root.join(".scramjet"),
    );
    let users = [user.clone()];
    let sources = Sources {
        user: &users,
        sets: &sets,
        claude: crate::agent::ClaudeCode::ALL,
    };
    let cwd = root.join("src/deep");
    std::fs::create_dir_all(&cwd).unwrap();
    let found = |scope| {
        let discovery = discover(&sources, &cwd, scope);
        let agents: Vec<String> = discovery
            .agents
            .iter()
            .map(|agent| format!("{} {}", agent.name, agent.source))
            .collect();
        (agents, discovery.diagnostics)
    };
    let texts = |problems: Vec<Problem>| -> Vec<String> {
        problems.into_iter().map(|problem| problem.text).collect()
    };
    let (user_scope, diagnostics) = found(Scope::User);
    // Each is about its file, the broken link's too, which `/settings` offers to remove.
    let gone = Some(ProblemFile::Path(user.join("mach12:gone.md")));
    assert!(diagnostics.iter().any(|problem| problem.file == gone));
    assert!(diagnostics.iter().all(|problem| problem.file.is_some()));
    let diagnostics = texts(diagnostics);
    assert_eq!(
        user_scope,
        [
            "a user",
            "mach10:old user",
            "shared user",
            "mach12:reviewer installed",
            "x:c installed",
            "x:e installed",
            "z:a project"
        ]
    );
    let shown = |path: PathBuf| path.display().to_string();
    let claimed = |file: &str, set: &str, origin: &str, directory: PathBuf| {
        format!(
            "skipping user agent {}: names starting with \"{set}:\" belong to the {origin} \
command set {}",
            shown(user.join(file)),
            shown(directory)
        )
    };
    let broken = format!(
        "skipping user agent {} (a broken link to {}): names starting with \"mach12:\" belong \
to the installed command set {}",
        shown(user.join("mach12:gone.md")),
        shown(base.join("missing.md")),
        shown(installed.clone())
    );
    assert_eq!(
        diagnostics,
        [
            format!(
                "{}: frontmatter must include string name and description",
                shown(user.join("bad.md"))
            ),
            format!(
                "{}: failed to read agent file (No such file or directory (os error 2))",
                shown(user.join("gone.md"))
            ),
            broken,
            claimed("mach12:kept.md", "mach12", "installed", installed.clone()),
            format!(
                "skipping user agent {} (a link to {}): names starting with \"mach12:\" \
belong to the installed command set {}",
                shown(user.join("mach12:linked.md")),
                shown(user.join("a.md")),
                shown(installed.clone())
            ),
            claimed("renamed.md", "x", "installed", global.join("x")),
            format!(
                "skipping agent {}: y:d.md: filename must not name another set than \"x\"",
                shown(global.join("x/agents/y:d.md"))
            ),
        ]
    );
    assert_eq!(
        found(Scope::Project).0,
        [
            "b project",
            "shared project",
            "mach12:reviewer installed",
            "x:c installed",
            "x:e installed",
            "z:a project"
        ]
    );
    let (both, _) = found(Scope::Both);
    assert_eq!(
        both,
        [
            "a user",
            "mach10:old user",
            "shared project",
            "b project",
            "mach12:reviewer installed",
            "x:c installed",
            "x:e installed",
            "z:a project"
        ]
    );
    // As Scramjet's, the catalog lists the command sets' agents only.
    let agents = registered(&sets, &mut Vec::new());
    assert_eq!(
        catalog(&agents),
        "# Available subagents\n\nThe following agents can be dispatched via the `subagent` \
tool:\n\n- mach12:reviewer: mach12:reviewer agent\n- x:c: x:c agent\n- x:e: e agent\n- z:a: z:a agent"
    );
    assert_eq!(catalog(&[]), "");
}

#[cfg(unix)]
#[test]
fn claude_codes_agents_are_found_from_the_git_root_down_and_the_users() {
    let base = std::env::temp_dir().join(format!("scramjet-claude-agents-{}", std::process::id()));
    let _scratch = ScratchDir::new(base.clone());
    let claude = base.join("home/.claude/agents");
    let ours = base.join("config/agents");
    let (outside, root) = (base.join("work"), base.join("work/repo"));
    let cwd = root.join("apps/api");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(&cwd).unwrap();
    let claude_file = |name: &str, extra: &str| {
        format!("---\nname: {name}\ndescription: {name} one\\ntwo\n{extra}---\nBe {name}.\n")
    };
    write(&claude.join("mine.md"), &claude_file("mine", ""));
    write(
        &claude.join("both.md"),
        &claude_file("both", "model: haiku\n"),
    );
    write(&ours.join("both.md"), &agent_file("both", ""));
    write(
        &outside.join(".claude/agents/above.md"),
        &claude_file("above", ""),
    );
    write(
        &root.join(".claude/agents/team/review.md"),
        &claude_file("reviewer", "tools: [Read, Grep, Glob]\nmodel: inherit\n"),
    );
    write(
        &root.join(".claude/agents/.hidden.md"),
        &claude_file("hidden", ""),
    );
    write(
        &root.join(".claude/agents/near.md"),
        &claude_file("near", "tools: Read\n"),
    );
    write(
        &cwd.join(".claude/agents/near.md"),
        &claude_file("near", "tools: Bash\n"),
    );
    write(&root.join(".claude/agents/bad.md"), &claude_file("a:b", ""));
    write(&root.join(".claude/agents/dash.md"), &claude_file("-x", ""));
    write(&root.join(".claude/agents/notes.txt"), "not an agent");
    write(
        &root.join(".scramjet/agents/near.md"),
        &agent_file("near", ""),
    );
    let users = [claude.clone(), ours.clone()];
    let sets = Sets::find(&[], &root.join(".scramjet"));
    let sources = Sources {
        user: &users,
        sets: &sets,
        claude: crate::agent::ClaudeCode::ALL,
    };
    let discovery = discover(&sources, &cwd, Scope::Both);
    let found: Vec<String> = (discovery.agents.iter())
        .map(|agent| format!("{} {} {}", agent.name, agent.source, agent.path.display()))
        .collect();
    let path = |path: PathBuf| path.display().to_string();
    // Without Claude Code's agents, only Scramjet's.
    let without = Sources {
        claude: crate::agent::ClaudeCode::default(),
        ..sources
    };
    let names: Vec<String> = (discover(&without, &cwd, Scope::Both).agents.into_iter())
        .map(|agent| format!("{} {}", agent.name, agent.path.display()))
        .collect();
    assert_eq!(
        names,
        [
            format!("both {}", path(ours.join("both.md"))),
            format!("near {}", path(root.join(".scramjet/agents/near.md"))),
        ]
    );
    assert_eq!(
        found,
        [
            format!("claude:both user {}", path(claude.join("both.md"))),
            format!("claude:mine user {}", path(claude.join("mine.md"))),
            format!("both user {}", path(ours.join("both.md"))),
            format!(
                "claude:hidden project {}",
                path(root.join(".claude/agents/.hidden.md"))
            ),
            format!(
                "claude:near project {}",
                path(cwd.join(".claude/agents/near.md"))
            ),
            format!(
                "claude:reviewer project {}",
                path(root.join(".claude/agents/team/review.md"))
            ),
            format!(
                "near project {}",
                path(root.join(".scramjet/agents/near.md"))
            ),
        ]
    );
    let reviewer = &discovery.agents[5];
    assert_eq!(reviewer.description, "reviewer one\ntwo");
    assert_eq!(
        reviewer.tools,
        Some(vec!["read".into(), "grep".into(), "find".into()])
    );
    assert_eq!(reviewer.model, None);
    let problems: Vec<&str> = (discovery.diagnostics.iter())
        .map(|problem| problem.text.as_str())
        .collect();
    let bad = path(root.join(".claude/agents/bad.md"));
    let dash = path(root.join(".claude/agents/dash.md"));
    assert_eq!(
        problems,
        [
            format!(
                "skipping project agent {bad}: its name \"a:b\" must not start with \"-\" or hold \":\""
            ),
            format!(
                "skipping project agent {dash}: its name \"-x\" must not start with \"-\" or hold \":\""
            ),
        ]
    );
    // The nearest `.claude/agents` wins, beside Scramjet's agent of that name.
    let near = discover(&sources, &cwd, Scope::Project).agents;
    let near = near
        .iter()
        .find(|agent| agent.name == "claude:near")
        .unwrap();
    assert_eq!(near.tools, Some(vec!["bash".into()]));
    let user = discover(&sources, &cwd, Scope::User).agents;
    assert_eq!(
        user.iter()
            .map(|agent| agent.name.as_str())
            .collect::<Vec<_>>(),
        ["claude:both", "claude:mine", "both"]
    );
}

#[test]
fn a_child_asks_for_its_effort_at_most_at_the_parents() {
    let cases = [
        (Some("high"), Some("low"), Some("low")),
        (Some("minimal"), Some("high"), Some("minimal")),
        (Some("off"), Some("high"), Some("none")),
        (Some("max"), Some("none"), Some("none")),
        (None, Some("medium"), Some("medium")),
        (Some("xhigh"), None, Some("xhigh")),
        (None, None, None),
    ];
    for (requested, parent, expected) in cases {
        assert_eq!(
            child_effort(requested, parent).as_deref(),
            expected,
            "{requested:?} {parent:?}"
        );
    }
}

/// An agent listing `tools`, if any, but `disallowed`, with a diagnostic.
fn agent(tools: Option<&str>, disallowed: &str) -> Definition {
    Definition {
        name: "x".into(),
        description: "d".into(),
        tools: tools.map(|list| list.split(", ").map(str::to_owned).collect()),
        disallowed: (disallowed.split(", ").filter(|tool| !tool.is_empty()))
            .map(str::to_owned)
            .collect(),
        model: None,
        worktree: false,
        prompt: String::new(),
        source: "user",
        path: PathBuf::from("/x.md"),
        digest: String::new(),
        diagnostics: vec!["noted".into()],
    }
}

#[test]
#[cfg_attr(windows, ignore = "Windows' shells differ: children_on_windows_…")]
fn children_get_only_the_read_only_tools_they_list() {
    let sandbox = Ok(());
    let read_only = Err("subagents run read-only here (sandbox.subagents.mode)".to_owned());
    let all = tools::DEFAULT_TOOLS.map(str::to_owned);
    // A file listing none takes the parent's read-only tools, without a word of the others.
    let (tools, warnings) = child_tools(&agent(None, ""), &all, &sandbox, &read_only);
    assert_eq!(tools, ["read", "bash", "grep", "find", "ls"]);
    assert_eq!(warnings, ["noted"]);
    let narrowed = ["read", "edit", "grep"].map(str::to_owned);
    let (tools, _) = child_tools(&agent(None, ""), &narrowed, &sandbox, &read_only);
    assert_eq!(tools, ["read", "grep"]);
    let (tools, warnings) = child_tools(&agent(None, "bash, grep"), &all, &sandbox, &read_only);
    assert_eq!(
        (tools, warnings),
        (vec!["read", "find", "ls"], vec!["noted".into()])
    );
    let (tools, warnings) = child_tools(
        &agent(Some("read, grep, find, ls, bash, read, web, write"), "find"),
        &narrowed,
        &sandbox,
        &read_only,
    );
    assert_eq!(tools, ["read", "grep", "ls", "bash"]);
    assert_eq!(
        warnings,
        [
            "noted",
            "write: left out, as subagents run read-only here (sandbox.subagents.mode)",
            "web: not available to subagents here"
        ]
    );
    // Where children may write, an agent listing write or edit has them; one listing none
    // still has the read-only tools alone.
    let writes = Ok(sandbox::Sandbox {
        mode: sandbox::SandboxMode::WorkspaceWrite,
        network: false,
        writable: Vec::new(),
    });
    let listed = agent(Some("read, edit, write, edit, bash"), "");
    let (tools, warnings) = child_tools(&listed, &all, &sandbox, &writes);
    assert_eq!(
        (tools, warnings),
        (vec!["read", "edit", "write", "bash"], vec!["noted".into()])
    );
    let (tools, _) = child_tools(&agent(None, ""), &all, &sandbox, &writes);
    assert_eq!(tools, ["read", "bash", "grep", "find", "ls"]);
    let (tools, _) = child_tools(
        &agent(Some("read, write"), "write"),
        &all,
        &sandbox,
        &writes,
    );
    assert_eq!(tools, ["read"]);
    let missing = Err("no bwrap".to_owned());
    let (tools, warnings) = child_tools(
        &agent(Some("read, grep, ls, bash"), ""),
        &all,
        &missing,
        &read_only,
    );
    assert_eq!(tools, ["read", "grep", "ls"]);
    assert_eq!(
        warnings,
        [
            "noted",
            "bash: left out, as the read-only sandbox is unavailable (no bwrap)"
        ]
    );
}

#[test]
#[cfg(windows)]
fn children_on_windows_get_its_shells_with_powershell_for_a_bash_not_found() {
    let shell = match tools::found("bash") {
        true => "bash",
        false => "powershell",
    };
    let none = Err(WINDOWS.to_owned());
    let (tools, warnings) = child_tools(&agent(Some("read, bash, cmd"), ""), &[], &Ok(()), &none);
    assert_eq!(
        (tools, warnings),
        (vec!["read", shell, "cmd"], vec!["noted".into()])
    );
    let missing = Err("x".to_owned());
    let listed = agent(Some("read, powershell, cmd"), "");
    let (tools, warnings) = child_tools(&listed, &[], &missing, &none);
    assert_eq!(tools, ["read"]);
    assert_eq!(
        warnings,
        [
            "noted",
            "powershell, cmd: left out, as the read-only sandbox is unavailable (x)"
        ]
    );
    let described = tools::child_definitions(&["bash", "powershell", "cmd"], false, &[]);
    for tool in described.as_array().unwrap() {
        let description = tool["description"].as_str().unwrap();
        assert!(description.contains(tools::LOW_INTEGRITY), "{description}");
    }
}

#[test]
fn the_call_line_names_the_agents_and_their_tasks() {
    assert_eq!(
        summary(&json!({"agent":"r","task":"Review\nall of it","effort":"low"})),
        "r [Effort:low]\nReview …"
    );
    assert_eq!(
        summary(
            &json!({"tasks":[{"agent":"a","task":"one"},{"agent":"b","task":"two"}],"agentScope":"both"})
        ),
        "parallel (2 tasks) [both]\na one\nb two"
    );
    assert_eq!(
        summary(
            &json!({"chain":[{"agent":"a","task":"one"},{"agent":"b","task":"use {previous}"}]})
        ),
        "chain (2 steps)\n1. a one\n2. b use"
    );
    assert_eq!(summary(&json!({})), "...\n...");
    assert_eq!(
        summary(&json!({"agent":"r","task":"go","agentScope":"user"})),
        "r [user]\ngo"
    );
}

#[test]
fn a_childs_call_that_does_not_parse_leaves_the_others_their_own_numbers() {
    let call = |id: &str, arguments: &str| json!({"type":"function_call","call_id":id,"name":"ls","arguments":arguments});
    let calls = vec![call("a", "{\"path\":"), call("b", "{}"), call("c", "{}")];
    // One call announced in an earlier reply.
    let mut announced = 1;
    let numbers = call_numbers(&calls, &mut announced);
    assert_eq!(numbers, [None, Some(1), Some(2)]);
    assert_eq!(announced, 3);
    let run: batch::Run =
        std::sync::Arc::new(|call: &Call, ui: &mut dyn AgentUi, _: &AtomicBool| {
            ui.tool_running(std::time::Instant::now());
            ui.tool_result(call.name, "", None, false);
            (Output::failure(String::new()), Usage::default())
        });
    let mut events = Vec::new();
    let mut report = |event: Event| match event {
        Event::Item(ChildItem::Call { .. }) => events.push("call".to_owned()),
        Event::Running(nth) => events.push(format!("running {nth}")),
        Event::Ran(nth, _) => events.push(format!("ran {nth}")),
        _ => {}
    };
    let mut shown = ChildUi {
        report: &mut report,
        numbers,
        of: None,
    };
    let mut batch = Batch::start(calls, Path::new("/"), run, true, true);
    let Waited::Ended(ended) = batch.wait(&mut shown, &AtomicBool::new(false)) else {
        panic!("paused");
    };
    assert_eq!(ended.len(), 3);
    drop(shown);
    events.sort();
    assert_eq!(
        events,
        ["call", "call", "ran 1", "ran 2", "running 1", "running 2"]
    );
}

#[test]
fn a_childs_threshold_on_a_local_runtime_counts_the_request_as_the_agent_does() {
    // The runtime reported only what it kept of a request that passed its window.
    let input = vec![json!({"role":"user","content":"word ".repeat(4_000)})];
    let request = json!({"input": input});
    let settings = crate::agent::Compacting {
        automatic: true,
        reserve: 200,
        keep_recent: 50,
        branch_reserve: 200,
    };
    let full = |runtime| {
        let info = ModelInfo {
            window: Some(2_000),
            runtime,
            ..ModelInfo::guess("m")
        };
        let compacting = ChildCompaction {
            files: compaction::FileLists::default(),
            summarizing: compaction::Summarizing {
                info: &info,
                max_output_tokens: None,
                cache_key: String::new(),
                effort: None,
            },
            context: Some((1_000, input.len())),
            failed: false,
            model: "test/m",
        };
        compacting.full(&request, &input, settings)
    };
    assert!(!full(None));
    assert!(full(Some(crate::agent::local::Runtime::Ollama)));
}
