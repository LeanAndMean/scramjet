use super::super::tests::ScratchDir;
use super::*;
use crate::agent::Origin;
use std::fs;

fn scratch(name: &str) -> ScratchDir {
    let path = std::env::temp_dir().join(format!("scramjet-lint-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    ScratchDir::new(path)
}

const GOOD: &str = "---\ndescription: Does it\nargument-hint: \"[focus]\"\n---\n# Do\n\n\
## Goals\n\n- One outcome.\n\n## Focus\n\n<user-context>\n$ARGUMENTS\n</user-context>\n\n\
## Steps\n\n```md\n## Goals\n$1\n```\n";

fn lint_files(name: &str, files: &[(&str, &str)]) -> Vec<(String, &'static str, Option<usize>)> {
    lint_with(name, files, &[])
        .into_iter()
        .map(|(file, code, line, _)| (file, code, line))
        .collect()
}

/// The lint of a set of `files`, with the MCP servers `servers`: each diagnostic's file
/// within the set, code, line and message.
fn lint_with(
    name: &str,
    files: &[(&str, &str)],
    servers: &[String],
) -> Vec<(String, &'static str, Option<usize>, String)> {
    let root = scratch(name);
    let directory = root.0.join("set");
    let declared = [("set.yaml", "name: set\n")];
    let declared = declared
        .iter()
        .filter(|_| files.iter().all(|(n, _)| *n != "set.yaml"));
    for (name, content) in files.iter().chain(declared) {
        let path = directory.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    let set = Set::at(&directory, Origin::Installed).unwrap();
    let (diagnostics, _) = lint(&set, servers);
    (diagnostics.into_iter())
        .map(|d| {
            let relative = d.path.strip_prefix(&directory).unwrap();
            let parts: Vec<_> = (relative.iter())
                .map(|part| part.to_string_lossy())
                .collect();
            let file = parts.join("/");
            (file, d.code, d.line, d.message)
        })
        .collect()
}

#[test]
fn this_repositorys_scramjet_set_is_clean() {
    let manifest = std::env::var_os("CARGO_MANIFEST_DIR").unwrap();
    let directory = crate::os::join(std::path::Path::new(&manifest), "sets/scramjet");
    let set = Set::at(&directory, Origin::Installed).unwrap();
    let (diagnostics, files) = lint(&set, &[]);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let names: Vec<_> = (files.iter())
        .map(|file| file.strip_prefix(&directory).unwrap().to_owned())
        .collect();
    assert_eq!(
        names,
        [
            "commands/bug.md",
            "commands/troubleshoot.md",
            "agents/command-architect.md",
            "agents/command-failure-analyst.md",
            "agents/command-reviewer.md",
            "agents/command-set-explorer.md",
            "agents/explore.md",
            "agents/general-purpose.md",
            "agents/independent-command-assessor.md",
            "agents/instruction-semantics-analyzer.md",
            "skills/reading-past-sessions/SKILL.md",
            "skills/setting-up-command-sets/SKILL.md",
            "skills/writing-scramjet-commands/SKILL.md"
        ]
        .map(std::path::PathBuf::from)
    );
}

#[test]
fn the_sets_skills_are_checked_as_they_load() {
    let named = "---\nname: Named\ndescription: D\n---\nBody\n";
    let found = lint_files(
        "skills",
        &[
            ("commands/do.md", GOOD),
            ("skills/bare/SKILL.md", "---\nname: bare\n---\nBody\n"),
            ("skills/named/SKILL.md", named),
            ("skills/top.md", "Not a skill: only directories are.\n"),
        ],
    );
    let shown: Vec<_> = found
        .iter()
        .map(|(file, code, _)| (file.as_str(), *code))
        .collect();
    assert_eq!(
        shown,
        [
            ("skills/bare/SKILL.md", "runtime-unrecognized"),
            ("skills/named/SKILL.md", "runtime-notice"),
        ]
    );
}

#[test]
fn a_command_with_early_goals_and_framed_arguments_is_clean() {
    assert_eq!(lint_files("clean", &[("commands/do.md", GOOD)]), []);
}

#[test]
fn goals_missing_late_unlisted_or_holding_arguments_are_warned_about_at_their_line() {
    let late = "# X\n\n## Steps\n\nGo.\n\n## Goals\n\nProse only, $ARGUMENTS.\n";
    let twice = "## Goals\n\n- A\n\n## Goals\n\n";
    let found = lint_files(
        "goals",
        &[
            ("commands/late.md", late),
            ("commands/none.md", "# Nothing\n"),
            ("commands/twice.md", twice),
        ],
    );
    let expected = [
        ("commands/late.md", "goals-order", Some(7)),
        ("commands/late.md", "goals-list", Some(7)),
        ("commands/late.md", "goals-context", Some(9)),
        ("commands/late.md", "context-framing", Some(9)),
        ("commands/none.md", "goals-missing", None),
        ("commands/twice.md", "goals-duplicate", Some(5)),
        ("commands/twice.md", "goals-empty", Some(5)),
    ];
    let expected: Vec<_> = (expected.iter())
        .map(|(file, code, line)| (file.to_string(), *code, *line))
        .collect();
    assert_eq!(found, expected);
}

#[test]
fn a_helper_command_frames_its_arguments_as_its_callers() {
    let body = "---\nuser-invocable: false\n---\n## Goals\n\n- A\n\n## Input\n\n<user-context>\n$ARGUMENTS\n\
</user-context>\n";
    let fixed = body.replace("user-context", "caller-context");
    let hinted = "---\nargument-hint: X\n---\n## Goals\n\n- A\n";
    let found = lint_files(
        "framing",
        &[
            ("commands/callee.md", body),
            ("commands/fixed.md", &fixed),
            ("commands/hinted.md", hinted),
        ],
    );
    let expected = [
        ("commands/callee.md".to_owned(), "context-framing", Some(10)),
        ("commands/hinted.md".to_owned(), "context-framing", None),
    ];
    assert_eq!(found, expected);
}

#[test]
fn files_the_harness_skips_are_errors_and_what_it_ignores_warnings() {
    let root = scratch("loaded");
    let directory = root.0.join("set");
    fs::create_dir_all(directory.join("commands")).unwrap();
    fs::create_dir_all(directory.join("agents")).unwrap();
    fs::write(directory.join("set.yaml"), "name: set\n").unwrap();
    let broken = directory.join("commands/broken.md");
    fs::write(&broken, "---\nnext: [\n---\n## Goals\n\n- A\n").unwrap();
    let ignored = "---\ndelegate-only: yes\n---\n## Goals\n\n- A\n";
    fs::write(directory.join("commands/odd.md"), ignored).unwrap();
    let agent = directory.join("agents/nameless.md");
    fs::write(&agent, "---\ndescription: D\n---\nBody\n").unwrap();
    let set = Set::at(&directory, Origin::Installed).unwrap();
    let (diagnostics, files) = lint(&set, &[]);
    assert_eq!(files.len(), 3);
    let shown: Vec<_> = (diagnostics.iter())
        .map(|d| (d.path.clone(), d.severity, d.code))
        .collect();
    assert_eq!(
        shown,
        [
            (broken, Severity::Error, "runtime-unrecognized"),
            (
                directory.join("commands/odd.md"),
                Severity::Warning,
                "runtime-notice"
            ),
            (agent, Severity::Error, "runtime-unrecognized"),
        ]
    );
}

fn owned(
    expected: &[(&str, &'static str, Option<usize>)],
) -> Vec<(String, &'static str, Option<usize>)> {
    (expected.iter())
        .map(|(file, code, line)| (file.to_string(), *code, *line))
        .collect()
}

#[test]
#[cfg_attr(windows, ignore = "Windows cannot name a file with `:`")]
fn names_windows_cannot_check_out_a_missing_set_yaml_and_another_plugin_name_are_warned_about() {
    let plugin = "{\n  \"name\": \"other\",\n  \"license\": \"MIT\"\n}\n";
    let found = lint_files(
        "names",
        &[
            ("set.yaml", "name: set\n"),
            ("commands/set:do.md", GOOD),
            (
                "agents/set:helper.md",
                "---\nname: helper\ndescription: D\n---\nBody\n",
            ),
            (".claude-plugin/plugin.json", plugin),
        ],
    );
    let expected = [
        (".claude-plugin/plugin.json", "plugin-name", Some(2)),
        ("commands/set:do.md", "file-name-colon", None),
        ("agents/set:helper.md", "file-name-colon", None),
    ];
    assert_eq!(found, owned(&expected));
    let root = scratch("undeclared");
    let directory = root.0.join("loose");
    fs::create_dir_all(directory.join("commands")).unwrap();
    fs::write(directory.join("commands/do.md"), GOOD).unwrap();
    fs::create_dir_all(directory.join(".claude-plugin")).unwrap();
    fs::write(
        directory.join(".claude-plugin/plugin.json"),
        "{\"name\": \"x\"}",
    )
    .unwrap();
    let set = Set::at(&directory, Origin::Installed).unwrap();
    let codes: Vec<_> = lint(&set, &[])
        .0
        .into_iter()
        .map(|d| (d.path, d.code))
        .collect();
    assert_eq!(codes, [(directory, "set-yaml-missing")]);
}

#[test]
fn a_plugin_version_without_a_versioning_section_and_tags_without_a_version_are_warned_about() {
    let versioned = "{\n  \"name\": \"set\",\n  \"version\": \"0.1.0\"\n}\n";
    let plugin = [
        (".claude-plugin/plugin.json", versioned),
        ("commands/do.md", GOOD),
    ];
    let expected = [(
        ".claude-plugin/plugin.json",
        "plugin-version-unrecorded",
        Some(3),
    )];
    assert_eq!(lint_files("unrecorded", &plugin), owned(&expected));
    let claude = "# Set\n\n## Versioning\n\nSemVer, tagged vX.Y.Z.\n";
    let recorded = [plugin[0], plugin[1], ("CLAUDE.md", claude)];
    assert_eq!(lint_files("recorded", &recorded), []);

    let root = scratch("tagged");
    let directory = root.0.join("set");
    fs::create_dir_all(directory.join(".claude-plugin")).unwrap();
    fs::create_dir_all(directory.join("commands")).unwrap();
    fs::write(directory.join("commands/do.md"), GOOD).unwrap();
    fs::write(directory.join("set.yaml"), "name: set\n").unwrap();
    fs::write(
        directory.join(".claude-plugin/plugin.json"),
        "{\"name\": \"set\"}",
    )
    .unwrap();
    let codes = || -> Vec<_> {
        let set = Set::at(&directory, Origin::Installed).unwrap();
        (lint(&set, &[]).0.into_iter())
            .map(|d| (d.code, d.message))
            .collect()
    };
    let git = |args: &[&str]| {
        let status = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t", "-C"])
            .arg(&root.0)
            .args(args)
            .output()
            .unwrap()
            .status;
        assert!(status.success(), "git {args:?}");
    };
    git(&["init", "-q"]);
    git(&["commit", "-q", "--allow-empty", "-m", "x"]);
    git(&["tag", "v0.9.0-rc1"]);
    assert_eq!(codes(), []);
    git(&["tag", "v0.2.0"]);
    git(&["tag", "v0.10.0"]);
    let found = codes();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, "plugin-version-missing");
    assert!(found[0].1.contains("(v0.10.0)"), "{}", found[0].1);
}

#[test]
fn tool_names_claude_code_denies_or_no_harness_has_are_warned_about_with_the_right_one() {
    let command = "---\nallowed-tools:\n  - Read\n  - bash\n  - Bash(git log *)\n  - Reed\n  \
- mcp__tavily__search\n  - mcp__nowhere__x\n  - delegate\n  - report_scramjet_command_status\n---\n\
## Goals\n\n- A\n";
    let agent = "---\nname: helper\ndescription: D\ntools: Read, find, WebFetch, Agent\n\
disallowedTools: Wrote\n---\nBody\n";
    let found = lint_with(
        "tools",
        &[("commands/do.md", command), ("agents/helper.md", agent)],
        &["tavily".to_owned()],
    );
    let shown: Vec<_> = (found.iter())
        .map(|(file, code, line, message)| (file.as_str(), *code, *line, message.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            (
                "commands/do.md",
                "tool-case",
                Some(4),
                "Claude Code matches tool names by case and denies \"bash\": write \"Bash\", \
which Scramjet reads as its bash"
            ),
            (
                "commands/do.md",
                "tool-unknown",
                Some(6),
                "\"Reed\" is not a tool of Scramjet, Claude Code or an MCP server \
(mcp__<server>__<tool>); did you mean \"Read\"?"
            ),
            (
                "commands/do.md",
                "tool-unchecked",
                Some(8),
                "\"mcp__nowhere__x\" is a tool of MCP server \"nowhere\", which your settings \
do not list, so it cannot be checked"
            ),
            (
                "commands/do.md",
                "tool-renamed",
                Some(9),
                "\"delegate\" is the old name of \"get_command\", still accepted for now: \
write \"get_command\""
            ),
            (
                "commands/do.md",
                "tool-renamed",
                Some(10),
                "\"report_scramjet_command_status\" is the old name of \"handoff\", still \
accepted for now: write \"handoff\""
            ),
            (
                "agents/helper.md",
                "tool-case",
                Some(4),
                "Claude Code matches tool names by case and denies \"find\": write \"Glob\", \
which Scramjet reads as its find"
            ),
            (
                "agents/helper.md",
                "tool-unknown",
                Some(5),
                "\"Wrote\" is not a tool of Scramjet, Claude Code or an MCP server \
(mcp__<server>__<tool>); did you mean \"Write\"?"
            ),
        ]
    );
}

#[test]
fn delegate_only_is_warned_about_unless_user_invocable_false_says_it_too() {
    let found = lint_files(
        "helper-key",
        &[
            (
                "commands/old.md",
                "---\ndelegate-only: true\n---\n## Goals\n\n- A\n",
            ),
            (
                "commands/both.md",
                "---\nuser-invocable: false\ndelegate-only: true\n---\n## Goals\n\n- B\n",
            ),
            (
                "commands/clash.md",
                "---\ndescription: C\nuser-invocable: true\ndelegate-only: true\n---\n\
## Goals\n\n- C\n",
            ),
            (
                "commands/new.md",
                "---\nuser-invocable: false\n---\n## Goals\n\n- D\n",
            ),
        ],
    );
    let expected = [
        ("commands/clash.md", "key-renamed", Some(4)),
        ("commands/old.md", "key-renamed", Some(2)),
    ];
    assert_eq!(found, owned(&expected));
}

#[test]
fn old_tool_names_in_a_body_are_warned_about_unless_the_line_names_the_new_one() {
    let body = "## Goals\n\n- A\n\n## Report\n\n\
Then call `report_scramjet_command_status`, or suggest_scramjet_next_steps outside one.\n\
Use the `delegate` tool to read a helper; delegate the review to an agent.\n\
A line named `handoff` (in older sessions `report_scramjet_command_status`).\n\
Call report_scramjet_command_status twice: report_scramjet_command_status.\n\
\n```\nsuggest_scramjet_next_steps\n```\n";
    let found = lint_with("old-tools", &[("commands/do.md", body)], &[]);
    let shown: Vec<_> = (found.iter())
        .map(|(_, code, line, message)| (*code, *line, message.split('`').nth(1).unwrap()))
        .collect();
    assert_eq!(
        shown,
        [
            ("tool-renamed", Some(7), "report_scramjet_command_status"),
            ("tool-renamed", Some(7), "suggest_scramjet_next_steps"),
            ("tool-renamed", Some(8), "delegate"),
            ("tool-renamed", Some(10), "report_scramjet_command_status"),
        ]
    );
    assert!(
        found[2]
            .3
            .contains("(\"get the instructions of /set:command\")")
    );
    assert!(found[0].3.contains("(\"hand off\")"));
}

#[test]
fn statuses_the_harness_refuses_are_warned_about_where_a_report_names_them() {
    let body = "## Goals\n\n- A\n\n## Report\n\n\
Call `handoff` with `status: \"completed\"`.\n\
If it stopped, report the matching `status` (`blocked` / `incomplete`) instead.\n\
Report `completed`, `continuing` or `abandoned`.\n\
Set status: dormant when idle.\n\
This command has a `forced` next step; report `completed`.\n\
A `function_call` line named `handoff` whose `arguments` holds its `status`.\n\
\n```\nreport status: parked\n```\n";
    let found = lint_with("statuses", &[("commands/do.md", body)], &[]);
    let shown: Vec<_> = (found.iter())
        .map(|(_, code, line, message)| (*code, *line, message.split('`').nth(5).unwrap()))
        .collect();
    assert_eq!(
        shown,
        [
            ("status-unknown", Some(8), "blocked"),
            ("status-unknown", Some(8), "incomplete"),
            ("status-unknown", Some(9), "continuing"),
            ("status-unknown", Some(10), "dormant"),
        ]
    );
}

#[test]
fn next_steps_mentions_and_edges_that_lead_nowhere_are_warned_about_at_their_line() {
    let first = "---\nnext:\n  mode: closed\n  candidates:\n    - name: set:second\n    \
- name: second\n    - name: set:gone\n    - name: other:thing\n    - name: set:helper\n---\n\
## Goals\n\n- A\n\nThen /set:second, (/set:gone) or /other:thing; see `/set:second`.\n";
    let second = "---\nnext:\n  mode: open\n  candidates: []\n  blacklist: [set:first]\n---\n\
## Goals\n\n- B\n";
    let helper = "---\nuser-invocable: false\n---\n## Goals\n\n- C\n";
    let edges = "edges:\n  set:first:\n    set:second: chain\n    set:third: pause\n  \
set:second:\n    set:first: pause\n    set:third: chain\n  set:helper:\n    \"*\": pause\n";
    let found = lint_files(
        "references",
        &[
            ("commands/first.md", first),
            ("commands/second.md", second),
            ("commands/third.md", "## Goals\n\n- D\n"),
            ("commands/helper.md", helper),
            ("autonomy-defaults.yaml", edges),
        ],
    );
    let expected = [
        ("commands/first.md", "next-unknown", Some(6)),
        ("commands/first.md", "next-unknown", Some(7)),
        ("commands/first.md", "next-unknown", Some(9)),
        ("commands/first.md", "command-unknown", Some(15)),
        ("autonomy-defaults.yaml", "edge-unreachable", Some(4)),
        ("autonomy-defaults.yaml", "edge-unreachable", Some(6)),
    ];
    assert_eq!(found, owned(&expected));
}

#[test]
fn notices_lose_the_path_they_repeat_and_point_at_the_edge_they_name() {
    let edges = "edges:\n  set:do:\n    set:gone: chain\n    set:do: sometimes\n";
    let found = lint_with(
        "notices",
        &[
            ("commands/do.md", GOOD),
            (
                "commands/odd.md",
                "---\ndelegate-only: yes\n---\n## Goals\n\n- A\n",
            ),
            ("commands/broken.md", "---\nnext: [\n---\n## Goals\n\n- A\n"),
            ("autonomy-defaults.yaml", edges),
        ],
        &[],
    );
    let shown: Vec<_> = (found.iter())
        .map(|(file, _, line, message)| (file.as_str(), *line, message.as_str()))
        .collect();
    assert_eq!(shown[0].0, "commands/broken.md");
    assert!(
        shown[0].2.starts_with("skipping: malformed frontmatter"),
        "{shown:?}"
    );
    assert_eq!(
        &shown[1..],
        [
            (
                "commands/odd.md",
                None,
                "\"delegate-only\" must be exactly true when present (got \"yes\"; treated as \
absent)"
            ),
            (
                "autonomy-defaults.yaml",
                Some(4),
                "unknown autonomy recommendation value \"sometimes\" for edge set:do → set:do \
(expected: chain, pause, default)"
            ),
            (
                "autonomy-defaults.yaml",
                Some(3),
                "unknown target command \"set:gone\" (in set:do)"
            ),
        ]
    );
}
