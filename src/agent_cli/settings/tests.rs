use super::rows::GROUPS;
use super::*;
use scramjet::agent::{McpOAuth, McpTransport, Set};

#[test]
fn each_row_is_under_one_heading() {
    let groups = GROUPS.iter().flat_map(|(_, rows)| *rows);
    let mut rows: Vec<_> = groups.chain(&APPEARANCE_ROWS).collect();
    let count = rows.len();
    rows.sort_by_key(|row| format!("{row:?}"));
    rows.dedup();
    assert_eq!(rows.len(), count);
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "scramjet-rs-settings-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn settings_with(scratch: &Scratch, text: &str) -> Settings {
    let path = scratch.0.join("settings.json");
    std::fs::write(&path, text).unwrap();
    Settings::read(Some(path))
}

#[test]
fn without_a_file_the_defaults_hold() {
    let scratch = Scratch::new("missing");
    let settings = Settings::read(Some(scratch.0.join("config/settings.json")));
    assert!(!settings.hide_thinking_block);
    assert_eq!(settings.double_escape, DoubleEscape::Tree);
    assert_eq!(settings.copy_on_select, cfg!(target_os = "macos"));
    assert_eq!(settings.tree_filter, Filter::Default);
    assert_eq!(settings.markdown_reads, MarkdownReads::Rendered);
    assert_eq!(settings.default_thinking_level, None);
    assert_eq!(settings.tools, DEFAULT_TOOLS);
    assert_eq!(settings.hide_credentials, HideCredentials::Never);
    assert_eq!(settings.steering_mode, Delivery::All);
    assert_eq!(settings.follow_up_mode, Delivery::OneAtATime);
    assert!(settings.skills.is_empty());
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
}

/// `tests/compatibility`'s settings, as earlier versions wrote them or users had them, read
/// with no warning, each key still one the reader takes: in its place, a value of no
/// setting's type is warned of, where a key no longer read would be passed over in silence
/// (the compatibility promise).
#[test]
fn earlier_versions_settings_are_read_as_they_were() {
    fn leaves(value: &Value, at: Vec<String>, found: &mut Vec<Vec<String>>) {
        match value {
            Value::Object(object) if !at.is_empty() || !object.is_empty() => {
                for (key, value) in object {
                    let mut path = at.clone();
                    path.push(key.clone());
                    leaves(value, path, found);
                }
            }
            _ => found.push(at),
        }
    }
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let path = entry.unwrap().path();
            let target = to.join(path.file_name().unwrap());
            match path.is_dir() {
                true => copy(&path, &target),
                false => drop(std::fs::copy(&path, &target).unwrap()),
            }
        }
    }
    let fixtures =
        PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("tests/compatibility");
    let scratch = Scratch::new("compatibility");
    for version in std::fs::read_dir(&fixtures).unwrap() {
        let version = version.unwrap().path();
        let path = version.join("config/scramjet/settings.json");
        let text = std::fs::read_to_string(&path).unwrap();
        // Laid out as the fixture is, for the paths its settings give relative to their file.
        let laid = scratch.0.join(version.file_name().unwrap());
        std::fs::create_dir_all(laid.join("config/scramjet")).unwrap();
        if version.join("packages").is_dir() {
            copy(&version.join("packages"), &laid.join("packages"));
        }
        let read = |text: &str| {
            let path = laid.join("config/scramjet/settings.json");
            std::fs::write(&path, text).unwrap();
            Settings::read(Some(path))
        };
        let settings = read(&text);
        assert!(
            settings.warnings.is_empty(),
            "{}: {:?}",
            path.display(),
            settings.warnings
        );
        let document: Value = serde_json::from_str(&text).unwrap();
        let mut found = Vec::new();
        leaves(&document, Vec::new(), &mut found);
        for leaf in found {
            let mut changed = document.clone();
            let mut value = &mut changed;
            for key in &leaf {
                value = &mut value[key];
            }
            *value = serde_json::json!([["no setting's type"]]);
            let read = read(&changed.to_string());
            assert!(
                !read.warnings.is_empty(),
                "{}: {leaf:?} is not read",
                path.display()
            );
        }
    }
}

/// `docs/guide/settings.md` keeps to what is read: each key its tables list, given a value of
/// no setting's type, is warned of by its name, and each name and value the reader takes is
/// in the page's code.
#[test]
fn the_settings_reference_lists_what_is_read() {
    let reference = include_str!("../../../docs/guide/settings.md");
    let keys: Vec<&str> = (reference.lines())
        .filter_map(|line| line.strip_prefix("| `")?.split_once('`'))
        .map(|(key, _)| key)
        .collect();
    assert!(keys.len() > 60, "{keys:?}");
    let scratch = Scratch::new("reference");
    for key in &keys {
        let mut value = json!([["no setting's type"]]);
        for part in key.rsplit('.') {
            value = json!({ part: value });
        }
        let settings = settings_with(&scratch, &value.to_string());
        let named = |warning: &String| {
            warning.contains(&format!(": {key} ")) || warning.contains(&format!(": {key}:"))
        };
        assert!(
            settings.warnings.iter().any(named),
            "{key}: {:?}",
            settings.warnings
        );
    }
    let shown: std::collections::HashSet<&str> = (reference.split('`').skip(1).step_by(2))
        .flat_map(|code| code.split(|c: char| !(c.is_ascii_alphanumeric() || "_-".contains(c))))
        .collect();
    let source = include_str!("../settings.rs");
    let between = |from: &str, to: &str| {
        let start = source.find(from).unwrap();
        &source[start..][..source[start..].find(to).unwrap()]
    };
    let mcp = include_str!("mcp.rs");
    let mcp_source = &mcp[mcp.find("fn mcp_server(").unwrap()..];
    let mcp_source = &mcp_source[..mcp_source.find("\n}\n").unwrap()];
    let reader = [
        between(
            "    fn apply(&mut self, object",
            "    pub(super) fn allow_write(",
        ),
        between("    fn apply_retry(", "\n    }\n"),
        mcp_source,
        between("fn command_sets(", "\n}\n"),
        between("const LAYOUT_KEYS", "];\n"),
    ];
    let literal = regex::Regex::new(r#""([A-Za-z_][A-Za-z0-9_.-]*)""#).unwrap();
    let mut taken: Vec<&str> = (reader.iter())
        .flat_map(|code| literal.captures_iter(code))
        .map(|found| found.get(1).unwrap().as_str())
        .flat_map(|name| name.split('.'))
        .collect();
    taken.extend(SWITCHES.iter().flat_map(|switch| switch.key.split('.')));
    for choice in &CHOICES {
        taken.extend(choice.key.split('.'));
        taken.extend(choice.names.iter().map(|(name, _)| *name));
    }
    taken.extend(Design::ALL.map(Design::name));
    taken.extend(Banner::ALL.map(Banner::name));
    taken.extend(Bottom::ALL.map(Bottom::name));
    taken.extend(Animation::ALL.map(Animation::name));
    taken.extend(Filter::CYCLE.map(Filter::setting));
    taken.extend(Chains::CYCLE.map(Chains::setting));
    taken.extend(LEVELS.into_iter().chain(CODING_TOOLS).chain(HARNESS_TOOLS));
    let missing: Vec<_> = (taken.iter())
        .filter(|name| !shown.contains(*name))
        .collect();
    assert!(
        missing.is_empty(),
        "not in the settings reference: {missing:?}"
    );
}

#[test]
fn claude_codes_hooks_are_read_with_one_warning_for_what_does_not_run() {
    let scratch = Scratch::new("hooks");
    assert!(settings_with(&scratch, "{}").hooks.is_empty());
    let settings = settings_with(
        &scratch,
        r#"{"hooks": {"PostToolUse": [{"matcher": "Write|Edit", "hooks": [{"type": "command", "command": "cargo fmt"}]}],
            "TaskCreated": [{"hooks": [{"type": "command", "command": "notify-send hi"}]}],
            "PostToolBatch": [{"hooks": [{"type": "command", "command": "true"}]}]}}"#,
    );
    assert!(!settings.hooks.is_empty());
    assert_eq!(settings.warnings.len(), 1, "{:?}", settings.warnings);
    assert!(
        settings.warnings[0]
            .ends_with(": Scramjet does not run PostToolBatch and TaskCreated hooks; skipped"),
        "{:?}",
        settings.warnings
    );
}

#[test]
fn a_mistyped_key_is_warned_of_with_the_one_meant() {
    let scratch = Scratch::new("mistyped");
    let settings = settings_with(
        &scratch,
        r#"{"defaultModle": "m", "Theme": "t", "hide_credentials": "always",
                "compaction": {"reserveToken": 1}, "retry": {"provider": {"maxRetryDelay": 1}},
                "sandbox": {"mod": "read-only", "filesystem": {"alowWrite": []},
                    "subagents": {"filesystem": {"denyReads": []}}},
                "requestLimits": {}, "$schema": "x", "model": "m"}"#,
    );
    let mut warnings: Vec<_> = (settings.warnings.iter())
        .map(|warning| warning.split_once(": ").unwrap().1)
        .collect();
    warnings.sort();
    assert_eq!(
        warnings,
        [
            "Theme is not read; did you mean theme?",
            "compaction.reserveToken is not read; did you mean compaction.reserveTokens?",
            "defaultModle is not read; did you mean defaultModel?",
            "hide_credentials is not read; did you mean hideCredentials?",
            "retry.provider.maxRetryDelay is not read; did you mean \
                 retry.provider.maxRetryDelayMs?",
            "sandbox.filesystem.alowWrite is not read; did you mean \
                 sandbox.filesystem.allowWrite?",
            "sandbox.mod is not read; did you mean sandbox.mode?",
            "sandbox.subagents.filesystem.denyReads is not read; did you mean \
                 sandbox.subagents.filesystem.denyRead?",
        ]
    );
    // Scramjet 1's keys, read there and not here, pass as they are.
    let scramjet_1 = settings_with(
        &scratch,
        r#"{"quietStartup": true, "transport": "sse", "editorPaddingX": 1,
                "thinkingBudgets": {}, "terminal": {"showImages": true, "imageWidthCells": 60},
                "markdown": {"codeBlockIndent": "  "}, "extensions": [], "prompts": [],
                "retry": {"provider": {"timeoutMs": 1, "maxRetries": 1}, "maxDelayMs": 1}}"#,
    );
    assert!(scramjet_1.warnings.is_empty(), "{:?}", scramjet_1.warnings);
    let reference = include_str!("../../../docs/guide/settings.md");
    for key in (reference.lines())
        .filter_map(|line| line.strip_prefix("| `")?.split_once('`'))
        .map(|(key, _)| key)
    {
        let (at, last) = key.rsplit_once('.').unwrap_or(("", key));
        let known = KEYS.iter().find(|(object, _)| *object == at);
        assert!(known.is_some_and(|(_, keys)| keys.contains(&last)), "{key}");
    }
}

#[test]
fn the_sandbox_settings_take_codexs_modes_and_a_network_switch() {
    let scratch = Scratch::new("sandbox");
    let default = settings_with(&scratch, "{}");
    assert_eq!((default.sandbox, default.sandbox_network), (None, true));
    for (value, mode) in [
        ("read-only", Some(SandboxMode::ReadOnly)),
        ("workspace-write", Some(SandboxMode::WorkspaceWrite)),
        ("danger-full-access", None),
    ] {
        let text = format!(r#"{{"sandbox": "{value}", "sandboxNetwork": false}}"#);
        let settings = settings_with(&scratch, &text);
        assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
        assert_eq!((settings.sandbox, settings.sandbox_network), (mode, false));
    }
    for (launcher, expected) in [
        ("wrap-bwrap", Some(PathBuf::from("wrap-bwrap"))),
        ("bin/wrap", Some(scratch.0.join("bin/wrap"))),
        ("~/wrap", Some(std::env::home_dir().unwrap().join("wrap"))),
    ] {
        let text = format!(r#"{{"sandbox": {{"launcher": "{launcher}"}}}}"#);
        let settings = settings_with(&scratch, &text);
        assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
        assert_eq!(settings.sandbox_launcher, expected);
    }
    let wrong = settings_with(&scratch, r#"{"sandbox": {"launcher": ["bwrap"]}}"#);
    assert_eq!(wrong.sandbox_launcher, None);
    assert!(wrong.warnings[0].ends_with("sandbox.launcher must be a program; ignored"));
    let wrong = settings_with(&scratch, r#"{"sandbox": true, "sandboxNetwork": "no"}"#);
    assert_eq!((wrong.sandbox, wrong.sandbox_network), (None, true));
    assert_eq!(wrong.warnings.len(), 2, "{:?}", wrong.warnings);

    // A rooted path is taken from the settings file's directory, on its drive on Windows.
    let absolute = |path: &str| scramjet::os::join(&scratch.0, path);
    let object = settings_with(
        &scratch,
        r#"{"sandboxNetwork": true, "blockReadsOutsideWorkingDirectories": true,
                "sandbox": {"mode": "read-only", "network": false,
                "filesystem": {"allowWrite": ["~/scratch", "own"], "writable_roots": ["/w"],
                    "denyRead": ["~/notes/private", "/abs"], "allowRead": ["~/notes/private/ok"]}}}"#,
    );
    assert!(object.warnings.is_empty(), "{:?}", object.warnings);
    assert_eq!(object.sandbox, Some(SandboxMode::ReadOnly));
    assert!(!object.sandbox_network);
    let home = std::env::home_dir().unwrap();
    assert_eq!(
        object.allow_write(),
        [home.join("scratch"), scratch.0.join("own"), absolute("/w")]
    );
    assert_eq!(
        object.reads(),
        scramjet::agent::Reads {
            deny: vec![home.join("notes/private"), absolute("/abs")],
            allow: vec![home.join("notes/private/ok")],
            reach: Reach::Project,
        }
    );
    let wrong = settings_with(
        &scratch,
        r#"{"sandbox": {"mode": "rw", "network": 1, "filesystem": {"denyRead": "~"}},
                "permissions": {"blockReadsOutsideWorkingDirectories": "yes"}}"#,
    );
    assert_eq!(wrong.sandbox, None);
    assert!(wrong.reads().deny.is_empty());
    let wrong: Vec<&str> = (wrong.warnings.iter())
        .map(|warning| warning.rsplit(": ").next().unwrap())
        .collect();
    assert_eq!(wrong.len(), 4, "{wrong:?}");

    // Subagents take each list from the main agent unless they give their own.
    let main = object.reads();
    assert_eq!(
        object.subagents(),
        scramjet::agent::Subagents {
            network: false,
            reads: main.clone(),
            ..Default::default()
        }
    );
    let own = settings_with(
        &scratch,
        r#"{"permissions": {"blockReadsOutsideWorkingDirectories": true},
                "sandbox": {"filesystem": {"denyRead": ["/main"], "allowRead": ["/main/ok"]},
                "subagents": {"network": true, "blockReadsOutsideWorkingDirectories": false,
                    "filesystem": {"denyRead": ["/child"]}}}}"#,
    );
    assert!(own.warnings.is_empty(), "{:?}", own.warnings);
    assert_eq!(own.reads().deny, [absolute("/main")]);
    assert_eq!(own.reads().reach, Reach::Project);
    assert_eq!(
        own.subagents(),
        scramjet::agent::Subagents {
            network: true,
            reads: scramjet::agent::Reads {
                deny: vec![absolute("/child")],
                allow: vec![absolute("/main/ok")],
                reach: Reach::Everything,
            },
            ..Default::default()
        }
    );
    let writers = settings_with(
        &scratch,
        r#"{"sandbox": {"subagents": {"mode": "workspace-write",
                "filesystem": {"allowWrite": ["/w"], "writable_roots": ["own"]}}}}"#,
    );
    assert!(writers.warnings.is_empty(), "{:?}", writers.warnings);
    let subagents = writers.subagents();
    assert_eq!(subagents.mode, SandboxMode::WorkspaceWrite);
    assert_eq!(subagents.writable, [absolute("/w"), scratch.0.join("own")]);
    let wrong = settings_with(
        &scratch,
        r#"{"sandbox": {"subagents": {"network": "yes", "mode": "rw",
                "filesystem": {"allowRead": "~", "allowWrite": "/w"}}}}"#,
    );
    assert_eq!(wrong.subagents(), scramjet::agent::Subagents::default());
    assert_eq!(wrong.warnings.len(), 4, "{:?}", wrong.warnings);
    let off = settings_with(&scratch, r#"{"sandbox": {"subagents": {"mode": "off"}}}"#);
    assert_eq!(off.subagents().mode, SandboxMode::ReadOnly);
    assert!(
        off.warnings[0].ends_with("subagents always run in a sandbox; ignored"),
        "{:?}",
        off.warnings
    );
    let wrong = settings_with(&scratch, r#"{"sandbox": {"subagents": []}}"#);
    assert!(
        wrong.warnings[0].ends_with("sandbox.subagents must be an object; ignored"),
        "{:?}",
        wrong.warnings
    );
}

#[test]
fn the_sandbox_saved_as_the_default_keeps_the_files_other_keys_and_old_shapes_go() {
    let scratch = Scratch::new("sandbox-saved");
    let path = scratch.0.join("settings.json");
    let text = r#"{"sandbox": "read-only", "sandboxNetwork": false,
            "permissions": {"blockReadsOutsideWorkingDirectories": true}}"#;
    let mut settings = settings_with(&scratch, text);
    assert_eq!(settings.reach(), Reach::Project);
    settings.set_reach(Reach::Minimal);
    let saved = |settings: &mut Settings, mode, network| {
        settings.save_sandbox_defaults(mode, network).unwrap();
        serde_json::from_str::<Value>(&std::fs::read_to_string(&path).unwrap()).unwrap()
    };
    assert_eq!(
        saved(&mut settings, Some(SandboxMode::WorkspaceWrite), false),
        json!({"sandbox": {"mode": "workspace-write", "network": false},
            BLOCK_READS: "minimal"})
    );
    let read = settings_with(&scratch, &std::fs::read_to_string(&path).unwrap());
    assert_eq!(read.reach, Reach::Minimal);
    assert_eq!(read.sandbox, Some(SandboxMode::WorkspaceWrite));
    assert!(!read.sandbox_network);
    // The launcher and Codex's writable_roots are kept, the latter as allowWrite.
    let text = r#"{"theme": "x", "sandbox": {"launcher": "bwrap-wrapper",
            "filesystem": {"writable_roots": ["~/cache"], "denyRead": ["notes"]}}}"#;
    std::fs::write(&path, text).unwrap();
    let mut settings = settings_with(&scratch, text);
    assert_eq!(
        saved(&mut settings, None, true),
        json!({"theme": "x", BLOCK_READS: false, "sandbox": {
            "launcher": "bwrap-wrapper", "mode": "off", "network": true,
            "filesystem": {"allowWrite": ["~/cache"], "denyRead": ["notes"]}}})
    );
}

#[test]
fn sandbox_lists_change_for_the_session_and_subagents_take_a_copy_once_they_differ() {
    let scratch = Scratch::new("sandbox-lists");
    let path = scratch.0.join("settings.json");
    let mut settings = settings_with(
        &scratch,
        r#"{"sandbox": {"filesystem": {"denyRead": ["notes"]}}}"#,
    );
    let notes = scratch.0.join("notes");
    let secret = scratch.0.join("secret");
    assert_eq!(
        settings.listed(false, PathList::Hidden),
        Some(vec![notes.clone()])
    );
    assert_eq!(settings.listed(true, PathList::Hidden), None);
    assert!(settings.add_listed(false, PathList::Hidden, &secret));
    assert!(!settings.add_listed(false, PathList::Hidden, &secret));
    assert_eq!(settings.reads().deny, [notes.clone(), secret.clone()]);
    // Unsaved until saved.
    assert!(!std::fs::read_to_string(&path).unwrap().contains("secret"));
    assert_eq!(
        settings.subagents().reads.deny,
        [notes.clone(), secret.clone()]
    );
    // A list of subagents' own starts as the main agent's, then goes its way.
    assert!(settings.remove_listed(true, PathList::Hidden, &notes));
    assert_eq!(
        settings.subagents().reads.deny,
        std::slice::from_ref(&secret)
    );
    assert_eq!(settings.reads().deny, [notes.clone(), secret.clone()]);
    assert!(!settings.remove_listed(true, PathList::Hidden, &notes));
    settings.set_subagent_policy(SandboxMode::WorkspaceWrite, true, Some(Reach::Project));
    assert!(settings.add_listed(true, PathList::Writable, &scratch.0));
    settings.save_sandbox_defaults(None, true).unwrap();
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let shown = |path: &Path| shortened(&path.to_string_lossy());
    assert_eq!(
        saved["sandbox"]["filesystem"]["denyRead"],
        json!(["notes", shown(&secret)])
    );
    assert_eq!(
        saved["sandbox"]["subagents"],
        json!({"mode": "workspace-write", "network": true, BLOCK_READS: true,
            "filesystem": {"allowWrite": [shown(&scratch.0)], "denyRead": [shown(&secret)]}})
    );
    // Back to the main agent's list, which is then saved as none of their own.
    settings.own_list(PathList::Hidden, false);
    assert_eq!(settings.subagents().reads.deny, [notes, secret]);
    settings.save_sandbox_defaults(None, true).unwrap();
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert!(
        saved["sandbox"]["subagents"]["filesystem"]
            .get("denyRead")
            .is_none()
    );
}

#[test]
fn retry_takes_scramjets_keys_and_retries_given_stay_over_them() {
    let scratch = Scratch::new("retry");
    let defaults = settings_with(&scratch, "{}");
    assert_eq!(defaults.retries(), Retries::default());
    let mut settings = settings_with(
        &scratch,
        r#"{"retry": {"maxRetries": 5, "baseDelayMs": 500,
                "provider": {"maxRetryDelayMs": 0, "timeoutMs": 9}}}"#,
    );
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    let expected = Retries {
        attempts: 5,
        delay: Duration::from_millis(500),
        max_wait: None,
        shared: true,
    };
    assert_eq!(settings.retries(), expected);
    settings.retries_given = Some(1);
    let given = Retries {
        attempts: 1,
        ..expected
    };
    assert_eq!(settings.retries(), given);
    settings.reload();
    assert_eq!(settings.retries(), given);
    let older = settings_with(
        &scratch,
        r#"{"retry": {"enabled": false, "maxDelayMs": 9000}}"#,
    );
    let older = older.retries();
    assert_eq!(
        (older.attempts, older.max_wait, older.shared),
        (0, Some(Duration::from_secs(9)), false)
    );
    let wrong = settings_with(
        &scratch,
        r#"{"retry": {"enabled": 1, "maxRetries": -1, "baseDelayMs": 2147483648,
                "provider": {"maxRetryDelayMs": "1"}}}"#,
    );
    assert_eq!(wrong.retries(), Retries::default());
    let path = shown(&scratch.0.join("settings.json"));
    let number = |key: &str, max: u64| {
        format!("{path}: retry.{key} must be a whole number from 0 to {max}; ignored")
    };
    assert_eq!(
        wrong.warnings,
        [
            number("maxRetries", u32::MAX.into()),
            number("baseDelayMs", 2_147_483_647),
            number("provider.maxRetryDelayMs", 2_147_483_647),
            format!("{path}: retry.enabled must be true or false; ignored"),
        ]
    );
    let not_object = settings_with(&scratch, r#"{"retry": 3}"#);
    assert_eq!(
        not_object.warnings,
        [format!("{path}: retry must be an object; ignored")]
    );
}

#[test]
fn images_take_scramjets_keys_and_name_wrong_ones() {
    let scratch = Scratch::new("images");
    let defaults = settings_with(&scratch, "{}");
    assert_eq!(
        (defaults.resize_images, defaults.block_images),
        (true, false)
    );
    let mut settings = settings_with(
        &scratch,
        r#"{"images": {"autoResize": false, "blockImages": true, "showImages": false}}"#,
    );
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    assert_eq!(
        (settings.resize_images, settings.block_images),
        (false, true)
    );
    settings.reload();
    assert_eq!(
        (settings.resize_images, settings.block_images),
        (false, true)
    );
    let path = shown(&scratch.0.join("settings.json"));
    let wrong = settings_with(
        &scratch,
        r#"{"images": {"autoResize": "no", "blockImages": 1}}"#,
    );
    assert_eq!((wrong.resize_images, wrong.block_images), (true, false));
    assert_eq!(
        wrong.warnings,
        [
            format!("{path}: images.autoResize must be true or false; ignored"),
            format!("{path}: images.blockImages must be true or false; ignored"),
        ]
    );
    let wrong = settings_with(&scratch, r#"{"images": true}"#);
    assert_eq!(
        wrong.warnings,
        [format!("{path}: images must be an object; ignored")]
    );
}

#[test]
fn the_changelog_settings_take_scramjets_keys() {
    let scratch = Scratch::new("changelog");
    let settings = settings_with(&scratch, "{}");
    assert!(!settings.collapse_changelog);
    assert_eq!(settings.last_changelog_version, None);
    let settings = settings_with(
        &scratch,
        r#"{"collapseChangelog": true, "lastChangelogVersion": "0.9.0"}"#,
    );
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    assert!(settings.collapse_changelog);
    assert_eq!(settings.last_changelog_version.as_deref(), Some("0.9.0"));
    let path = shown(&scratch.0.join("settings.json"));
    let wrong = settings_with(&scratch, r#"{"lastChangelogVersion": 9}"#);
    assert_eq!(wrong.last_changelog_version, None);
    assert_eq!(
        wrong.warnings,
        [format!(
            "{path}: lastChangelogVersion must be a version; ignored"
        )]
    );
}

#[test]
fn retaining_the_transcript_takes_scramjets_key() {
    let scratch = Scratch::new("retain-transcript");
    assert!(!settings_with(&scratch, "{}").retain_transcript);
    let settings = settings_with(&scratch, r#"{"retainTranscriptOnExit": true}"#);
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    assert!(settings.retain_transcript);
    let path = shown(&scratch.0.join("settings.json"));
    let wrong = settings_with(&scratch, r#"{"retainTranscriptOnExit": "yes"}"#);
    assert!(!wrong.retain_transcript);
    assert_eq!(
        wrong.warnings,
        [format!(
            "{path}: retainTranscriptOnExit must be true or false; ignored"
        )]
    );
}

#[test]
fn terminal_progress_takes_claude_codes_key_below_scramjets() {
    let scratch = Scratch::new("terminal-progress-claude");
    assert!(settings_with(&scratch, r#"{"terminalProgressBarEnabled": true}"#).terminal_progress);
    assert!(!settings_with(&scratch, r#"{"terminalProgressBarEnabled": false}"#).terminal_progress);
    let both =
        r#"{"terminalProgressBarEnabled": true, "terminal": {"showTerminalProgress": false}}"#;
    assert!(!settings_with(&scratch, both).terminal_progress);
}

#[test]
fn progress_is_on_by_default_only_in_terminals_known_to_show_it() {
    let with = |vars: &[(&str, &str)]| {
        let vars: Vec<(String, String)> = (vars.iter())
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect();
        shows_progress(move |name| {
            (vars.iter())
                .find(|(given, _)| given == name)
                .map(|(_, value)| value.clone())
        })
    };
    assert!(with(&[("WT_SESSION", "5f1c")]));
    assert!(with(&[("ConEmuPID", "1234")]));
    assert!(!with(&[
        ("WT_SESSION", "5f1c"),
        ("TMUX", "/tmp/tmux-1/default,1,0")
    ]));
    let program =
        |name, version| with(&[("TERM_PROGRAM", name), ("TERM_PROGRAM_VERSION", version)]);
    assert!(program("ghostty", "1.2.0"));
    assert!(program("ghostty", "1.10.1-dev+abc"));
    assert!(!program("ghostty", "1.1.3"));
    assert!(program("iTerm.app", "3.6.6beta1"));
    assert!(!program("iTerm.app", "3.6.5"));
    assert!(!program("iTerm.app", ""));
    assert!(!program("WezTerm", "20240203"));
    assert!(!with(&[("TERM_PROGRAM", "ghostty")]));
    assert!(!with(&[]));
}

#[test]
fn terminal_progress_takes_scramjets_key_beside_its_image_ones() {
    let scratch = Scratch::new("terminal-progress");
    let by_default = shows_progress(|name| std::env::var(name).ok());
    assert_eq!(settings_with(&scratch, "{}").terminal_progress, by_default);
    let settings = settings_with(
        &scratch,
        r#"{"terminal": {"showTerminalProgress": true, "showImages": false, "imageWidthCells": 40}}"#,
    );
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    assert!(settings.terminal_progress);
    let path = shown(&scratch.0.join("settings.json"));
    let wrong = settings_with(&scratch, r#"{"terminal": {"showTerminalProgress": "on"}}"#);
    assert_eq!(wrong.terminal_progress, by_default);
    assert_eq!(
        wrong.warnings,
        [format!(
            "{path}: terminal.showTerminalProgress must be true or false; ignored"
        )]
    );
    let wrong = settings_with(&scratch, r#"{"terminal": true}"#);
    assert_eq!(
        wrong.warnings,
        [format!("{path}: terminal must be an object; ignored")]
    );
}

#[test]
fn compaction_takes_scramjets_keys_and_names_wrong_ones() {
    let scratch = Scratch::new("compaction");
    let defaults = settings_with(&scratch, "{}");
    assert_eq!(defaults.compacting, Compacting::default());
    let mut settings = settings_with(
        &scratch,
        r#"{"compaction": {"enabled": false, "reserveTokens": 8000, "keepRecentTokens": 0},
                "branchSummary": {"reserveTokens": 4000}}"#,
    );
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    let expected = Compacting {
        automatic: false,
        reserve: 8000,
        keep_recent: 0,
        branch_reserve: 4000,
    };
    assert_eq!(settings.compacting, expected);
    settings.reload();
    assert_eq!(settings.compacting, expected);
    let wrong = settings_with(
        &scratch,
        r#"{"compaction": {"enabled": "no", "reserveTokens": -1, "keepRecentTokens": 1.5},
                "branchSummary": {"reserveTokens": "4000"}}"#,
    );
    assert_eq!(wrong.compacting, Compacting::default());
    let path = shown(&scratch.0.join("settings.json"));
    let tokens = |key: &str| format!("{path}: {key} must be a whole number of tokens; ignored");
    assert_eq!(
        wrong.warnings,
        [
            format!("{path}: compaction.enabled must be true or false; ignored"),
            tokens("branchSummary.reserveTokens"),
            tokens("compaction.reserveTokens"),
            tokens("compaction.keepRecentTokens"),
        ]
    );
    let not_object = settings_with(&scratch, r#"{"compaction": true}"#);
    assert_eq!(
        not_object.warnings,
        [format!("{path}: compaction must be an object; ignored")]
    );
}

#[test]
fn layout_takes_scramjets_keys_within_their_ranges() {
    let scratch = Scratch::new("layout");
    assert_eq!(settings_with(&scratch, "{}").layout, Layout::default());
    let settings = settings_with(
        &scratch,
        r#"{"scrollWheelStep": 7.9, "editorMaxHeightPercent": 50, "autocompleteMaxVisible": 12}"#,
    );
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    let expected = Layout {
        wheel_step: 7,
        editor_share: 50,
        completion_rows: 12,
    };
    assert_eq!(settings.layout, expected);
    // As Scramjet's, numbers past either end are taken as that end.
    let outside = settings_with(
        &scratch,
        r#"{"scrollWheelStep": 0, "editorMaxHeightPercent": 90, "autocompleteMaxVisible": -4}"#,
    );
    assert!(outside.warnings.is_empty(), "{:?}", outside.warnings);
    let ends = Layout {
        wheel_step: 1,
        editor_share: 50,
        completion_rows: 3,
    };
    assert_eq!(outside.layout, ends);
    let wrong = settings_with(
        &scratch,
        r#"{"scrollWheelStep": "3", "editorMaxHeightPercent": null, "autocompleteMaxVisible": [5]}"#,
    );
    assert_eq!(wrong.layout, Layout::default());
    let path = shown(&scratch.0.join("settings.json"));
    assert_eq!(
        wrong.warnings,
        [
            format!("{path}: scrollWheelStep must be a number from 1 to 20; ignored"),
            format!("{path}: editorMaxHeightPercent must be a number from 10 to 50; ignored"),
            format!("{path}: autocompleteMaxVisible must be a number from 3 to 20; ignored"),
        ]
    );
}

#[test]
fn hide_credentials_says_which_turns_hide_them() {
    let scratch = Scratch::new("credentials");
    for (value, typed, unattended) in [
        ("unattended", false, true),
        ("always", true, true),
        ("never", false, false),
    ] {
        let settings = settings_with(&scratch, &format!(r#"{{"hideCredentials": "{value}"}}"#));
        assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
        let hides = settings.hide_credentials;
        assert_eq!((hides.hides(false), hides.hides(true)), (typed, unattended));
    }
    let wrong = settings_with(&scratch, r#"{"hideCredentials": true}"#);
    assert_eq!(wrong.hide_credentials, HideCredentials::Never);
    let path = shown(&scratch.0.join("settings.json"));
    assert_eq!(
        wrong.warnings,
        [format!(
            r#"{path}: hideCredentials must be "unattended", "always" or "never"; ignored"#
        )]
    );
}

#[test]
fn tools_lists_the_agents_tools_or_switches_them_as_codexs_table() {
    let scratch = Scratch::new("tools");
    let settings = settings_with(
        &scratch,
        r#"{"tools": ["read", "grep", "gerp", "bash", 3, "ls", "read", "find"]}"#,
    );
    assert_eq!(settings.tools, ["read", "grep", "bash", "ls", "find"]);
    assert!(settings.harness_off.is_empty());
    let path = shown(&scratch.0.join("settings.json"));
    assert_eq!(
        settings.warnings,
        [
            format!(r#"{path}: tools: "gerp" is not a tool; ignored"#),
            format!("{path}: tools: 3 is not a tool; ignored"),
        ]
    );
    let none = settings_with(&scratch, r#"{"tools": []}"#);
    assert!(none.tools.is_empty() && none.harness_off.is_empty());
    assert!(none.warnings.is_empty());
    let harness = settings_with(&scratch, r#"{"tools": ["read", "subagent"]}"#);
    assert_eq!(harness.tools, ["read"]);
    // A list limits only the built-in tools: the MCP tools stay, as Claude Code's.
    let off: Vec<&str> = (HARNESS_TOOLS.into_iter())
        .filter(|tool| !["subagent", MCP_SEARCH, MCP_CALL].contains(tool))
        .collect();
    assert_eq!(harness.harness_off, off);
    let mcp_off = settings_with(
        &scratch,
        r#"{"tools": {"mcp_search": false, "mcp_call": false}}"#,
    );
    assert_eq!(mcp_off.harness_off, [MCP_SEARCH, MCP_CALL]);

    let switched = settings_with(
        &scratch,
        r#"{"tools": {"switch_scramjet_model": false, "bash": false, "delegate": false,
                "nope": false, "ls": "no"}}"#,
    );
    let mut tools = DEFAULT_TOOLS.to_vec();
    tools.retain(|tool| *tool != "bash");
    assert_eq!(switched.tools, tools);
    // Scramjet 1's `delegate` is no tool now.
    assert_eq!(switched.harness_off, ["switch_scramjet_model"]);
    assert_eq!(
        switched.warnings,
        [
            format!(r#"{path}: tools: "delegate" is not a tool; ignored"#),
            format!("{path}: tools: ls must be true or false; ignored"),
            format!(r#"{path}: tools: "nope" is not a tool; ignored"#),
        ]
    );
    let old = settings_with(
        &scratch,
        r#"{"tools": ["read", "suggest_scramjet_next_steps"]}"#,
    );
    assert!(old.harness_off.is_empty(), "{:?}", old.harness_off);
    assert_eq!(
        old.warnings,
        [format!(
            r#"{path}: tools: "suggest_scramjet_next_steps" is not a tool; ignored"#
        )]
    );
    assert_eq!(
        settings_with(&scratch, r#"{"tools": {}}"#).tools,
        DEFAULT_TOOLS
    );

    let wrong = settings_with(&scratch, r#"{"tools": "read,grep"}"#);
    assert_eq!(wrong.tools, DEFAULT_TOOLS);
    assert_eq!(
        wrong.warnings,
        [format!(
            "{path}: tools must be a list of tool names, or an object of tool names to true \
or false; ignored"
        )]
    );
}

#[test]
fn reads_scramjets_keys() {
    let scratch = Scratch::new("keys");
    let settings = settings_with(
        &scratch,
        r#"{"hideThinkingBlock": true, "doubleEscapeAction": "fork",
                "branchSummary": {"reserveTokens": 1, "skipPrompt": true},
                "defaultThinkingLevel": "off", "theme": "pi-light", "treeFilterMode": "labeled-only",
                "resumeChains": "folded", "steeringMode": "one-at-a-time", "followUpMode": "all",
                "markdown": {"toolDisplay": "source"}, "copyOnSelect": true,
                "copyMarkdown": false, "claudeCode": {"skills": true, "plugins": true}}"#,
    );
    assert!(settings.copy_on_select);
    assert!(!settings.copy_markdown);
    let claude = settings.claude_code;
    assert!(claude.skills && claude.plugins);
    assert!(!claude.commands && !claude.instructions && !claude.agents);
    assert_eq!(settings.tree_filter, Filter::Labeled);
    assert_eq!(settings.resume_chains, Chains::Folded);
    assert_eq!(settings.markdown_reads, MarkdownReads::Source);
    assert_eq!(settings.theme.as_deref(), Some("pi-light"));
    assert!(settings.hide_thinking_block);
    assert_eq!(settings.steering_mode, Delivery::OneAtATime);
    assert_eq!(settings.follow_up_mode, Delivery::All);
    assert_eq!(settings.double_escape, DoubleEscape::Fork);
    assert_eq!(settings.default_thinking_level.as_deref(), Some("none"));
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    let none = settings_with(&scratch, r#"{"doubleEscapeAction": "none"}"#);
    assert_eq!(none.double_escape, DoubleEscape::Nothing);
}

#[test]
#[cfg_attr(windows, ignore = "expands $HOME, which Windows does not set")]
fn mcp_servers_are_read_as_claude_codes_entries() {
    let scratch = Scratch::new("mcp");
    let settings = settings_with(
        &scratch,
        r#"{"mcpServers": {
                "time": {"command": "uvx", "args": ["mcp-server-time"], "env": {"TZ": "UTC"}},
                "plain": {"type": "stdio", "command": "server"},
                "remote": {"type": "http", "url": "https://example.com/mcp",
                           "headers": {"Authorization": "Bearer ${SCRAMJET_RS_TEST_UNSET:-none}"}},
                "bare": {"url": "http://localhost:3001/mcp?home=${HOME}"},
                "home": {"command": "${HOME}/bin/server", "args": ["$HOME", "${HOME", "${1x}"]},
                "unset": {"type": "http", "url": "https://example.com/mcp",
                          "headers": {"X-Key": "${SCRAMJET_RS_TEST_UNSET}"}},
                "unsetarg": {"command": "${SCRAMJET_RS_TEST_UNSET_TOO}/server",
                             "args": ["${SCRAMJET_RS_TEST_UNSET}", "${HOME}"],
                             "env": {"KEY": "${SCRAMJET_RS_TEST_UNSET}"}},
                "old": {"type": "sse", "url": "https://example.com/sse"},
                "signed": {"url": "https://example.com/mcp",
                           "oauth": {"clientId": "abc", "callbackPort": 8080, "scopes": "read"}},
                "badport": {"url": "https://example.com/mcp", "oauth": {"callbackPort": 70000}},
                "plainmeta": {"url": "https://example.com/mcp",
                              "oauth": {"authServerMetadataUrl": "http://example.com/meta"}},
                "nowhere": {"type": "http"},
                "own": {"url": "https://example.com/mcp", "headers": {"Accept": "text/html"}},
                "nameless": {"args": ["x"]},
                "odd": {"command": "x", "args": [1]},
                "other": {"type": "websocket", "command": "x"}
            }}"#,
    );
    let home = std::env::var("HOME").unwrap();
    let program = |name: &str, command: &str, args: &[&str], env: &[(&str, &str)]| McpServer {
        name: name.to_owned(),
        transport: McpTransport::Program {
            command: command.to_owned(),
            args: args.iter().map(|arg| arg.to_string()).collect(),
            env: (env.iter())
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
        },
    };
    let http = |name: &str, url: &str, headers: &[(&str, &str)]| McpServer {
        name: name.to_owned(),
        transport: McpTransport::Http {
            url: url.to_owned(),
            headers: (headers.iter())
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
            oauth: McpOAuth::default(),
        },
    };
    let unset = |name: &str, variable: &str, entry: McpServer| McpServer {
        name: name.to_owned(),
        transport: McpTransport::Unset {
            variable: variable.to_owned(),
            entry: Box::new(entry.transport),
        },
    };
    assert_eq!(
        settings.mcp_servers,
        [
            http(
                "bare",
                &format!("http://localhost:3001/mcp?home={home}"),
                &[]
            ),
            program(
                "home",
                &format!("{home}/bin/server"),
                &["$HOME", "${HOME", "${1x}"],
                &[]
            ),
            program("plain", "server", &[], &[]),
            http(
                "remote",
                "https://example.com/mcp",
                &[("Authorization", "Bearer none")]
            ),
            http("signed", "https://example.com/mcp", &[]).with_oauth(McpOAuth {
                client_id: Some("abc".to_owned()),
                callback_port: Some(8080),
                metadata: None,
                scopes: Some("read".to_owned()),
            }),
            program("time", "uvx", &["mcp-server-time"], &[("TZ", "UTC")]),
            unset(
                "unset",
                "SCRAMJET_RS_TEST_UNSET",
                http("", "https://example.com/mcp", &[])
            ),
            unset(
                "unsetarg",
                "SCRAMJET_RS_TEST_UNSET_TOO",
                program(
                    "",
                    "${SCRAMJET_RS_TEST_UNSET_TOO}/server",
                    &["${SCRAMJET_RS_TEST_UNSET}", &home],
                    &[]
                )
            ),
        ]
    );
    let path = shown(&scratch.0.join("settings.json"));
    let warning = |name: &str, why: &str| format!("{path}: mcpServers: {name}: {why}; ignored");
    assert_eq!(
        settings.warnings,
        [
            warning("badport", "oauth: callbackPort must be a port number"),
            warning("nameless", "command must be the program to run"),
            warning("nowhere", "url must be the server's address"),
            warning("odd", "args must be a list of strings"),
            warning(
                "old",
                r#"the older HTTP with SSE transport is not supported; give the server's streamable HTTP address with "type": "http""#
            ),
            warning("other", r#"type must be "stdio" or "http""#),
            warning("own", "headers: Accept is set by the transport"),
            warning(
                "plainmeta",
                "oauth: authServerMetadataUrl must use https://"
            ),
        ]
    );
    let wrong = settings_with(&scratch, r#"{"mcpServers": ["time"]}"#);
    assert_eq!(
        wrong.warnings,
        [format!(
            "{path}: mcpServers must be an object of servers by name; ignored"
        )]
    );
}

#[test]
fn mcp_config_servers_are_over_the_settings_and_kept_at_reload() {
    let scratch = Scratch::new("mcp-config");
    let mut settings = settings_with(
        &scratch,
        r#"{"mcpServers": {"a": {"command": "a"}, "b": {"command": "b"}},
                "disabledMcpServers": ["b"]}"#,
    );
    let given = mcp_config(r#"{"mcpServers": {"b": {"command": "given"}}}"#, "--x");
    settings.set_run_mcp((given.unwrap(), false));
    let commands = |settings: &Settings| {
        (settings.mcp_servers.iter())
            .map(|server| match &server.transport {
                McpTransport::Program { command, .. } => command.clone(),
                McpTransport::Http { url, .. } => url.clone(),
                McpTransport::Unset { variable, .. } => format!("unset {variable}"),
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(commands(&settings), ["a", "given"]);
    assert!(settings.disabled_mcp_servers.is_empty());
    settings.reload();
    assert_eq!(commands(&settings), ["a", "given"]);
    settings.set_run_mcp((settings.run_mcp.0.clone(), true));
    settings.reload();
    assert_eq!(commands(&settings), ["given"]);
    settings.set_run_mcp((Vec::new(), true));
    assert!(settings.mcp_servers.is_empty());

    let unset = r#"{"mcpServers": {"c": {"command": "${SCRAMJET_RS_TEST_UNSET}"}}}"#;
    settings.set_run_mcp((mcp_config(unset, "--x").unwrap(), true));
    assert_eq!(commands(&settings), ["unset SCRAMJET_RS_TEST_UNSET"]);

    assert_eq!(
        mcp_config("{", "--x").unwrap_err(),
        "--x: not JSON: EOF while parsing an object at line 1 column 1"
    );
    assert_eq!(
        mcp_config(r#"{"a": {"command": "a"}}"#, "--x").unwrap_err(),
        r#"--x: needs "mcpServers", an object of servers by name, as .mcp.json has"#
    );
    assert_eq!(
        mcp_config(r#"{"mcpServers": {"a": {}}}"#, "--x").unwrap_err(),
        "--x: mcpServers: a: command must be the program to run"
    );
}

#[test]
fn environment_servers_are_files_as_in_path_or_json_and_warn_rather_than_stop() {
    let scratch = Scratch::new("mcp-environment");
    let write = |name: &str, text: &str| std::fs::write(scratch.0.join(name), text).unwrap();
    write(
        "one.json",
        r#"{"mcpServers": {"a": {"command": "one"}, "b": {"command": "b"}}}"#,
    );
    write("two.json", r#"{"mcpServers": {"a": {"command": "two"}}}"#);
    write("bad.json", r#"{"servers": {}}"#);
    let joined = std::env::join_paths(["one.json", "", "missing.json", "bad.json", "two.json"]);
    let mut warnings = Vec::new();
    let servers = mcp::environment_servers(&joined.unwrap(), &scratch.0, &mut warnings);
    let commands: Vec<_> = (servers.iter())
        .map(|server| match &server.transport {
            McpTransport::Program { command, .. } => format!("{} {command}", server.name),
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(commands, ["b b", "a two"]);
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(warnings[0].starts_with("SCRAMJET_MCP_CONFIG missing.json: "));
    assert!(warnings[0].ends_with("; ignored"));
    assert_eq!(
        warnings[1],
        r#"SCRAMJET_MCP_CONFIG bad.json: needs "mcpServers", an object of servers by name, as .mcp.json has; ignored"#
    );

    let json = r#" {"mcpServers": {"c": {"type": "http", "url": "https://c.test/mcp"}}}"#;
    let servers = mcp::environment_servers(json.as_ref(), &scratch.0, &mut warnings);
    assert_eq!(servers[0].name, "c");

    // Over the settings' server of its name, and a disabled one stays disabled.
    let mut settings = settings_with(
        &scratch,
        r#"{"mcpServers": {"a": {"command": "a"}}, "disabledMcpServers": ["a"]}"#,
    );
    settings.add_servers(mcp_config(r#"{"mcpServers": {"a": {"command": "env"}}}"#, "x").unwrap());
    assert_eq!(settings.mcp_servers.len(), 1);
    assert!(matches!(&settings.mcp_servers[0].transport,
        McpTransport::Program { command, .. } if command == "env"));
    assert_eq!(settings.disabled_mcp_servers, ["a"]);
}

#[test]
fn skills_and_themes_are_paths_from_home_or_the_settings_directory() {
    let scratch = Scratch::new("skills");
    let settings = settings_with(
        &scratch,
        r#"{"skills": ["~/.claude/skills", "~", "own", "/abs/one.md"], "themes": ["mine.json"]}"#,
    );
    let home = std::env::home_dir().unwrap();
    assert_eq!(
        settings.skills,
        [
            home.join(".claude/skills"),
            home.clone(),
            scratch.0.join("own"),
            // On Windows, on the settings file's drive.
            scratch.0.ancestors().last().unwrap().join("abs/one.md"),
        ]
    );
    // Shown with the platform's separators, and `~` alone without one after it.
    let displayed: Vec<String> = (settings.skills.iter().take(2))
        .map(|path| path.display().to_string())
        .collect();
    let claude = home.join(".claude").join("skills");
    assert_eq!(
        displayed,
        [claude.display(), home.display()].map(|path| path.to_string())
    );
    assert_eq!(settings.themes, [scratch.0.join("mine.json")]);
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    let wrong = settings_with(&scratch, r#"{"skills": "~/.claude/skills", "themes": {}}"#);
    assert!(wrong.skills.is_empty() && wrong.themes.is_empty());
    let path = shown(&scratch.0.join("settings.json"));
    assert_eq!(
        wrong.warnings,
        [
            format!("{path}: skills must be a list of files and directories; ignored"),
            format!("{path}: themes must be a list of files and directories; ignored"),
        ]
    );
}

#[test]
fn each_choice_shows_and_saves_the_value_it_sets() {
    let scratch = Scratch::new("choices");
    let mut settings = settings_with(&scratch, "{}");
    for choice in &CHOICES {
        for (at, (name, words)) in choice.names.iter().enumerate() {
            (choice.set)(&mut settings, at);
            assert_eq!(settings.shown(choice.row), *words, "{}", choice.key);
            let text = match choice.key.split_once('.') {
                Some((parent, key)) => json!({ parent: { key: name } }),
                None => json!({ choice.key: name }),
            };
            let read = settings_with(&scratch, &text.to_string());
            assert!(read.warnings.is_empty(), "{:?}", read.warnings);
            assert_eq!(read.shown(choice.row), *words, "{}", choice.key);
        }
    }
}

#[test]
fn a_wrong_value_is_named_and_keeps_its_default() {
    let scratch = Scratch::new("wrong");
    let settings = settings_with(
        &scratch,
        r#"{"hideThinkingBlock": "yes", "doubleEscapeAction": "tree", "defaultThinkingLevel": "hgih",
                "branchSummary": {"skipPrompt": 1}, "followUpMode": "each", "treeFilterMode": "user",
                "resumeChains": "tree", "markdown": {"toolDisplay": "raw"}, "theme": 1, "copyOnSelect": "on", "banner": "big", "bottom": "tall",
                "defaultShell": "zsh", "copyMarkdown": "no", "claudeCode": {"agents": "yes"}}"#,
    );
    assert_eq!(settings.claude_code, ClaudeCode::default());
    assert_eq!(settings.banner, Banner::Header);
    assert_eq!(settings.bottom, Bottom::Bar);
    assert_eq!(settings.copy_on_select, cfg!(target_os = "macos"));
    assert!(settings.copy_markdown);
    assert_eq!(settings.tree_filter, Filter::Default);
    assert_eq!(settings.resume_chains, Chains::Flat);
    assert_eq!(settings.theme, None);
    assert_eq!(settings.markdown_reads, MarkdownReads::Rendered);
    assert!(!settings.hide_thinking_block);
    assert_eq!(settings.default_shell, None);
    assert_eq!(settings.follow_up_mode, Delivery::OneAtATime);
    assert_eq!(settings.default_thinking_level, None);
    let path = shown(&scratch.0.join("settings.json"));
    assert_eq!(
        settings.warnings,
        [
            format!("{path}: hideThinkingBlock must be true or false; ignored"),
            format!("{path}: copyOnSelect must be true or false; ignored"),
            format!("{path}: copyMarkdown must be true or false; ignored"),
            format!("{path}: claudeCode.agents must be true or false; ignored"),
            format!(r#"{path}: markdown.toolDisplay must be "rendered" or "source"; ignored"#),
            format!(r#"{path}: followUpMode must be "all" or "one-at-a-time"; ignored"#),
            format!("{path}: branchSummary.skipPrompt must be true or false; ignored"),
            format!(
                r#"{path}: treeFilterMode must be "default", "no-tools", "user-only", "labeled-only", "all"; ignored"#
            ),
            format!(r#"{path}: resumeChains must be "flat", "threaded", "folded"; ignored"#),
            format!("{path}: theme must be a theme's name; ignored"),
            format!(r#"{path}: banner must be "plain", "header", "card", "logo"; ignored"#),
            format!(r#"{path}: bottom must be "pi", "boxed", "composer", "bar"; ignored"#),
            format!(
                r#"{path}: defaultThinkingLevel must be "off", "minimal", "low", "medium", "high", "xhigh", "max"; ignored"#
            ),
            format!(r#"{path}: defaultShell must be "bash", "powershell" or "cmd"; ignored"#),
        ]
    );
}

#[test]
fn a_reload_reads_the_file_afresh_and_keeps_the_settings_when_it_cannot() {
    let scratch = Scratch::new("reload");
    let mut settings = settings_with(
        &scratch,
        r#"{"hideThinkingBlock": true, "tools": ["read"], "skills": ["x"], "followUpMode": "each"}"#,
    );
    assert_eq!(settings.warnings.len(), 1);
    let path = scratch.0.join("settings.json");
    // Keys taken out go back to their defaults, and the old warnings go.
    std::fs::write(
        &path,
        r#"{"commandSets": ["sets/mach12"], "steeringMode": 1}"#,
    )
    .unwrap();
    settings.reload();
    assert!(!settings.hide_thinking_block);
    assert_eq!(settings.tools, DEFAULT_TOOLS);
    assert!(settings.skills.is_empty());
    assert_eq!(settings.command_sets, [scratch.0.join("sets/mach12")]);
    let shown_path = shown(&path);
    assert_eq!(
        settings.warnings,
        [format!(
            r#"{shown_path}: steeringMode must be "all" or "one-at-a-time"; ignored"#
        )]
    );
    std::fs::write(&path, r#"{"commandSets": ["#).unwrap();
    settings.reload();
    assert_eq!(settings.command_sets, [scratch.0.join("sets/mach12")]);
    assert_eq!(settings.warnings.len(), 1);
    assert!(
        (settings.warnings[0].starts_with(&shown_path))
            && settings.warnings[0].ends_with("; kept as they were"),
        "{:?}",
        settings.warnings
    );
    // Changes are still saved to that file.
    assert_eq!(settings.path.as_deref(), Some(path.as_path()));
}

#[test]
fn enabled_models_are_patterns_saved_in_order_and_left_out_for_all() {
    let scratch = Scratch::new("enabled-models");
    let mut settings = settings_with(&scratch, r#"{"enabledModels": "sonnet"}"#);
    assert!(settings.enabled_models.is_empty());
    let path = scratch.0.join("settings.json");
    assert_eq!(
        settings.warnings,
        [format!(
            "{}: enabledModels must be a list of model patterns; ignored",
            shown(&path)
        )]
    );
    std::fs::write(
        &path,
        r#"{"theme": "x", "enabledModels": ["sonnet:high", "gpt-*"]}"#,
    )
    .unwrap();
    settings.reload();
    assert_eq!(settings.enabled_models, ["sonnet:high", "gpt-*"]);
    let saved = || -> Value { serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap() };
    settings
        .set_enabled_models(vec!["b".into(), "a".into()])
        .unwrap();
    assert_eq!(saved(), json!({"theme": "x", "enabledModels": ["b", "a"]}));
    settings.set_enabled_models(Vec::new()).unwrap();
    assert_eq!(
        (saved(), settings.enabled_models.len()),
        (json!({"theme": "x"}), 0)
    );
}

#[test]
fn disabled_mcp_servers_are_names_saved_and_left_out_when_none() {
    let scratch = Scratch::new("disabled-mcp");
    let mut settings = settings_with(&scratch, r#"{"disabledMcpServers": "a"}"#);
    let path = scratch.0.join("settings.json");
    assert!(settings.disabled_mcp_servers.is_empty());
    assert_eq!(
        settings.warnings,
        [format!(
            "{}: disabledMcpServers must be a list of server names; ignored",
            shown(&path)
        )]
    );
    std::fs::write(&path, r#"{"disabledMcpServers": ["a"], "theme": "x"}"#).unwrap();
    settings.reload();
    assert_eq!(settings.disabled_mcp_servers, ["a"]);
    let saved = || -> Value { serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap() };
    settings
        .set_mcp_servers_disabled(&["b".to_owned()], true)
        .unwrap();
    assert_eq!(
        saved(),
        json!({"theme": "x", "disabledMcpServers": ["a", "b"]})
    );
    // A server --mcp-config gives in place of a disabled one stays disabled in the file.
    settings.with_servers(&[McpServer {
        name: "a".into(),
        transport: McpTransport::Http {
            url: "http://127.0.0.1:9/".into(),
            headers: Vec::new(),
            oauth: McpOAuth::default(),
        },
    }]);
    assert!(settings.disabled_mcp_servers == ["b"]);
    settings
        .set_mcp_servers_disabled(&["c".to_owned()], true)
        .unwrap();
    assert_eq!(
        saved(),
        json!({"theme": "x", "disabledMcpServers": ["a", "b", "c"]})
    );
    let all = ["a".to_owned(), "b".to_owned(), "c".to_owned()];
    settings.set_mcp_servers_disabled(&all, false).unwrap();
    assert_eq!(saved(), json!({"theme": "x"}));
}

#[test]
fn a_chosen_model_is_remembered_for_its_project_and_anywhere() {
    let scratch = Scratch::new("startup-model");
    let mut settings = settings_with(&scratch, r#"{"theme": "x"}"#);
    settings.recall = Some(scratch.0.join("state/last-used-models.json"));
    let (here, there) = (Path::new("/work/here"), Path::new("/work/there"));
    assert_eq!(settings.remembered_models(here), (None, None));
    settings
        .remember_model(here, Some("anthropic"), "claude-opus-5-5")
        .unwrap();
    settings
        .remember_model(there, Some("github-copilot"), "gpt-6-luna")
        .unwrap();
    let read =
        |path: &Path| -> Value { serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap() };
    let path = scratch.0.join("settings.json");
    assert_eq!(
        read(&path),
        json!({"theme": "x", "defaultProvider": "github-copilot", "defaultModel": "gpt-6-luna"})
    );
    let recall = scratch.0.join("state/last-used-models.json");
    assert_eq!(
        read(&recall),
        json!({"/work/here": "anthropic/claude-opus-5-5",
            "/work/there": "github-copilot/gpt-6-luna"})
    );
    // A later session reads both; another project only the model chosen anywhere.
    let mut later = Settings::read(Some(path.clone()));
    later.recall = Some(recall.clone());
    let anywhere = Some("github-copilot/gpt-6-luna".to_owned());
    assert_eq!(
        later.remembered_models(here),
        (
            Some("anthropic/claude-opus-5-5".to_owned()),
            anywhere.clone()
        )
    );
    assert_eq!(
        later.remembered_models(Path::new("/elsewhere")),
        (None, anywhere.clone())
    );
    // `global` starts every project with the model chosen anywhere.
    assert_eq!(later.shown(Row::StartupModel), "last chosen here");
    later.cycle(Row::StartupModel, false).unwrap();
    assert_eq!(later.shown(Row::StartupModel), "last chosen anywhere");
    assert_eq!(later.remembered_models(here), (None, anywhere));
    assert_eq!(read(&path)["startupModel"], "global");
    assert_eq!(
        Settings::read(Some(path.clone())).startup_model,
        StartupModel::Global
    );
    // A file that is not one is replaced by the next choice.
    std::fs::write(&recall, "[").unwrap();
    assert_eq!(later.remembered_models(there).0, None);
    later.cycle(Row::StartupModel, false).unwrap();
    // A model no provider offers has no provider; a `defaultModel` alone is as written.
    later.remember_model(there, None, "gpt-6-terra").unwrap();
    assert_eq!(read(&recall), json!({"/work/there": "gpt-6-terra"}));
    assert_eq!(
        later.remembered_models(there),
        (Some("gpt-6-terra".into()), Some("gpt-6-terra".into()))
    );
    assert_eq!(read(&path).get("defaultProvider"), None);
    let wrong = settings_with(&scratch, r#"{"defaultModel": "", "startupModel": "here"}"#);
    let shown_path = shown(&path);
    assert_eq!(
        (wrong.default_model, wrong.startup_model),
        (None, StartupModel::PerDirectory)
    );
    assert_eq!(
        wrong.warnings,
        [
            format!(r#"{shown_path}: startupModel must be "per-directory" or "global"; ignored"#),
            format!("{shown_path}: defaultModel must be a model's id; ignored"),
        ]
    );
}

#[test]
fn claude_codes_model_is_read_before_scramjets_names_and_saved_in_their_place() {
    let scratch = Scratch::new("claude-model");
    let here = Path::new("/work/here");
    let anywhere = |text: &str| settings_with(&scratch, text).remembered_models(here).1;
    let both = r#"{"defaultProvider": "p", "defaultModel": "m", "model": "sonnet"}"#;
    assert_eq!(anywhere(both).as_deref(), Some("sonnet"));
    assert_eq!(settings_with(&scratch, both).default_model_key(), "model");
    for (alias, pattern) in [
        ("opus[1m]", Some("opus")),
        ("claude-opus-5-5[1M]", Some("claude-opus-5-5")),
        ("best", Some("opus")),
        ("opusplan[1m]", Some("opus")),
        ("default", None),
        (
            "anthropic/claude-haiku-5-5",
            Some("anthropic/claude-haiku-5-5"),
        ),
    ] {
        let text = format!(r#"{{"defaultModel": "m", "model": "{alias}"}}"#);
        assert_eq!(anywhere(&text).as_deref(), pattern, "{alias}");
    }
    let wrong = settings_with(&scratch, r#"{"defaultModel": "m", "model": 5}"#);
    assert_eq!(wrong.remembered_models(here).1.as_deref(), Some("m"));
    assert_eq!(wrong.default_model_key(), "defaultModel");
    assert!(wrong.warnings[0].ends_with("model must be a model's id or alias; ignored"));
    // Choosing a model saves it as `model`, and the two keys that would disagree go.
    let mut settings = settings_with(&scratch, both);
    settings
        .remember_model(here, Some("anthropic"), "claude-opus-5-5")
        .unwrap();
    let path = scratch.0.join("settings.json");
    let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved, json!({"model": "anthropic/claude-opus-5-5"}));
    let later = Settings::read(Some(path));
    assert_eq!(
        later.remembered_models(here).1.as_deref(),
        Some("anthropic/claude-opus-5-5")
    );
}

#[test]
fn sessions_saving_at_once_all_save_and_keep_each_others_keys() {
    let scratch = Scratch::new("concurrent-save");
    let path = scratch.0.join("settings.json");
    let threads: Vec<_> = (0..16)
        .map(|index| {
            let path = path.clone();
            std::thread::spawn(move || {
                let settings = Settings::read(Some(path));
                for round in 0..20 {
                    settings
                        .save(&format!("session{index}"), json!(round))
                        .unwrap();
                }
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let expected: Map<String, Value> = (0..16)
        .map(|index| (format!("session{index}"), json!(19)))
        .collect();
    assert_eq!(saved, Value::Object(expected));
}

#[test]
fn claude_codes_effort_level_is_read_before_scramjets_name() {
    let scratch = Scratch::new("effort");
    let level = |text: &str| {
        let settings = settings_with(&scratch, text);
        (settings.default_thinking_level, settings.warnings)
    };
    assert_eq!(
        level(r#"{"effortLevel": "xhigh"}"#),
        (Some("xhigh".into()), vec![])
    );
    assert_eq!(
        level(r#"{"defaultThinkingLevel": "low", "effortLevel": "off"}"#),
        (Some("none".into()), vec![])
    );
    let (read, warnings) = level(r#"{"defaultThinkingLevel": "low", "effortLevel": "hi"}"#);
    assert_eq!(read, None);
    assert_eq!(warnings.len(), 1);
    assert!(
        warnings[0].ends_with(r#"effortLevel must be "off", "minimal", "low", "medium", "high", "xhigh", "max"; ignored"#),
        "{warnings:?}"
    );
    let (_, warnings) = level(r#"{"effortLevle": "low"}"#);
    assert!(
        warnings[0].ends_with("did you mean effortLevel?"),
        "{warnings:?}"
    );
}

#[test]
fn claude_codes_thinking_off_wins_over_the_effort_until_a_level_is_chosen() {
    let scratch = Scratch::new("always-thinking");
    let level = |text: &str| {
        let settings = settings_with(&scratch, text);
        (settings.default_thinking_level, settings.warnings)
    };
    assert_eq!(
        level(r#"{"effortLevel": "xhigh", "alwaysThinkingEnabled": false}"#),
        (Some("none".into()), vec![])
    );
    assert_eq!(
        level(r#"{"effortLevel": "xhigh", "alwaysThinkingEnabled": true}"#),
        (Some("xhigh".into()), vec![])
    );
    let (read, warnings) = level(r#"{"alwaysThinkingEnabled": "no"}"#);
    assert_eq!(read, None);
    assert!(
        warnings[0].ends_with("alwaysThinkingEnabled must be true or false; ignored"),
        "{warnings:?}"
    );

    let path = scratch.0.join("settings.json");
    std::fs::write(&path, r#"{"alwaysThinkingEnabled": false}"#).unwrap();
    let mut settings = Settings::read(Some(path.clone()));
    settings.set_default_thinking_level("high").unwrap();
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved, json!({"effortLevel": "high"}));
    settings.set_default_thinking_level("none").unwrap();
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved, json!({"effortLevel": "off"}));
}

#[test]
fn saving_keeps_the_other_keys_and_a_broken_file_is_not_overwritten() {
    let scratch = Scratch::new("save");
    let path = scratch.0.join("config/scramjet-rs/settings.json");
    let mut settings = Settings::read(Some(path.clone()));
    settings.set_hide_thinking_block(true).unwrap();
    settings.set_default_thinking_level("none").unwrap();
    settings.set_resume_chains(Chains::Threaded).unwrap();
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        saved,
        json!({"hideThinkingBlock": true, "effortLevel": "off", "resumeChains": "threaded"})
    );
    assert_eq!(
        Settings::read(Some(path.clone())).resume_chains,
        Chains::Threaded
    );

    // Another process changed the file meanwhile: its keys stay.
    // Scramjet's name gives way to Claude Code's.
    std::fs::write(
        &path,
        r#"{"theme": "x", "hideThinkingBlock": true, "defaultThinkingLevel": "low"}"#,
    )
    .unwrap();
    settings.set_default_thinking_level("high").unwrap();
    settings.set_hide_thinking_block(false).unwrap();
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        saved,
        json!({"theme": "x", "hideThinkingBlock": false, "effortLevel": "high"})
    );
    let reread = Settings::read(Some(path.clone()));
    assert!(!reread.hide_thinking_block);
    assert_eq!(reread.default_thinking_level.as_deref(), Some("high"));

    std::fs::write(&path, "{\"hideThinkingBlock\": tru").unwrap();
    let mut broken = Settings::read(Some(path.clone()));
    assert_eq!(broken.warnings.len(), 1);
    assert!(
        broken.warnings[0].ends_with("; using the defaults"),
        "{:?}",
        broken.warnings
    );
    let error = broken.set_hide_thinking_block(true).unwrap_err();
    assert!(error.to_string().starts_with(&shown(&path)), "{error}");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "{\"hideThinkingBlock\": tru"
    );
    // Nothing is left beside it but the lock.
    let left: Vec<_> = (std::fs::read_dir(path.parent().unwrap()).unwrap())
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(left.len(), 2, "{left:?}");
    assert!(left.iter().any(|name| name == "settings.lock"), "{left:?}");
}

#[test]
fn left_steps_each_row_back_through_its_values_round_the_first() {
    let scratch = Scratch::new("back");
    let mut settings = settings_with(&scratch, "{}");
    for row in groups().into_iter().flat_map(|(_, rows)| rows) {
        let before = settings.shown(row);
        settings.cycle(row, false).unwrap();
        settings.cycle(row, true).unwrap();
        // A step saves the shell, which was the default only while unset.
        let before = before.strip_suffix(" (default)").unwrap_or(&before);
        assert_eq!(settings.shown(row), before, "{row:?}");
    }
    let seen = |row: Row, settings: &mut Settings| {
        let mut values = vec![settings.shown(row)];
        for _ in 0..3 {
            settings.cycle(row, true).unwrap();
            values.push(settings.shown(row));
        }
        values
    };
    assert_eq!(
        seen(Row::DoubleEscape, &mut settings),
        ["opens /tree", "does nothing", "opens /fork", "opens /tree"]
    );
    assert_eq!(
        seen(Row::Look, &mut settings),
        ["tinted (recommended)", "cards", "margin", "panels"]
    );
    assert_eq!(
        seen(Row::CompletionRows, &mut settings),
        ["5", "3", "20", "15"]
    );
    let saved: Value =
        serde_json::from_str(&std::fs::read_to_string(scratch.0.join("settings.json")).unwrap())
            .unwrap();
    assert_eq!(saved["look"], "panels");
    assert_eq!(saved["doubleEscapeAction"], "tree");
}

#[test]
fn settings_rows_cycle_through_their_values_and_save_each() {
    let scratch = Scratch::new("rows");
    let mut settings = settings_with(&scratch, r#"{"branchSummary": {"reserveTokens": 1}}"#);
    let path = scratch.0.join("settings.json");
    let saved =
        || -> Value { serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap() };
    let seen = |row: Row, settings: &mut Settings| {
        let mut values = vec![settings.shown(row)];
        for _ in 0..3 {
            settings.cycle(row, false).unwrap();
            values.push(settings.shown(row));
        }
        values
    };
    assert_eq!(
        seen(Row::DoubleEscape, &mut settings),
        ["opens /tree", "opens /fork", "does nothing", "opens /tree"]
    );
    let found = |shell: &str| match scramjet::agent::found(shell) {
        true => shell.to_owned(),
        false => format!("{shell} (not found)"),
    };
    let bash = scramjet::agent::found("bash");
    assert_eq!(
        seen(Row::DefaultShell, &mut settings),
        [
            format!("{} (default)", if bash { "bash" } else { "powershell" }),
            found(if bash { "powershell" } else { "cmd" }),
            found(if bash { "cmd" } else { "bash" }),
            found(if bash { "bash" } else { "powershell" }),
        ]
    );
    assert_eq!(
        seen(Row::Credentials, &mut settings),
        [
            "never hidden",
            "hidden when unattended",
            "always hidden",
            "never hidden"
        ]
    );
    assert_eq!(
        seen(Row::Steering, &mut settings),
        [
            "all at once",
            "one at a time",
            "all at once",
            "one at a time"
        ]
    );
    assert_eq!(
        seen(Row::ThinkingBlocks, &mut settings),
        ["shown", "hidden", "shown", "hidden"]
    );
    assert_eq!(
        seen(Row::Look, &mut settings),
        ["tinted (recommended)", "ribbons", "outline", "timeline"]
    );
    // Then round to the first again, and on.
    for _ in 0..8 {
        settings.cycle(Row::Look, false).unwrap();
    }
    assert_eq!(
        seen(Row::Banner, &mut settings),
        ["header (recommended)", "card", "logo", "plain"]
    );
    settings.cycle(Row::Banner, false).unwrap();
    settings.cycle(Row::Banner, false).unwrap();
    assert_eq!(
        seen(Row::Bottom, &mut settings),
        ["bar (recommended)", "pi", "boxed", "composer"]
    );
    assert_eq!(
        seen(Row::Animation, &mut settings),
        ["orbit (recommended)", "braille", "shimmer", "drop"]
    );
    let (default, other) = match cfg!(target_os = "macos") {
        true => ("on", "off"),
        false => ("off", "on"),
    };
    assert_eq!(
        seen(Row::CopyOnSelect, &mut settings),
        [default, other, default, other]
    );
    assert_eq!(
        seen(Row::CopyMarkdown, &mut settings),
        ["on", "off", "on", "off"]
    );
    for row in CLAUDE_ROWS {
        assert_eq!(seen(row, &mut settings), ["off", "on", "off", "on"]);
    }
    assert_eq!(settings.claude_code, ClaudeCode::ALL);
    assert_eq!(
        seen(Row::SpellCheck, &mut settings),
        ["on", "off", "on", "off"]
    );
    assert_eq!(
        seen(Row::AutoCompact, &mut settings),
        ["on", "off", "on", "off"]
    );
    assert_eq!(settings.compacting.branch_reserve, 1);
    assert_eq!(
        seen(Row::ResizeImages, &mut settings),
        ["on", "off", "on", "off"]
    );
    assert_eq!(
        seen(Row::BlockImages, &mut settings),
        ["off", "on", "off", "on"]
    );
    assert_eq!(
        seen(Row::WheelStep, &mut settings),
        ["3 lines", "4 lines", "5 lines", "6 lines"]
    );
    assert_eq!(
        seen(Row::PromptHeight, &mut settings),
        [
            "30% of the screen",
            "35% of the screen",
            "40% of the screen",
            "45% of the screen"
        ]
    );
    assert_eq!(
        seen(Row::CompletionRows, &mut settings),
        ["5", "7", "10", "15"]
    );
    // The last value goes round to the first.
    settings.cycle(Row::CompletionRows, false).unwrap();
    settings.cycle(Row::CompletionRows, false).unwrap();
    assert_eq!(settings.shown(Row::CompletionRows), "3");
    assert_eq!(
        seen(Row::RetainTranscript, &mut settings),
        ["off", "on", "off", "on"]
    );
    settings.terminal_progress = false;
    assert_eq!(
        seen(Row::TerminalProgress, &mut settings),
        ["off", "on", "off", "on"]
    );
    assert_eq!(
        seen(Row::Changelog, &mut settings),
        ["whole", "titles", "whole", "titles"]
    );
    settings.set_last_changelog_version("1.2.3").unwrap();
    assert_eq!(
        seen(Row::MarkdownReads, &mut settings),
        ["rendered", "source", "rendered", "source"]
    );
    assert_eq!(
        seen(Row::TreeFilter, &mut settings),
        [
            "all but model changes",
            "no tool results",
            "prompts only",
            "labeled only"
        ]
    );
    settings.cycle(Row::TreeFilter, false).unwrap();
    assert_eq!(settings.shown(Row::TreeFilter), "everything");
    settings.cycle(Row::FollowUp, false).unwrap();
    let mut on = vec!["ls".to_owned(), "read".to_owned()];
    on.extend(
        (HARNESS_TOOLS.into_iter())
            .filter(|tool| *tool != "switch_scramjet_model")
            .map(str::to_owned),
    );
    settings.set_tools(&on).unwrap();
    assert_eq!(
        settings.shown(Row::Tools),
        "read, ls; switch_scramjet_model off"
    );
    let mut tools_off = json!({"switch_scramjet_model": false});
    for tool in DEFAULT_TOOLS
        .into_iter()
        .filter(|tool| !["ls", "read"].contains(tool))
    {
        tools_off[tool] = json!(false);
    }
    assert_eq!(settings.theme, None);
    settings.set_theme("scramjet-dark").unwrap();
    assert_eq!(settings.shown(Row::Theme), "scramjet-dark");
    assert_eq!(
        saved(),
        json!({
            "branchSummary": {"reserveTokens": 1},
            "compaction": {"enabled": false},
            "images": {"autoResize": false, "blockImages": true},
            "markdown": {"toolDisplay": "source"},
            "defaultShell": if bash { "bash" } else { "powershell" },
            "doubleEscapeAction": "tree",
            "hideCredentials": "never",
            "steeringMode": "one-at-a-time",
            "hideThinkingBlock": true,
            "copyOnSelect": !cfg!(target_os = "macos"),
            "copyMarkdown": false,
            "claudeCode": {"skills": true, "commands": true, "instructions": true,
                "agents": true, "plugins": true, "memory": true, "hooks": true},
            "spellCheck": false,
            "scrollWheelStep": 6,
            "editorMaxHeightPercent": 45,
            "autocompleteMaxVisible": 3,
            "retainTranscriptOnExit": true,
            "collapseChangelog": true,
            "lastChangelogVersion": "1.2.3",
            "terminal": {"showTerminalProgress": true},
            "treeFilterMode": "all",
            "followUpMode": "all",
            "tools": tools_off,
            "theme": "scramjet-dark",
            "look": "ribbons",
            "banner": "card",
            "bottom": "composer",
            "animation": "drop",
        })
    );
    let reread = Settings::read(Some(path.clone()));
    assert!(reread.warnings.is_empty(), "{:?}", reread.warnings);
    for &row in GROUPS.iter().flat_map(|(_, rows)| *rows) {
        assert_eq!(reread.shown(row), settings.shown(row), "{row:?}");
    }
    settings.set_tools(&[]).unwrap();
    assert_eq!(
        settings.shown(Row::Tools),
        format!(
            "no coding tools; {} of the harness's tools off",
            HARNESS_TOOLS.len()
        )
    );
}

fn install_set(settings: &mut Settings, directory: &Path) -> Result<Set, String> {
    match settings.install_directory(directory)? {
        Installed::Set(set) => Ok(set),
        Installed::Package { directory, .. } => panic!("{} as a package", directory.display()),
    }
}

#[test]
fn a_directory_holding_sets_skills_or_themes_is_installed_as_a_package() {
    let scratch = Scratch::new("local-package");
    let path = scratch.0.join("config/settings.json");
    let package = scratch.0.join("kit");
    for directory in ["mach12/commands", "scramjet/agents", "skills/a", "themes"] {
        std::fs::create_dir_all(package.join(directory)).unwrap();
    }
    std::fs::write(package.join("mach12/commands/x.md"), "X\n").unwrap();
    std::fs::write(package.join("scramjet/agents/y.md"), "Y\n").unwrap();
    let other = scratch.0.join("other").join("scramjet");
    std::fs::create_dir_all(other.join("commands")).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mach12 = scramjet::os::tilde(&package.join("mach12"));
    let elsewhere = scramjet::os::tilde(&other);
    let settings_with = |sets: &[&str]| {
        std::fs::write(&path, json!({"commandSets": sets}).to_string()).unwrap();
        Settings::read(Some(path.clone()))
    };

    let mut settings = settings_with(&[&mach12, &elsewhere]);
    assert_eq!(
        settings.install_directory(&package).err().unwrap(),
        format!(
            "a command set named scramjet is installed from {}; remove it first",
            other.display()
        )
    );
    let mut settings = settings_with(&[&mach12]);
    let Installed::Package {
        sets,
        moved,
        skills,
        themes,
        ..
    } = settings.install_directory(&package).unwrap()
    else {
        panic!("a package")
    };
    let names: Vec<&str> = sets.iter().map(|set| set.name.as_str()).collect();
    assert_eq!(names, ["mach12", "scramjet"]);
    assert_eq!(moved, ["mach12"]);
    assert_eq!(
        (skills, themes),
        (Some(package.join("skills")), Some(package.join("themes")))
    );
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let written = scramjet::os::tilde(&package);
    assert_eq!(saved, json!({"commandSets": [], "packages": [written]}));
    let read = Settings::read(Some(path.clone()));
    assert_eq!(
        read.command_sets,
        [package.join("mach12"), package.join("scramjet")]
    );
    assert_eq!(
        (read.skills, read.themes),
        (
            [package.join("skills")].into(),
            [package.join("themes")].into()
        )
    );
    assert!(read.warnings.is_empty(), "{:?}", read.warnings);
    assert_eq!(
        settings.install_directory(&package).err().unwrap(),
        format!("{} is already installed", shown(&package))
    );

    assert_eq!(settings.remove_local_package("mach12").unwrap(), None);
    assert_eq!(
        settings.remove_local_package(&written).unwrap(),
        Some(package.clone())
    );
    assert!(settings.command_sets.is_empty() && settings.skills.is_empty());
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved, json!({"commandSets": [], "packages": []}));

    std::fs::write(&path, json!({"packages": [written]}).to_string()).unwrap();
    std::fs::remove_dir_all(&package).unwrap();
    assert_eq!(
        Settings::read(Some(path.clone())).warnings,
        [format!(
            "{0}: not a directory; `scramjet remove {0}` takes it out of packages",
            shown(&package)
        )]
    );
    std::fs::create_dir_all(&package).unwrap();
    assert_eq!(
        Settings::read(Some(path.clone())).warnings,
        [format!(
            "{0}: {0} holds no command set, skills or themes",
            shown(&package)
        )]
    );
    std::fs::write(
        package.join("package.json"),
        r#"{"pi": {"extensions": []}}"#,
    )
    .unwrap();
    assert_eq!(
        Settings::read(Some(path.clone())).warnings,
        [format!(
            "{0}: {0} is a Scramjet 1 extension (its package.json has a \"pi\" manifest), \
                 which cannot run here; install the package's version for this Scramjet instead, \
                 if it has one",
            shown(&package)
        )]
    );
}

#[test]
fn command_sets_are_installed_and_removed_by_reference() {
    let scratch = Scratch::new("sets");
    let path = scratch.0.join("config/settings.json");
    let set = |name: &str| {
        let directory = scramjet::os::join(&scratch.0, name);
        std::fs::create_dir_all(directory.join("commands")).unwrap();
        directory
    };
    let (mach12, other) = (set("repo/mach12"), set("other/mach12"));
    let rs = set("rs");
    std::fs::create_dir_all(scratch.0.join("plain")).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, r#"{"theme": "x", "commandSets": ["../rs"]}"#).unwrap();
    let mut settings = Settings::read(Some(path.clone()));
    assert_eq!(settings.command_sets, [scratch.0.join("config/../rs")]);

    let installed = &install_set(&mut settings, &mach12).unwrap();
    assert_eq!(
        (installed.name.as_str(), &installed.directory),
        ("mach12", &mach12)
    );
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    // Under the home, as Windows' temporary directory is, it is written with `~`.
    let written = scramjet::os::tilde(&mach12);
    assert_eq!(
        saved,
        json!({"theme": "x", "commandSets": ["../rs", written]})
    );
    assert_eq!(
        Settings::read(Some(path.clone())).command_sets,
        settings.command_sets
    );
    assert_eq!(
        install_set(&mut settings, &scratch.0.join("repo/./mach12")).unwrap_err(),
        "mach12 is already installed"
    );
    assert_eq!(
        install_set(&mut settings, &other).unwrap_err(),
        format!(
            "a command set named mach12 is installed from {}; remove it first",
            mach12.display()
        )
    );
    let plain = scratch.0.join("plain");
    assert_eq!(
        install_set(&mut settings, &plain).unwrap_err(),
        format!(
            "{} is not a command set: it has no commands or agents directory, nor a models.json, \
                 and holds no set (none in its top directories, nor one with a set.yaml deeper) \
                 and no skills or themes directory",
            plain.display()
        )
    );
    // A package of providers alone.
    let package = scratch.0.join("package");
    std::fs::create_dir_all(&package).unwrap();
    std::fs::write(package.join("models.json"), "{}").unwrap();
    assert_eq!(
        install_set(&mut settings, &package).unwrap().name,
        "package"
    );
    assert_eq!(
        settings.models_files().last(),
        Some(&package.join("models.json"))
    );
    settings.remove_set("package").unwrap();
    // A set is known by its set.yaml's name, and also by its directory's.
    let kit = set("kit");
    std::fs::write(kit.join("set.yaml"), "name: tools\n").unwrap();
    assert_eq!(install_set(&mut settings, &kit).unwrap().name, "tools");
    assert_eq!(
        install_set(&mut settings, &set("tools")).unwrap_err(),
        format!(
            "a command set named tools is installed from {}; remove it first",
            kit.display()
        )
    );
    assert_eq!(
        settings.remove_set("tools").unwrap(),
        std::slice::from_ref(&kit)
    );
    install_set(&mut settings, &kit).unwrap();
    assert_eq!(settings.remove_set("kit").unwrap(), [kit]);

    assert_eq!(
        settings.remove_set("rs").unwrap(),
        [scratch.0.join("config/../rs")]
    );
    assert_eq!(settings.command_sets, std::slice::from_ref(&mach12));
    let gone = rs.display().to_string();
    assert_eq!(
        settings.remove_set(&gone).unwrap_err(),
        format!("no installed command set is named {gone} or installed from there")
    );
    assert!(settings.remove_set(&other.display().to_string()).is_err());
    assert_eq!(
        settings.remove_set(&written).unwrap(),
        std::slice::from_ref(&mach12)
    );
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved, json!({"theme": "x", "commandSets": []}));

    std::fs::write(&path, r#"{"commandSets": "../rs"}"#).unwrap();
    let mut wrong = Settings::read(Some(path.clone()));
    assert_eq!(
        wrong.warnings,
        [format!(
            "{}: commandSets must be a list of directories; ignored",
            shown(&path)
        )]
    );
    assert!(install_set(&mut wrong, &rs).is_err());
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        r#"{"commandSets": "../rs"}"#
    );
}

#[cfg(unix)]
#[test]
fn saving_through_a_symbolic_link_writes_its_target() {
    let scratch = Scratch::new("link");
    let target = scratch.0.join("dotfiles.json");
    std::fs::write(&target, "{}").unwrap();
    let path = scratch.0.join("settings.json");
    std::os::unix::fs::symlink(&target, &path).unwrap();
    let mut settings = Settings::read(Some(path.clone()));
    settings.set_hide_thinking_block(true).unwrap();
    assert!(path.symlink_metadata().unwrap().file_type().is_symlink());
    assert!(
        std::fs::read_to_string(&target)
            .unwrap()
            .contains("\"hideThinkingBlock\": true")
    );
}
