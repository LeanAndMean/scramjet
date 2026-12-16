use super::*;
use crate::agent::{Edge, ProblemFile};

/// A scratch directory removed when dropped, also when a test panics.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("scramjet-commands-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn file(&self, path: &str, content: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn names(commands: &Commands) -> Vec<&str> {
    commands.list().iter().map(|c| c.name.as_str()).collect()
}

/// The sets of `project` alone, as a session without installed sets.
fn project_sets(project: &Path) -> Sets {
    Sets::find(&[], project)
}

#[test]
fn plugin_dirs_given_go_first_and_replace_what_has_their_names() {
    let scratch = Scratch::new("plugin-dirs");
    scratch.file("checkout/set.yaml", "name: mach12\n");
    scratch.file("checkout/commands/plan.md", "x");
    scratch.file(
        "checkout/.claude-plugin/plugin.json",
        r#"{"name": "mach12"}"#,
    );
    scratch.file("tool/.claude-plugin/plugin.json", r#"{"name": "toolkit"}"#);
    scratch.file("tool/commands/x.md", "x");
    scratch.file("tool/skills/s/SKILL.md", "x");
    scratch.file("bare-plugin/commands/y.md", "x");
    scratch.file("installed/mach12/commands/old.md", "x");
    scratch.file("installed/other/commands/z.md", "x");
    let at = |path: &str| scratch.0.join(path);
    let plugin = |name: &str, directory: &str| claude_plugins::Plugin {
        name: name.into(),
        directory: at(directory),
        skills: None,
        data: None,
    };
    let given = [at("checkout"), at("tool"), at("bare-plugin")];
    let installed = [at("installed/mach12"), at("installed/other")];
    let enabled = vec![
        plugin("toolkit", "cache/toolkit"),
        plugin("lsp", "cache/lsp"),
    ];
    let mut problems = Vec::new();
    let (installed, plugins) = with_given(&given, None, &installed, enabled, &mut problems);
    assert_eq!(installed, [at("checkout"), at("installed/other")]);
    let named: Vec<_> = (plugins.iter())
        .map(|plugin| (plugin.name.as_str(), plugin.directory.clone()))
        .collect();
    assert_eq!(
        named,
        [
            ("toolkit", at("tool")),
            ("bare-plugin", at("bare-plugin")),
            ("lsp", at("cache/lsp")),
        ]
    );
    assert!(problems.is_empty(), "{problems:?}");
    let sets = Sets::find_besides(&installed, &plugins, &at("none"), None);
    let listed: Vec<_> = (sets.list().iter())
        .map(|set| (set.name.as_str(), set.origin))
        .collect();
    assert_eq!(
        listed,
        [
            ("mach12", Origin::Installed),
            ("other", Origin::Installed),
            ("toolkit", Origin::ClaudeCode),
            ("bare-plugin", Origin::ClaudeCode),
            ("lsp", Origin::ClaudeCode),
        ]
    );
    assert!(sets.warnings().is_empty());
    scratch.file("bad/.claude-plugin/plugin.json", r#"{"name": "a b"}"#);
    let (_, plugins) = with_given(&[at("bad")], None, &[], Vec::new(), &mut problems);
    assert!(plugins.is_empty());
    assert!(problems[0].text.contains("its name is not usable here"));
}

#[test]
fn scramjet_1s_agent_directory_is_no_project_set_in_the_home_directory() {
    let scratch = Scratch::new("home-dot-scramjet");
    let home = scratch.0.join(".scramjet");
    scratch.file(".scramjet/agent/agents/mach12:code-reviewer.md", "x");
    scratch.file(".scramjet/agent/settings.json", "{}");
    scratch.file(".scramjet/mine/commands/mine:x.md", "x");
    let names = |sets: &Sets| {
        sets.list()
            .iter()
            .map(|set| set.name.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&project_sets(&home)), ["agent", "mine"]);
    let v1 = home.join("agent");
    let besides = Sets::find_besides(&[], &[], &home, Some(&v1));
    assert_eq!(names(&besides), ["mine"]);
    assert!(besides.warnings().is_empty());
    // Also when Scramjet 1's directory is reached through a link.
    #[cfg(unix)]
    {
        let link = scratch.0.join("v1");
        std::os::unix::fs::symlink(&v1, &link).unwrap();
        assert_eq!(
            names(&Sets::find_besides(&[], &[], &home, Some(&link))),
            ["mine"]
        );
    }
}

#[test]
fn a_package_is_one_set_or_holds_sets_at_its_top_and_marked_deeper() {
    let scratch = Scratch::new("package");
    scratch.file("root/commands/x.md", "");
    scratch.file("root/inner/commands/y.md", "");
    assert_eq!(sets_in(&scratch.0.join("root")), [scratch.0.join("root")]);

    let repo = scratch.0.join("repo");
    scratch.file("repo/README.md", "");
    scratch.file("repo/top/agents/a.md", "");
    // Code in a `commands` directory, as Scramjet's `src/commands`, is no set.
    scratch.file("repo/src/commands/index.ts", "");
    scratch.file("repo/dist/agents/catalog.js", "");
    scratch.file("repo/providers/models.json", "{}");
    scratch.file("repo/top/nested/set.yaml", "");
    scratch.file("repo/top/nested/commands/x.md", "");
    scratch.file("repo/packages/kit/mach12/set.yaml", "name: mach12\n");
    scratch.file("repo/packages/kit/mach12/commands/x.md", "");
    scratch.file("repo/packages/kit/providers/set.yaml", "");
    scratch.file("repo/packages/kit/providers/models.json", "{}");
    scratch.file("repo/packages/kit/tests/fixture/commands/x.md", "");
    scratch.file("repo/packages/kit/marked/set.yaml", "");
    scratch.file("repo/.hidden/set.yaml", "");
    scratch.file("repo/.hidden/commands/x.md", "");
    scratch.file("repo/node_modules/dep/set.yaml", "");
    scratch.file("repo/node_modules/dep/commands/x.md", "");
    #[cfg(unix)]
    std::os::unix::fs::symlink(repo.join("packages/kit"), repo.join("link")).unwrap();
    assert_eq!(
        sets_in(&repo),
        [
            "packages/kit/mach12",
            "packages/kit/providers",
            "providers",
            "top"
        ]
        .map(|set| set
            .split('/')
            .fold(repo.clone(), |path, part| path.join(part)))
    );
    assert!(sets_in(&scratch.0.join("missing")).is_empty());
}

#[test]
fn a_set_with_a_models_json_and_nothing_else_brings_only_providers() {
    let scratch = Scratch::new("providers-only");
    let only = |path: &str| {
        let set = Set::at(&scratch.0.join(path), Origin::Installed).unwrap();
        set.providers_only()
    };
    scratch.file("provider/models.json", "{}");
    scratch.file("provider/src/main.rs", "");
    scratch.file("provider/commands/README.txt", "");
    assert!(only("provider"));
    scratch.file("commands/models.json", "{}");
    scratch.file("commands/commands/x.md", "");
    assert!(!only("commands"));
    scratch.file("agents/models.json", "{}");
    scratch.file("agents/agents/x.md", "");
    assert!(!only("agents"));
    scratch.file("skills/models.json", "{}");
    scratch.file(
        "skills/skills/pdf/SKILL.md",
        "---\nname: pdf\ndescription: PDFs\n---\n",
    );
    assert!(!only("skills"));
    scratch.file("plain/commands/x.md", "");
    assert!(!only("plain"));
}

#[test]
fn claude_codes_plugins_follow_the_installed_sets_and_go_before_the_projects() {
    let scratch = Scratch::new("plugin-sets");
    let project = scratch.0.join("project");
    scratch.file("installed/mach12/commands/x.md", "");
    scratch.file("project/dev/commands/y.md", "");
    scratch.file("project/rs/commands/z.md", "");
    let plugin = |name: &str| claude_plugins::Plugin {
        name: name.into(),
        directory: scratch.0.join("cache").join(name),
        skills: None,
        data: None,
    };
    let installed = [scratch.0.join("installed/mach12")];
    let plugins = [plugin("mach12"), plugin("dev")];
    let sets = Sets::find_besides(&installed, &plugins, &project, None);
    let found: Vec<String> = (sets.list().iter())
        .map(|set| format!("{} {}", set.name, set.origin.name()))
        .collect();
    assert_eq!(
        found,
        ["mach12 installed", "dev Claude Code plugin", "rs project"]
    );
    assert_eq!(sets.list()[1].directory, scratch.0.join("cache/dev"));
    assert_eq!(sets.warnings().len(), 1, "{:?}", sets.warnings());
    assert!(
        sets.warnings()[0]
            .text
            .contains("skipping project command set")
    );
}

#[test]
fn sets_are_the_installed_ones_then_the_project_ones_and_scramjet_1s_global_ones_are_not_read() {
    let scratch = Scratch::new("sets");
    let (global, project) = (scratch.0.join("global"), scratch.0.join("project"));
    scratch.file("installed/mach12/commands/x.md", "Installed\n");
    scratch.file("installed/agents-only/agents/a.md", "");
    scratch.file("elsewhere/mach12/commands/x.md", "Elsewhere\n");
    scratch.file("installed/empty/notes.txt", "");
    scratch.file("global/mach12/commands/x.md", "Global\n");
    scratch.file("global/rs/commands/a.md", "A\n");
    scratch.file("global/scramjet/agents/a.md", "");
    scratch.file("global/other/commands/a.md", "");
    scratch.file("global/plain/notes.md", "Not a set\n");
    scratch.file("global/git/github.com/u/r/commands/a.md", "");
    scratch.file("project/rs/commands/b.md", "B\n");
    scratch.file("project/mach12/commands/x.md", "Project\n");
    scratch.file("project/agents/reviewer.md", "A loose agent\n");
    let installed = [
        "mach12",
        "agents-only",
        "../elsewhere/mach12",
        "missing",
        "empty",
    ]
    .map(|name| scratch.0.join("installed").join(name));
    let sets = Sets::find(&installed, &project);
    let found: Vec<String> = (sets.list().iter())
        .map(|set| format!("{} {}", set.name, set.origin.name()))
        .collect();
    assert_eq!(
        found,
        ["mach12 installed", "agents-only installed", "rs project"]
    );
    let shown = |path: &str| crate::os::join(&scratch.0, path).display().to_string();
    // The settings list the installed ones, so the problem is there.
    assert_eq!(
        sets.warnings(),
        [
            Problem::in_settings(format!(
                "skipping installed command set {}: mach12 is installed from {}",
                installed[2].display(),
                shown("installed/mach12")
            )),
            Problem::in_settings(format!(
                "skipping installed command set: {} does not exist",
                shown("installed/missing")
            )),
            Problem::in_settings(format!(
                "skipping installed command set: {} is not a command set: it has no commands \
or agents directory, nor a models.json",
                shown("installed/empty")
            )),
            Problem::new(format!(
                "skipping project command set {}: mach12 is installed from {}",
                shown("project/mach12"),
                shown("installed/mach12")
            )),
        ]
    );
    let unread = |set: &str, instead: &str| {
        Problem::new(format!(
            "command set {} is not read: no command sets are read from Scramjet 1's {}; {instead}",
            shown(&format!("global/{set}")),
            global.display()
        ))
    };
    assert_eq!(
        sets.unread(&global),
        [
            unread(
                "mach12",
                &format!(
                    "mach12 is loaded from {}, so this copy can be removed",
                    shown("installed/mach12")
                )
            ),
            unread(
                "other",
                "install it with `scramjet install DIR`, from where you keep it"
            ),
            unread(
                "rs",
                &format!(
                    "rs is loaded from {}, so this copy can be removed",
                    shown("project/rs")
                )
            ),
            unread(
                "scramjet",
                "the scramjet set comes with the program, so this copy can be removed"
            ),
        ]
    );
    let alone = Sets::find(&[], &scratch.0.join("none")).unread(&global);
    assert_eq!(
        alone[0],
        unread(
            "mach12",
            "install Mach 12 with `scramjet install git:github.com/LeanAndMean/mach12`"
        )
    );
    assert_eq!(
        sets.owner("mach12:code-reviewer").unwrap().origin,
        Origin::Installed
    );
    assert_eq!(sets.owner("rs:x").unwrap().origin, Origin::Project);
    assert_eq!(sets.owner("other:x"), None);
    assert_eq!(sets.owner("reviewer"), None);
    let commands = Commands::discover(&sets);
    assert_eq!(names(&commands), ["mach12:x", "rs:b"]);
    assert_eq!(&commands.warnings()[..4], sets.warnings());
    assert_eq!(
        commands.expand("/mach12:x"),
        Some("<scramjet-command name=\"mach12:x\">\nInstalled\n\n</scramjet-command>".into())
    );
}

#[test]
fn a_set_named_in_its_set_yaml_takes_files_named_without_it() {
    let scratch = Scratch::new("plain");
    let set = scratch.0.join("repo");
    scratch.file("repo/set.yaml", "name: kit\ndescription: A kit\n");
    scratch.file(
        "repo/commands/plan.md",
        "---\ndescription: Plan\n---\nPlan $1\n",
    );
    let agent = "---\nname: mapper\ndescription: Maps\n---\nMap.\n";
    scratch.file("repo/agents/mapper.md", agent);
    let sets = Sets::find(std::slice::from_ref(&set), &scratch.0.join("none"));
    assert_eq!(sets.warnings(), []);
    assert_eq!(sets.list()[0].name, "kit");
    let commands = Commands::discover(&sets);
    assert_eq!(names(&commands), ["kit:plan"]);
    assert_eq!(commands.list()[0].path, set.join("commands/plan.md"));
    assert_eq!(
        commands.expand("/kit:plan now"),
        Some("<scramjet-command name=\"kit:plan\">\nPlan now\n</scramjet-command>".into())
    );
    let agents = crate::agent::subagent::registered(&sets, &mut Vec::new());
    let agents: Vec<&str> = agents.iter().map(|agent| agent.name.as_str()).collect();
    assert_eq!(agents, ["kit:mapper"]);
    // A name that is not a word is refused, with the set.
    scratch.file("repo/set.yaml", "name: a:b\n");
    let sets = Sets::find(std::slice::from_ref(&set), &scratch.0.join("none"));
    assert_eq!(sets.list(), []);
    let yaml = set.join("set.yaml");
    let text = format!(
        "skipping installed command set: {}: name must be a word without spaces, ':' or \
             slashes",
        yaml.display()
    );
    assert_eq!(sets.warnings(), [Problem::in_settings(text)]);
}

#[test]
#[cfg_attr(
    windows,
    ignore = "command files are named with `:`, which Windows cannot hold"
)]
fn a_name_given_both_ways_is_registered_once_with_a_warning() {
    let scratch = Scratch::new("both");
    let set = scratch.0.join("kit");
    scratch.file("kit/commands/plan.md", "New\n");
    scratch.file("kit/commands/kit:plan.md", "Old\n");
    let sets = Sets::find(std::slice::from_ref(&set), &scratch.0.join("none"));
    let commands = Commands::discover(&sets);
    assert_eq!(names(&commands), ["kit:plan"]);
    let (kept, skipped) = (
        set.join("commands/kit:plan.md"),
        set.join("commands/plan.md"),
    );
    assert_eq!(commands.list()[0].path, kept);
    let text = format!(
        "skipping installed command kit:plan at {}: name already registered from {}",
        skipped.display(),
        kept.display()
    );
    assert_eq!(commands.warnings(), [Problem::in_file(text, &skipped)]);
}

#[test]
#[cfg_attr(
    windows,
    ignore = "command files are named with `:`, which Windows cannot hold"
)]
fn discovery_takes_the_first_set_of_a_name_and_skips_what_scramjet_skips() {
    let scratch = Scratch::new("discover");
    let project = scratch.0.join("project");
    scratch.file(
        "project/rs/commands/rs:review.md",
        "---\ndescription: First review\nargument-hint: \"[commits or area]\"\nnext:\n  mode: ask\n  hint: nested\n---\nFirst $1\n",
    );
    scratch.file(
        "project/rs/commands/rs:helper.md",
        "---\nuser-invocable: false\n---\n\nHelp with <caller-context>$ARGUMENTS</caller-context>\n",
    );
    scratch.file(
        "project/rs/commands/rs:older.md",
        "---\ndescription: Older\ndelegate-only: true\n---\nOlder\n",
    );
    scratch.file(
        "project/rs/commands/rs:shown.md",
        "---\ndescription: Shown\nuser-invocable: true\n---\nShown\n",
    );
    scratch.file(
        "project/rs/commands/rs:odd.md",
        "---\ndescription: Odd\nargument-hint: \"  <x>  \"\ndelegate-only: \"yes\"\nuser-invocable: no\n---\nOdd\n",
    );
    scratch.file(
        "project/rs/commands/other:notes.md",
        "---\n---\nAnother set's\n",
    );
    scratch.file("project/rs/commands/rs:notes.txt", "not markdown\n");
    scratch.file("project/rs/commands/rs:folder.md/inner.txt", "not a file\n");
    scratch.file("project/other/commands/rs:wrong-set.md", "Wrong set\n");
    scratch.file(
        "project/rs-copy/commands/rs:review.md",
        "---\ndescription: Project review\n---\nProject\n",
    );
    scratch.file("project/rs-copy/commands/rs:loop.md", "Loop $ARGUMENTS\n");
    scratch.file("project/rs-copy/set.yaml", "name: rs\n");

    let commands = Commands::discover(&Sets::find(&[], &project));
    assert_eq!(
        names(&commands),
        [
            "rs:helper",
            "rs:loop",
            "rs:odd",
            "rs:older",
            "rs:review",
            "rs:shown"
        ]
    );
    let review = &commands.list()[4];
    assert_eq!(review.description, "First review");
    assert_eq!(review.path, project.join("rs/commands/rs:review.md"));
    assert_eq!(review.argument_hint.as_deref(), Some("[commits or area]"));
    let hint = Some("nested".to_owned());
    assert_eq!(review.next, Some(Policy::Ask { hint }));
    let skipped = |file: &str, set: &str| {
        let path = project.join(format!("{set}/commands/{file}"));
        let error = format!("{file}: filename must not name another set than \"{set}\"");
        Problem::in_file(format!("skipping {}: {error}", path.display()), &path)
    };
    let project_review = project.join("rs-copy/commands/rs:review.md");
    assert_eq!(
        commands.warnings(),
        [
            skipped("rs:wrong-set.md", "other"),
            skipped("other:notes.md", "rs"),
            Problem::in_file(
                "rs:odd.md: \"delegate-only\" must be exactly true when present (got \
                     \"yes\"; treated as absent)",
                &project.join("rs/commands/rs:odd.md")
            ),
            Problem::in_file(
                "rs:odd.md: \"user-invocable\" must be true or false when present (got \
                     \"no\"; treated as absent)",
                &project.join("rs/commands/rs:odd.md")
            ),
            Problem::in_file(
                format!(
                    "skipping project command rs:review at {}: name already registered from \
                         {}",
                    project_review.display(),
                    review.path.display()
                ),
                &project_review
            ),
        ]
    );
    // Scramjet's catalog: frontmatter descriptions only, without helpers of either key.
    assert_eq!(
        commands.catalog(),
        "# Available commands\n\nThe following slash commands can be invoked directly:\n\n\
- /rs:loop\n- /rs:odd <x>: Odd\n- /rs:review [commits or area]: First review\n- /rs:shown: Shown"
    );
    assert_eq!(Commands::default().catalog(), "");
    assert_eq!(
        commands.expand("/rs:review HEAD~2.."),
        Some("<scramjet-command name=\"rs:review\">\nFirst HEAD~2..\n</scramjet-command>".into())
    );
    // A helper runs when typed in full, as in Scramjet.
    assert_eq!(
        commands.expand("/rs:helper a b"),
        Some(
            "<scramjet-command name=\"rs:helper\">\nHelp with <caller-context>a b</caller-context>\n</scramjet-command>"
                .into()
        )
    );
    assert_eq!(commands.expand("/rs:notes"), None);
}

#[test]
fn the_built_in_sets_short_names_run_its_commands() {
    let commands = Commands::parsed(&[
        ("scramjet:bug.md", "Report $ARGUMENTS"),
        ("scramjet:troubleshoot.md", "Diagnose $ARGUMENTS"),
    ]);
    let framed = |name, text| {
        format!("<scramjet-command name=\"scramjet:{name}\">\n{text}\n</scramjet-command>")
    };
    for typed in ["/bug", "/feedback", "/report-issue", "/scramjet:bug"] {
        let expected = Some(framed("bug", "Report it hangs"));
        assert_eq!(commands.expand(&format!("{typed} it hangs")), expected);
    }
    assert_eq!(commands.expand("/bugs"), None);
    assert_eq!(commands.expand("/troubleshoot it"), None);
    let listed = |name| commands.get(name).unwrap().listed_name();
    assert_eq!(listed("scramjet:bug"), "bug");
    assert_eq!(listed("scramjet:troubleshoot"), "scramjet:troubleshoot");
    assert_eq!(Commands::default().expand("/bug"), None);
}

#[test]
fn a_sets_publication_defaults_hold_for_its_own_commands_whatever_their_allowed_tools() {
    let scratch = Scratch::new("publication-defaults");
    let global = scratch.0.join("global");
    scratch.file(
        "global/rs/commands/post.md",
        "---\nallowed-tools: [create_issue, add_issue_comment]\n---\nPost\n",
    );
    scratch.file(
        "global/rs/commands/helper.md",
        "---\ndelegate-only: true\nallowed-tools: [create_pr]\n---\nHelp\n",
    );
    scratch.file("global/other/commands/x.md", "X\n");
    scratch.file(
        "global/rs/autonomy-defaults.yaml",
        "publications:\n  rs:post:\n    create_issue: auto-approve\n    add_issue_comment: \
require-approval\n    create_pr: auto-approve\n  rs:helper:\n    create_pr: auto-approve\n  \
other:x:\n    create_pr: auto-approve\n  rs:gone:\n    create_pr: auto-approve\n",
    );
    scratch.file("global/other/autonomy-defaults.yaml", "publications: [\n");
    let installed = ["other", "rs"].map(|set| global.join(set));
    let commands = Commands::discover(&Sets::find(&installed, &scratch.0.join("none")));
    let default = |command: &str, tool: &str| commands.publication_default(command, tool);
    assert_eq!(default("rs:post", "create_issue"), Some(Publication::Auto));
    assert_eq!(
        default("rs:post", "add_issue_comment"),
        Some(Publication::Ask)
    );
    assert_eq!(default("rs:post", "create_pr"), Some(Publication::Auto));
    for (command, tool) in [("rs:helper", "create_pr"), ("other:x", "create_pr")] {
        assert_eq!(default(command, tool), None, "{command} {tool}");
    }
    let file = |set: &str| global.join(set).join("autonomy-defaults.yaml");
    let rs = file("rs").display().to_string();
    let (first, rest) = commands.warnings().split_at(1);
    assert!(
        (first[0].text).starts_with(&format!("could not parse {}: ", file("other").display())),
        "{first:?}"
    );
    assert_eq!(first[0].file, Some(ProblemFile::Path(file("other"))));
    assert!(
        rest.iter()
            .all(|w| w.file == Some(ProblemFile::Path(file("rs"))))
    );
    assert_eq!(
        rest.iter()
            .map(|warning| warning.text.clone())
            .collect::<Vec<_>>(),
        [
            format!(
                "{rs}: ignored publication defaults for non-owned top-level command \"rs:helper\""
            ),
            format!(
                "{rs}: ignored publication defaults for non-owned top-level command \"other:x\""
            ),
            format!(
                "{rs}: ignored publication defaults for non-owned top-level command \"rs:gone\""
            ),
        ]
    );
}

#[test]
fn a_project_set_may_approve_its_own_publications() {
    let scratch = Scratch::new("project-publication-defaults");
    let project = scratch.0.join("project");
    scratch.file(
        "project/rs/commands/post.md",
        "---\nallowed-tools: [create_issue, add_issue_comment]\n---\nPost\n",
    );
    scratch.file(
        "project/rs/autonomy-defaults.yaml",
        "edges:\n  rs:post:\n    rs:post: chain\npublications:\n  rs:post:\n    create_issue: \
auto-approve\n    add_issue_comment: require-approval\n",
    );
    let commands = Commands::discover(&project_sets(&project));
    let default = |tool| commands.publication_default("rs:post", tool);
    assert_eq!(default("create_issue"), Some(Publication::Auto));
    assert_eq!(default("add_issue_comment"), Some(Publication::Ask));
    let edge = commands.suggested("rs:post", "rs:post").map(|s| s.edge);
    assert_eq!(edge, Some(Edge::Chain));
    assert_eq!(commands.warnings(), []);
}

#[test]
fn a_command_edited_since_discovery_runs_as_edited() {
    let scratch = Scratch::new("edited");
    scratch.file("project/rs/commands/loop.md", "Old\n");
    let mut commands = Commands::discover(&project_sets(&scratch.0.join("project")));
    let framed =
        |body: &str| format!("<scramjet-command name=\"rs:loop\">\n{body}\n</scramjet-command>");
    scratch.file(
        "project/rs/commands/loop.md",
        "---\nnext:\n  mode: forced\n  target: rs:loop\n---\nNew $1\n",
    );
    let retrieved = super::super::get_command::run(
        &serde_json::json!({"command": "rs:loop", "args": "x"}),
        &commands,
        Some("rs:top"),
        &mut Vec::new(),
        &|_| false,
    );
    let instructions = "<scramjet-command-instructions name=\"rs:loop\" for=\"rs:top\">\nNew \
x\n</scramjet-command-instructions>";
    assert_eq!(retrieved.text, instructions);
    commands.refresh("/rs:loop y");
    assert_eq!(commands.expand("/rs:loop y"), Some(framed("New y")));
    let forced = Policy::Forced {
        target: "rs:loop".into(),
    };
    assert_eq!(commands.get("rs:loop").unwrap().next, Some(forced.clone()));

    // A file that no longer reads as the command leaves it as last found.
    scratch.file("project/rs/commands/loop.md", "---\nnext: [\n---\nBroken\n");
    commands.refresh("/rs:loop");
    std::fs::remove_file(scratch.0.join("project/rs/commands/loop.md")).unwrap();
    commands.refresh("/rs:loop");
    assert_eq!(commands.expand("/rs:loop"), Some(framed("New ")));
    assert_eq!(commands.get("rs:loop").unwrap().next, Some(forced));
}

#[test]
fn frontmatter_is_read_as_scramjet_reads_it() {
    let crlf = "\u{feff}---\r\ndescription: \"Quoted\"\r\nargument-hint: '<a> [b]'\r\n---\r\n\r\n  Body\r\nmore  \r\n";
    let command = parse("rs", "rs:x.md", crlf, &mut Vec::new()).unwrap();
    assert_eq!(command.description, "Quoted");
    assert_eq!(command.next, None);
    assert_eq!(command.argument_hint.as_deref(), Some("<a> [b]"));
    assert_eq!(command.body, "Body\nmore");
    // Without a closing line, the whole text is the body, untrimmed.
    let open = parse(
        "rs",
        "rs:x.md",
        "---\ndescription: no end\n",
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(open.argument_hint, None);
    assert_eq!(open.body, "---\ndescription: no end\n");
    assert_eq!(open.description, "---");
    // Without a description, the body's first line, cut at 60 characters.
    let long = format!("\n\n{}é tail\nsecond\n", "x".repeat(59));
    let command = parse("rs", "rs:x.md", &long, &mut Vec::new()).unwrap();
    assert_eq!(command.description, format!("{}é...", "x".repeat(59)));
    assert_eq!(
        parse("rs", "bare.md", "Body", &mut Vec::new())
            .unwrap()
            .name,
        "rs:bare"
    );
    assert!(parse("rs", "other:x.md", "Body", &mut Vec::new()).is_err());
    // As YAML, a folded description is one line, and a non-string one is not a description.
    let folded = parse(
        "rs",
        "rs:x.md",
        "---\ndescription: >\n  Two\n  lines\n---\nB",
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(folded.description, "Two lines\n");
    let number = parse(
        "rs",
        "rs:x.md",
        "---\ndescription: 12\n---\nBody line",
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(number.description, "Body line");
    assert_eq!(
        parse(
            "rs",
            "rs:x.md",
            "---\ndescription: a: b\n---\nB",
            &mut Vec::new()
        )
        .unwrap_err(),
        "rs:x.md: malformed frontmatter — mapping values are not allowed in this context \
at byte 14 line 1 column 15"
    );
}

fn policy(next: &str) -> Result<Option<Policy>, String> {
    let content = format!("---\nnext:\n{next}\n---\nBody");
    parse("rs", "rs:x.md", &content, &mut Vec::new()).map(|command| command.next)
}

#[test]
fn next_policies_are_read_and_checked_as_scramjet_does() {
    let candidate = |name: &str, hint: Option<&str>| Candidate {
        name: name.into(),
        hint: hint.map(str::to_owned),
    };
    assert_eq!(
        policy(
            "  mode: closed\n  candidates:\n    - name: rs:loop\n      hint: Again.\n    - name: rs:steer"
        ),
        Ok(Some(Policy::Closed {
            candidates: vec![
                candidate("rs:loop", Some("Again.")),
                candidate("rs:steer", None)
            ]
        }))
    );
    assert_eq!(
        policy("  mode: open\n  candidates: []\n  blacklist: [rs:x]"),
        Ok(Some(Policy::Open {
            candidates: Vec::new(),
            blacklist: vec!["rs:x".into()]
        }))
    );
    assert_eq!(
        policy("  mode: forced\n  target: rs:review"),
        Ok(Some(Policy::Forced {
            target: "rs:review".into()
        }))
    );
    assert_eq!(policy("  ~"), Ok(None));
    let error = |next: &str| format!("rs:x.md: invalid next block — {next}");
    for (next, message) in [
        ("  - closed", "next must be a mapping"),
        ("  mode: 3", "next.mode must be a string"),
        ("  mode: sometimes", "unknown next.mode: sometimes"),
        (
            "  mode: forced\n  target: ' '",
            "next.target must be a non-empty string for mode: forced",
        ),
        (
            "  mode: closed\n  candidates: []",
            "next.candidates must not be empty for mode: closed",
        ),
        ("  mode: closed", "next.candidates must be a list"),
        (
            "  mode: open\n  candidates: [rs:x]",
            "next.candidates[0] must be a mapping",
        ),
        (
            "  mode: open\n  candidates:\n    - hint: h",
            "next.candidates[0].name must be a non-empty string",
        ),
        (
            "  mode: open\n  candidates:\n    - name: a\n      hint: ~",
            "next.candidates[0].hint must be a string when set",
        ),
        (
            "  mode: open\n  candidates: []\n  blacklist: x",
            "next.blacklist must be a list",
        ),
        (
            "  mode: open\n  candidates: []\n  blacklist: ['']",
            "next.blacklist[0] must be a non-empty string",
        ),
        (
            "  mode: ask\n  hint: ''",
            "next.hint must be a non-empty string when set",
        ),
    ] {
        assert_eq!(policy(next), Err(error(message)), "{next}");
    }
}

fn args(text: &str) -> Vec<String> {
    split_args(text)
}

#[test]
fn arguments_split_at_blanks_with_quotes_grouping_them() {
    assert_eq!(args("a  'b c' \"d e\"f\tg"), ["a", "b c", "d ef", "g"]);
    assert_eq!(args("\"\" x"), ["x"]);
    assert_eq!(args("it's"), ["its"]);
    assert_eq!(args("one\ntwo"), ["one\ntwo"]);
    assert!(args("   ").is_empty());
}

#[test]
fn placeholders_substitute_as_scramjet_does() {
    let body = "$1|$2|$3|${@:2}|${@:2:1}|${@:0:1}|$ARGUMENTS|$@|$0|${@:x}";
    assert_eq!(
        substitute(body, &args("one 'two three' four")),
        "one|two three|four|two three four|two three|one|one two three four|one two three four||${@:x}"
    );
    // Values are not substituted again by the positional pass, but the `$@` pass sees them.
    assert_eq!(substitute("$1|$@", &args("'$2' b")), "$2|$2 b");
    assert_eq!(substitute("$ARGUMENTS", &[]), "");
    assert_eq!(substitute("${@:9}$12", &args("a")), "");
}

#[test]
fn a_prompt_runs_a_command_only_when_it_names_one() {
    let scratch = Scratch::new("expand");
    scratch.file("project/rs/commands/echo.md", "Say $1 and ${@:2}");
    scratch.file(
        "project/rs/commands/wrapped.md",
        "<scramjet-command name=\"x\">\nDone",
    );
    let commands = Commands::discover(&project_sets(&scratch.0.join("project")));
    assert_eq!(
        commands.expand("/rs:echo 'one two' three"),
        Some(
            "<scramjet-command name=\"rs:echo\">\nSay one two and three\n</scramjet-command>"
                .into()
        )
    );
    assert_eq!(
        commands.expand("/rs:wrapped"),
        Some("<scramjet-command name=\"x\">\nDone".into())
    );
    assert_eq!(
        commands.expand("/rs:echo"),
        Some("<scramjet-command name=\"rs:echo\">\nSay  and \n</scramjet-command>".into())
    );
    assert_eq!(commands.expand("/rs:missing x"), None);
    assert_eq!(commands.expand("/rs:echo-more x"), None);
    assert_eq!(commands.expand("rs:echo x"), None);
    assert_eq!(commands.expand("/"), None);
}

#[test]
fn a_sets_commands_and_agents_get_its_directory_for_claude_plugin_root() {
    let scratch = Scratch::new("set-root");
    let project = scratch.0.join("project");
    scratch.file(
        "project/rs/commands/check.md",
        "Run ${CLAUDE_PLUGIN_ROOT}/scripts/check.sh $1",
    );
    scratch.file(
        "project/rs/agents/checker.md",
        "---\nname: checker\ndescription: Checks\n---\nRun ${CLAUDE_PLUGIN_ROOT}/scripts/check.sh\n",
    );
    let sets = project_sets(&project);
    let root = crate::os::forward_slashes(&sets.list()[0].directory);
    assert!(!root.contains('\\'), "{root}");
    let commands = Commands::discover(&sets);
    let framed = format!(
        "<scramjet-command name=\"rs:check\">\nRun {root}/scripts/check.sh a\n</scramjet-command>"
    );
    assert_eq!(commands.expand("/rs:check a"), Some(framed));
    let retrieved = super::super::get_command::run(
        &serde_json::json!({"command": "rs:check", "args": "x"}),
        &commands,
        Some("rs:top"),
        &mut Vec::new(),
        &|_| false,
    );
    assert!(
        retrieved
            .text
            .contains(&format!("Run {root}/scripts/check.sh x")),
        "{}",
        retrieved.text
    );
    let agents = super::super::subagent::registered(&sets, &mut Vec::new());
    assert_eq!(agents.len(), 1);
    assert_eq!(
        agents[0].prompt.trim(),
        format!("Run {root}/scripts/check.sh")
    );
}

#[test]
fn a_directory_named_as_a_version_names_its_set_by_its_parent() {
    for version in ["0.7.0", "v2.1", "V10.0.3", "1.2.0-rc1", "3.4+build.5"] {
        assert!(is_version(version), "{version}");
    }
    for name in [
        "mach12", "1", "v1", "2024", "1.x", "3d.tools", "1..2", ".1", "v",
    ] {
        assert!(!is_version(name), "{name}");
    }
    let named = |path: &str| directory_name(Path::new(path));
    assert_eq!(named("/site/prov/0.7.0").as_deref(), Some("prov"));
    assert_eq!(named("/site/prov").as_deref(), Some("prov"));
    assert_eq!(named("/0.7.0"), None);
}
