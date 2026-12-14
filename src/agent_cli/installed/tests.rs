use super::*;
use scramjet::agent::{Commands, Sets, Skills};
use std::{fs, path::PathBuf};

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn only_problems_in_a_claude_code_plugins_files_are_the_plugins() {
    let set = |name: &str, origin| Set {
        name: name.into(),
        directory: PathBuf::from("/cache").join(name),
        origin,
        skills: None,
        data: None,
    };
    let sets = [
        set("toolkit", Origin::ClaudeCode),
        set("mine", Origin::Installed),
    ];
    let at = |path: &str| Problem::in_file("skipping", Path::new(path));
    assert!(in_plugin(&at("/cache/toolkit/agents/a.md"), &sets));
    assert!(!in_plugin(&at("/cache/mine/agents/a.md"), &sets));
    assert!(!in_plugin(&at("/cache/toolkit-2/agents/a.md"), &sets));
    assert!(!in_plugin(
        &at("/home/.claude/plugins/installed_plugins.json"),
        &sets
    ));
    assert!(!in_plugin(&Problem::new("skipping"), &sets));
    assert!(!in_plugin(&Problem::in_settings("skipping"), &sets));
}

#[test]
fn lists_what_is_loaded_with_its_source_under_headings_problems_first() {
    let base = std::env::temp_dir().join(format!("scramjet-installed-{}", std::process::id()));
    let _scratch = Scratch(base.clone());
    let set = scramjet::os::join(&base, "sets/demo");
    write(
        &scramjet::os::join(&set, "commands/greet.md"),
        "---\ndescription: Greet someone\n---\nHi $ARGUMENTS\n",
    );
    write(
        &scramjet::os::join(&set, "commands/inner.md"),
        "---\ndescription: Help\nuser-invocable: false\n---\nHelp\n",
    );
    write(&scramjet::os::join(&set, "agents/helper.md"), "");
    let root = base.join("project");
    write(
        &scramjet::os::join(&root, ".scramjet/skills/pdf/SKILL.md"),
        "---\nname: pdf\ndescription: Fills PDF forms.\n---\nUse ./fill.sh\n",
    );
    let settings = scramjet::os::join(&base, "config/settings.json");
    write(&settings, "{}");
    let sets = Sets::find(std::slice::from_ref(&set), &root.join(".scramjet"));
    let commands = Commands::discover(&sets);
    let skills = Skills::discover(&[], sets.list(), &Default::default(), &root, true);
    let agent = |name: &str, path: PathBuf, source| AgentFile {
        name: name.to_owned(),
        description: format!("Does {name}."),
        path,
        source,
        tools: None,
        disallowed: Vec::new(),
        model: None,
        worktree: false,
    };
    let found = Installed {
        sets: sets.list().to_vec(),
        agents: vec![
            AgentFile {
                tools: Some(vec!["read".into(), "grep".into(), "bash".into()]),
                disallowed: vec!["bash".into()],
                model: Some("haiku".into()),
                worktree: true,
                ..agent(
                    "mine",
                    scramjet::os::join(&base, "user/mine.md"),
                    AgentSource::User,
                )
            },
            agent(
                "demo:helper",
                scramjet::os::join(&set, "agents/helper.md"),
                AgentSource::Set("demo".into()),
            ),
        ],
        context_files: vec![root.join("AGENTS.md")],
        prompt_files: vec![
            (scramjet::os::join(&root, ".scramjet/SYSTEM.md"), true),
            (base.join("more.md"), false),
        ],
        autonomy: (
            scramjet::os::join(&root, ".scramjet/autonomy.yaml"),
            Some(scramjet::os::join(&base, "config/autonomy.yaml")),
        ),
        problems: Vec::new(),
    };
    let problems = [
        Problem::in_settings("settings: x: wrong"),
        Problem::new("skills: y"),
    ];
    let loaded = Loaded {
        installed: &found,
        commands: commands.list(),
        skills: skills.list(),
        settings: Some(&settings),
        problems: &problems,
        hooks: Vec::new(),
        hook_warnings: &[],
        site: &[],
    };
    let shown = |path: &Path| scramjet::os::tilde(path);
    let list = listing(&loaded);
    let project_file = shown(&scramjet::os::join(&root, ".scramjet/autonomy.yaml"));
    let width = project_file.len();
    assert_eq!(
        list.rows,
        [
            "Needs attention".to_owned(),
            "  settings: x: wrong".into(),
            "  skills: y".into(),
            "Command sets".into(),
            format!("  demo  installed  {}", shown(&set)),
            "Commands".into(),
            "  /demo:greet  Greet someone".into(),
            "  /demo:inner  Help".into(),
            "Agents".into(),
            "  mine         user".into(),
            "  demo:helper  demo".into(),
            "Skills".into(),
            format!(
                "  pdf  {}",
                shown(&scramjet::os::join(&root, ".scramjet/skills/pdf/SKILL.md"))
            ),
            "System prompt".into(),
            format!(
                "  {}  replaces the opening",
                shown(&scramjet::os::join(&root, ".scramjet/SYSTEM.md"))
            ),
            format!(
                "  {:w$}  after the opening",
                shown(&base.join("more.md")),
                w = shown(&scramjet::os::join(&root, ".scramjet/SYSTEM.md")).len()
            ),
            "Context files".into(),
            format!("  {}", shown(&root.join("AGENTS.md"))),
            "Settings files".into(),
            format!("  {:width$}  settings", shown(&settings)),
            format!(
                "  {:width$}  keys",
                shown(&scramjet::os::join(&base, "config/keybindings.json"))
            ),
            format!(
                "  {:width$}  next steps and publishing, all projects",
                shown(&scramjet::os::join(&base, "config/autonomy.yaml"))
            ),
            format!("  {project_file}  next steps, this project"),
        ]
    );
    let headings: Vec<usize> = (0..list.rows.len())
        .filter(|&at| list.headings[at])
        .collect();
    assert_eq!(headings, [0, 3, 5, 8, 11, 13, 16, 18]);
    assert_eq!(list.notes.len(), list.rows.len());
    assert_eq!(list.files.len(), list.rows.len());
    // Enter opens the files of problems, commands, agents, skills, system prompt, context
    // and settings files that exist; not those of headings, problems without one, sets or files not
    // written yet.
    let files: Vec<(usize, &Path)> = (list.files.iter().enumerate())
        .filter_map(|(at, file)| Some((at, file.as_deref()?)))
        .collect();
    assert_eq!(
        files,
        [
            (1, settings.as_path()),
            (6, &scramjet::os::join(&set, "commands/greet.md")),
            (7, &scramjet::os::join(&set, "commands/inner.md")),
            (9, &scramjet::os::join(&base, "user/mine.md")),
            (10, &scramjet::os::join(&set, "agents/helper.md")),
            (
                12,
                &scramjet::os::join(&root, ".scramjet/skills/pdf/SKILL.md")
            ),
            (14, &scramjet::os::join(&root, ".scramjet/SYSTEM.md")),
            (15, &base.join("more.md")),
            (17, &root.join("AGENTS.md")),
            (19, &settings),
        ]
    );
    assert_eq!(
        list.notes[9..11],
        [
            format!(
                "{}\nIn your agent directory. Does mine.\nTools: read, grep. Model: haiku. \
                     Each task runs in a git worktree of its own.",
                shown(&scramjet::os::join(&base, "user/mine.md"))
            ),
            format!(
                "{}\nFrom the command set demo. Does demo:helper.\nTools: the main agent's \
                     read-only ones. Model: the main agent's.",
                shown(&scramjet::os::join(&set, "agents/helper.md"))
            ),
        ]
    );
    assert!(list.notes[15].ends_with(
        "\nIn the instructions after their opening, as \
            --append-system-prompt does; /reload reads it again."
    ));
    // After an edit, the list comes back on the row Enter was pressed on, not the
    // problem's row of the same file.
    let rows = [19, 1, 11, 3].map(|near| list.row_of(&settings, near));
    assert_eq!(rows, [Some(19), Some(1), Some(19), Some(1)]);
    assert_eq!(list.row_of(&base.join("gone.md"), 4), None);
    let opens = format!("settings: x: wrong\nEnter opens {}.", shown(&settings));
    assert_eq!((&list.notes[1], &list.notes[2][..]), (&opens, "skills: y"));
    assert_eq!(
        list.notes[4],
        format!(
            "{}\n2 commands, 1 agent. Installed by reference, listed in {} (commandSets); \
                 `scramjet remove demo` takes it out.",
            shown(&set),
            shown(&settings)
        )
    );
    assert_eq!(
        list.notes[7],
        format!(
            "{}\nRun by other commands, so not in the / list; typed in full, it runs.\nHelp",
            shown(&scramjet::os::join(&set, "commands/inner.md"))
        )
    );
    assert!(
        list.notes[12].ends_with("\nOffered to the model; /skill:pdf runs it. Fills PDF forms.")
    );
    // The settings file is there; the autonomy.yaml files are not yet.
    assert!(list.notes[19].ends_with("saved as you change them."));
    assert!(
        list.notes[20].ends_with(
            "those /hotkeys changes. Not there yet: changing a key in /hotkeys writes it."
        )
    );
    assert!(list.notes[21].ends_with(
        " Not there yet: changing a next step or publishing for all projects writes it."
    ));
    assert!(
        list.notes[22]
            .ends_with(" Not there yet: changing a next step for this project writes it.")
    );
    assert_eq!(
        summary(&loaded),
        "2 problems · 1 command set, 2 commands, 2 agents, 1 skill"
    );
    let nothing = Installed {
        sets: Vec::new(),
        agents: Vec::new(),
        context_files: Vec::new(),
        prompt_files: Vec::new(),
        autonomy: (scramjet::os::join(&root, ".scramjet/autonomy.yaml"), None),
        problems: Vec::new(),
    };
    let empty = Loaded {
        installed: &nothing,
        commands: &[],
        skills: &[],
        settings: None,
        problems: &[],
        hooks: Vec::new(),
        hook_warnings: &[],
        site: &[],
    };
    assert_eq!(summary(&empty), "no command sets, agents or skills");
    assert_eq!(listing(&empty).rows.len(), 2);
}

#[test]
fn project_agents_say_whether_the_approval_covers_them_and_offer_to_forget_it() {
    let directory = scramjet::os::join(Path::new(""), "/repo/.scramjet/agents");
    let shown = |name: &str| directory.join(name).display().to_string();
    let agent = |name: &str, approval| AgentFile {
        name: name.to_owned(),
        description: format!("Does {name}."),
        path: directory.join(format!("{name}.md")),
        source: AgentSource::Project(approval),
        tools: None,
        disallowed: vec!["bash".into()],
        model: None,
        worktree: false,
    };
    let found = Installed {
        sets: Vec::new(),
        agents: vec![
            agent("kept", ProjectApproval::Approved),
            agent("edited", ProjectApproval::Changed),
            agent("added", ProjectApproval::NotApproved),
        ],
        context_files: Vec::new(),
        prompt_files: Vec::new(),
        autonomy: (PathBuf::from("/repo/.scramjet/autonomy.yaml"), None),
        problems: Vec::new(),
    };
    let loaded = Loaded {
        installed: &found,
        commands: &[],
        skills: &[],
        settings: None,
        problems: &[],
        hooks: Vec::new(),
        hook_warnings: &[],
        site: &[],
    };
    let list = listing(&loaded);
    assert_eq!(
        list.rows[..4],
        [
            "Agents",
            "  kept    project  approved",
            "  edited  project  changed since approved",
            "  added   project  not approved",
        ]
    );
    assert_eq!(list.approved, [false, true, true, false, false, false]);
    assert_eq!(
        list.notes[1..4],
        [
            format!(
                "{}\nIn this project's .scramjet/agents. You approved running this \
                     project's agents with this file as it is; Enter opens it or forgets the \
                     approval. Does kept.\nTools: the main agent's read-only ones but bash. Model: the main agent's.",
                shown("kept.md")
            ),
            format!(
                "{}\nIn this project's .scramjet/agents, changed since you approved running \
                     this project's agents: a subagent call naming one asks again. Enter opens it \
                     or forgets the approval. Does edited.\nTools: the main agent's read-only ones but bash. Model: the main agent's.",
                shown("edited.md")
            ),
            format!(
                "{}\nIn this project's .scramjet/agents, not approved: a subagent call naming \
                     one of this project's agents asks before it runs. Does added.\nTools: the main agent's read-only ones but bash. Model: the main agent's.",
                shown("added.md")
            ),
        ]
    );
}

#[test]
#[cfg(unix)]
fn a_problem_opens_its_file_or_offers_to_remove_a_link_that_leads_nowhere() {
    let base = std::env::temp_dir().join(format!("scramjet-problems-{}", std::process::id()));
    let _scratch = Scratch(base.clone());
    let (file, link, gone) = (base.join("a.md"), base.join("b.md"), base.join("gone.md"));
    write(&file, "x");
    std::os::unix::fs::symlink(&gone, &link).unwrap();
    let working = base.join("c.md");
    std::os::unix::fs::symlink(&file, &working).unwrap();
    assert_eq!(broken_link(&link), Some(gone.clone()));
    for not_broken in [&file, &working, &gone] {
        assert_eq!(broken_link(not_broken), None, "{not_broken:?}");
    }
    let problems = [
        Problem::in_file("agents: a", &file),
        Problem::in_file("agents: b", &link),
        Problem::in_file("agents: gone", &gone),
        Problem::in_settings("skills: listed"),
        Problem::new("scramjet: directory"),
    ];
    let found = Installed {
        sets: Vec::new(),
        agents: Vec::new(),
        context_files: Vec::new(),
        prompt_files: Vec::new(),
        autonomy: (base.join(".scramjet/autonomy.yaml"), None),
        problems: Vec::new(),
    };
    let loaded = Loaded {
        installed: &found,
        commands: &[],
        skills: &[],
        settings: None,
        problems: &problems,
        hooks: Vec::new(),
        hook_warnings: &[],
        site: &[],
    };
    let list = listing(&loaded);
    let shown = |path: &Path| path.display().to_string();
    assert_eq!(
        (&list.files[1..6], &list.notes[1..6]),
        (
            &[Some(file.clone()), Some(link.clone()), None, None, None][..],
            &[
                format!("agents: a\nEnter opens {}.", shown(&file)),
                "agents: b\nA link that leads nowhere: Enter removes it once you confirm."
                    .to_owned(),
                "agents: gone".to_owned(),
                "skills: listed".to_owned(),
                "scramjet: directory".to_owned(),
            ][..]
        )
    );
    // With a settings file, what it lists opens it.
    let settings = base.join("settings.json");
    write(&settings, "{}");
    let loaded = Loaded {
        settings: Some(&settings),
        ..loaded
    };
    assert_eq!(listing(&loaded).files[4], Some(settings));
}

#[test]
fn launch_says_one_line_at_most() {
    assert_eq!(attention(&[]), None);
    assert_eq!(
        attention(&[Problem::new("skills: y")]).as_deref(),
        Some("skills: y")
    );
    let three = ["a", "b", "c"].map(Problem::new);
    assert_eq!(
        attention(&three).as_deref(),
        Some("3 problems in what was loaded: see Installed in /settings")
    );
}

#[test]
fn hooks_are_listed_by_event_with_their_matchers_and_sources_after_their_problems() {
    use scramjet::agent::{HookPlugin, Hooks};
    let base = std::env::temp_dir().join(format!("scramjet-hooks-list-{}", std::process::id()));
    let _scratch = Scratch(base.clone());
    let settings = base.join("settings.json");
    let directory = scramjet::os::join(&base, "sets/lint");
    let file = scramjet::os::join(&directory, "hooks/hooks.json");
    write(
        &file,
        r#"{"hooks": {"PostToolUse": [{"matcher": "Write|Edit",
            "hooks": [{"type": "command", "command": "${CLAUDE_PLUGIN_ROOT}/fmt.sh"}]}]}}"#,
    );
    let mut warnings = Vec::new();
    let value = serde_json::json!({
        "Stop": [{"matcher": "x", "hooks": [{"type": "command", "command": "say done"}]}],
        "PreToolUse": [
            {"matcher": "Bash", "hooks": [{"type": "command", "command": "check", "timeout": 30}]},
            {"hooks": [{"type": "command", "command": "log-all"}]}
        ],
        "SessionEnd": [{"hooks": [{"type": "command", "command": "bye"}]}],
        "Setup": []
    });
    let mut hooks = Hooks::read(&value, "~/settings.json", &mut warnings);
    let plugin = HookPlugin {
        root: directory.clone(),
        data: None,
    };
    hooks.extend(Hooks::of_plugin(plugin, &mut warnings));
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    let sets = [Set {
        name: "lint".into(),
        directory: directory.clone(),
        origin: Origin::Installed,
        skills: None,
        data: None,
    }];
    let problems = [Problem::in_settings(warnings[0].clone())];
    let listing = hooks_list(&hooks.listed(), &problems, Some(&settings), &sets);
    let rows: Vec<&str> = listing.rows.iter().map(String::as_str).collect();
    let at = |row: &str| rows.iter().position(|shown| *shown == row).unwrap();
    assert_eq!(rows[0], "Needs attention");
    assert!(rows[1].contains("Setup"), "{rows:?}");
    let pre = at("PreToolUse");
    assert_eq!(
        rows[pre + 1..pre + 3],
        ["  Bash  settings  check", "  *     settings  log-all"],
        "{rows:?}"
    );
    let post = at("PostToolUse");
    assert_eq!(
        rows[post + 1],
        "  Write|Edit  lint  ${CLAUDE_PLUGIN_ROOT}/fmt.sh"
    );
    let stop = at("Stop");
    assert!(
        pre < post && post < stop && stop < at("SessionEnd"),
        "{rows:?}"
    );
    assert_eq!(rows[stop + 1], "  settings  say done");
    let note = |row: usize| listing.notes[row].lines().next().unwrap().to_owned();
    assert_eq!(note(pre + 1), "From your settings. Runs for at most 30 s.");
    assert_eq!(
        note(post + 1),
        "From the command set lint. Runs for at most 600 s."
    );
    assert_eq!(
        note(stop + 1),
        "From your settings. Runs for at most 600 s. Its matcher is not read for Stop hooks."
    );
    assert_eq!(
        note(at("SessionEnd") + 1),
        "From your settings. Runs for at most 1.5 s."
    );
    assert_eq!(listing.files[pre + 1].as_deref(), Some(&*settings));
    assert_eq!(listing.files[post + 1].as_deref(), Some(&*file));
    assert!(hooks_list(&[], &[], Some(&settings), &sets).rows.is_empty());
}

#[test]
fn a_projects_own_hooks_are_listed_with_whether_they_are_approved() {
    use scramjet::agent::{Hooks, ListedHook};
    let value = serde_json::json!({
        "PostToolUse": [{"matcher": "Edit", "hooks": [{"type": "command", "command": "fmt"}]}],
        "Stop": [{"hooks": [{"type": "command", "command": "check"}]}]
    });
    let file = PathBuf::from("/repo/.scramjet/hooks.json");
    let listed: Vec<ListedHook> = (Hooks::read(&value, "x", &mut Vec::new()).listed())
        .into_iter()
        .zip([ProjectApproval::NotApproved, ProjectApproval::Approved])
        .map(|(hook, approval)| ListedHook {
            file: Some(file.clone()),
            approval: Some(approval),
            ..hook
        })
        .collect();
    let listing = hooks_list(&listed, &[], None, &[]);
    let rows: Vec<&str> = listing.rows.iter().map(String::as_str).collect();
    assert_eq!(
        rows,
        [
            "PostToolUse",
            "  Edit  project, not approved  fmt",
            "Stop",
            "  project  check"
        ]
    );
    assert_eq!(
        listing.project_hooks,
        [
            None,
            Some(ProjectApproval::NotApproved),
            None,
            Some(ProjectApproval::Approved)
        ]
    );
    let note = |row: usize| listing.notes[row].lines().next().unwrap().to_owned();
    assert!(
        note(1).starts_with(
            "From this project's .scramjet/hooks.json. Project hooks are repo-controlled and run \
             as you, outside the sandbox: it does not run until you approve this project's hooks."
        ),
        "{}",
        note(1)
    );
    assert!(
        note(3).starts_with(
            "From this project's .scramjet/hooks.json. You approved this project's hooks as \
             they are."
        ),
        "{}",
        note(3)
    );
    assert_eq!(listing.files[1].as_deref(), Some(&*file));
}

#[test]
fn claude_codes_settings_hooks_are_listed_as_claude_codes() {
    use scramjet::agent::{Hooks, ListedHook};
    let value = serde_json::json!({
        "Stop": [{"hooks": [{"type": "command", "command": "say"}]}]
    });
    let hook = Hooks::read(&value, "x", &mut Vec::new()).listed().remove(0);
    let user = PathBuf::from("/home/u/.claude/settings.json");
    let project = PathBuf::from("/repo/.claude/settings.local.json");
    let listed = [
        ListedHook {
            file: Some(user.clone()),
            ..hook.clone()
        },
        ListedHook {
            file: Some(project),
            approval: Some(ProjectApproval::NotApproved),
            ..hook
        },
    ];
    let listing = hooks_list(&listed, &[], None, &[]);
    let rows: Vec<&str> = listing.rows.iter().map(String::as_str).collect();
    assert_eq!(
        rows,
        [
            "Stop",
            "  Claude Code            say",
            "  project, not approved  say"
        ]
    );
    let note = |row: usize| listing.notes[row].lines().next().unwrap().to_owned();
    assert!(
        note(1).starts_with("From Claude Code's settings. "),
        "{}",
        note(1)
    );
    assert!(
        note(2).starts_with("From this project's .claude/settings.local.json. "),
        "{}",
        note(2)
    );
    assert_eq!(listing.files[1].as_deref(), Some(&*user));
}

#[test]
fn a_set_the_site_offers_says_so_and_how_to_turn_it_off() {
    let site = PathBuf::from("/site/kit");
    let found = Installed {
        sets: vec![Set {
            name: "tools".into(),
            directory: site.join("tools"),
            origin: Origin::Installed,
            skills: None,
            data: None,
        }],
        agents: Vec::new(),
        context_files: Vec::new(),
        prompt_files: Vec::new(),
        autonomy: (PathBuf::from("/repo/.scramjet/autonomy.yaml"), None),
        problems: Vec::new(),
    };
    let loaded = Loaded {
        installed: &found,
        commands: &[],
        skills: &[],
        settings: None,
        problems: &[],
        hooks: Vec::new(),
        hook_warnings: &[],
        site: std::slice::from_ref(&site),
    };
    let list = listing(&loaded);
    let row = (list.rows.iter()).position(|row| row.contains("tools"));
    let row = row.unwrap();
    assert_eq!(
        list.rows[row],
        format!("  tools  site  {}", site.join("tools").display())
    );
    assert!(
        list.notes[row].ends_with(&format!(
            "From {}, a package the site offers (SCRAMJET_PACKAGES); disabledPackages in the \
             settings turns it off.",
            site.display()
        )),
        "{}",
        list.notes[row]
    );
}
