use super::*;
use serde_json::json;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("scramjet-import-{name}-{}", std::process::id()));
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

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// A Scramjet 1 directory shaped as the user's: built-in providers changed, set agents
/// beside their own, npm packages and the directories Scramjet 2 has no use for.
fn v1(root: &Path) -> PathBuf {
    let v1 = root.join("v1");
    write(
        &v1.join("settings.json"),
        &json!({
            "defaultModel": "claude", "theme": "mine", "transport": "sse",
            "lastChangelogVersion": "0.117.0", "sessionDir": "sessions",
            "packages": ["npm:pi-thing", "git:github.com/u/r", "local/./x/../pkg",
                {"source": "~/sets", "skills": ["a"]}],
            "skills": ["~/.claude/skills", "own", "./skills/s"], "steeringMode": "all"
        })
        .to_string(),
    );
    write(
        &v1.join("models.json"),
        &json!({"providers": {
            "anthropic": {"baseUrl": "http://x", "modelOverrides": {}},
            "openai": {"apiKey": "K", "compat": {}},
            "local": {"baseUrl": "http://l/v1", "api": "openai-completions",
                "models": [{"id": "m"}]},
            "mixed": {"models": [{"id": "a", "api": "anthropic-messages",
                "baseUrl": "http://a"}]}
        }})
        .to_string(),
    );
    write(
        &v1.join("auth.json"),
        &json!({
            "github-copilot": {"type": "oauth", "refresh": "R", "access": "A", "expires": 1},
            "openai-codex": {"type": "oauth", "refresh": "R2", "access": "A2", "expires": 1},
            "openrouter": {"type": "api_key", "key": "K"},
            "anthropic": {"type": "oauth", "refresh": "R3"}
        })
        .to_string(),
    );
    write(&v1.join("keybindings.json"), "{}");
    write(&v1.join("AGENTS.md"), "own");
    write(&v1.join("agents/mine.md"), "agent");
    write(&v1.join("agents/mine.md.bak"), "old");
    // Windows' file names take no `:`, so Scramjet 1 had no set agents there.
    if cfg!(unix) {
        write(&v1.join("agents/mach12:code-reviewer.md"), "set");
        write(&v1.join("agents/mach12:code-explorer.md"), "set");
    }
    write(&v1.join("themes/t.json"), "{}");
    write(&v1.join("skills/s/SKILL.md"), "skill");
    for directory in ["extensions", "prompts", "sessions", "git"] {
        std::fs::create_dir_all(v1.join(directory)).unwrap();
    }
    v1
}

#[test]
fn scramjet_1s_setup_is_converted_and_what_is_left_said() {
    let scratch = Scratch::new("whole");
    let (from, to) = (v1(&scratch.0), scratch.0.join("v2"));
    // As the first start leaves it: What's new's version and an empty credentials file.
    write(
        &to.join("settings.json"),
        r#"{"lastChangelogVersion": "2.144.0", "theme": "x"}"#,
    );
    write(&to.join("auth.json"), "{}\n");
    write(&to.join("AGENTS.md"), "ours");

    let dry = import(&from, &to, true).unwrap();
    assert_eq!(read(&to.join("settings.json"))["theme"], "x");
    assert!(!to.join("models.json").exists() && !to.join("agents").exists());
    let report = import(&from, &to, false).unwrap();
    assert_eq!(dry, report);

    let settings = read(&to.join("settings.json"));
    let home = |rest: &str| shown(&scramjet::os::join(&from, rest));
    assert_eq!(
        settings,
        json!({
            "lastChangelogVersion": "2.144.0", "theme": "x", "defaultModel": "claude",
            "packages": ["git:github.com/u/r", home("local/pkg"), "~/sets"],
            "skills": ["~/.claude/skills", home("own")], "steeringMode": "all"
        })
    );
    let models = read(&to.join("models.json"));
    let names: Vec<&String> = models["providers"].as_object().unwrap().keys().collect();
    assert_eq!(names, ["local", "mixed"]);
    let auth = read(&to.join("auth.json"));
    let names: Vec<&String> = auth.as_object().unwrap().keys().collect();
    assert_eq!(names, ["github-copilot", "openai-codex"]);
    assert_eq!(auth["github-copilot"]["refresh"], "R");
    assert_eq!(
        std::fs::read_to_string(to.join("AGENTS.md")).unwrap(),
        "ours"
    );
    assert_eq!(
        std::fs::read_to_string(to.join("agents/mine.md")).unwrap(),
        "agent"
    );
    assert!(!to.join("agents/mine.md.bak").exists());
    assert!(!to.join("agents/mach12:code-reviewer.md").exists());
    assert_eq!(
        std::fs::read_to_string(to.join("skills/s/SKILL.md")).unwrap(),
        "skill"
    );
    assert!(to.join("themes/t.json").is_file());

    assert_eq!(
        report.taken,
        [
            "settings.json: defaultModel, packages, skills, steeringMode",
            "models.json: local, mixed",
            "keybindings.json",
            "auth.json: the logins to GitHub Copilot and ChatGPT Plus/Pro (Codex \
                 Subscription). A ChatGPT login renewed by one program stops working in the \
                 other, which then needs /login again",
            "agents/mine.md",
            "themes/t.json",
            "skills/s/",
        ]
    );
    let left = report.left.join("\n");
    for said in [
        "settings.json: theme: set here already",
        "settings.json: transport: not read here",
        "settings.json: sessionDir:",
        "settings.json: packages: npm:pi-thing: an npm package",
        "settings.json: packages: ~/sets's filters",
        "models.json: anthropic, without an api, which Scramjet 1 gives only its built-in",
        "models.json: openai, without a baseUrl and an api,",
        "AGENTS.md: there already",
        "auth.json: openrouter's API key:",
        "auth.json: anthropic: not a login made here",
        match cfg!(unix) {
            true => "agents/: 2 agents of command sets (mach12)",
            false => "extensions/:",
        },
        "extensions/:",
        "prompts/:",
        "sessions/:",
        "git/:",
    ] {
        assert!(left.contains(said), "{said:?} not in\n{left}");
    }

    // Again: nothing more to take, and nothing changed.
    let again = import(&from, &to, false).unwrap();
    assert!(again.taken.is_empty(), "{:?}", again.taken);
    assert!(
        again
            .left
            .join("\n")
            .contains("auth.json: GitHub Copilot: logged in here already")
    );
    assert_eq!(read(&to.join("settings.json")), settings);
}

#[test]
fn scramjet_1s_own_themes_are_left_and_the_users_kept() {
    let scratch = Scratch::new("theme");
    let from = scratch.0.join("v1");
    for (theme, kept) in [
        ("dark", false),
        ("pi-dark", false),
        ("light", false),
        ("pi-light", true),
    ] {
        write(
            &from.join("settings.json"),
            &json!({"theme": theme}).to_string(),
        );
        let (converted, left) =
            converted_settings(read_object(&from.join("settings.json")).unwrap(), &from);
        assert_eq!(converted.contains_key("theme"), kept, "{theme}");
        assert_eq!(
            left.iter()
                .any(|why| why.starts_with(&format!("theme: \"{theme}\", Scramjet 1's own"))),
            !kept,
            "{left:?}"
        );
    }
    write(&from.join("themes/dark.json"), "{}");
    write(&from.join("settings.json"), r#"{"theme": "dark"}"#);
    let (converted, _) =
        converted_settings(read_object(&from.join("settings.json")).unwrap(), &from);
    assert_eq!(converted["theme"], "dark");
}

#[test]
fn the_import_is_offered_once_when_scramjet_1_has_settings_and_these_none() {
    let scratch = Scratch::new("offer");
    let (theirs, ours) = (scratch.0.join("v1"), scratch.0.join("v2/settings.json"));
    let said = scratch.0.join("state/offered");
    assert_eq!(offer_in(&theirs, &ours, &said), None);
    write(&theirs.join("settings.json"), "{}");
    write(&ours, "{}");
    assert_eq!(offer_in(&theirs, &ours, &said), None);
    std::fs::remove_file(&ours).unwrap();
    let offer = offer_in(&theirs, &ours, &said).unwrap();
    assert!(offer.contains("`scramjet import`"), "{offer}");
    assert_eq!(offer_in(&theirs, &ours, &said), None);
}
