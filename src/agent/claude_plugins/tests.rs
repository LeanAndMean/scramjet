use super::*;
use serde_json::json;

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write(path: &Path, value: Value) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, value.to_string()).unwrap();
}

#[test]
fn enabled_plugins_are_found_where_installed_for_the_user_or_this_project() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-claude-plugins-{}", std::process::id())),
    );
    let (claude, root, other) = (
        scratch.0.join("claude"),
        scratch.0.join("project"),
        scratch.0.join("other"),
    );
    let plugin = |name: &str| {
        let directory = scratch.0.join("cache").join(name);
        std::fs::create_dir_all(&directory).unwrap();
        directory.display().to_string()
    };
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    write(
        &claude.join("plugins/installed_plugins.json"),
        json!({"version": 2, "plugins": {
            "dev@market": [{"scope": "user", "installPath": plugin("dev")}],
            "off@market": [{"scope": "user", "installPath": plugin("off")}],
            "unlisted@market": [{"scope": "user", "installPath": plugin("unlisted")}],
            "docs@skills": [
                {"scope": "local", "projectPath": other.display().to_string(),
                 "installPath": plugin("docs-other")},
                {"scope": "project", "projectPath": root.display().to_string(),
                 "installPath": plugin("docs-here")},
                {"scope": "user", "installPath": plugin("docs-user")}],
            "elsewhere@market": [{"scope": "project",
                "projectPath": other.display().to_string(), "installPath": plugin("e")}],
            "gone@market": {"scope": "user", "installPath": "/nonexistent/gone"},
            "listed@market": [{"scope": "user", "installPath": plugin("listed")}],
        }}),
    );
    write(
        &claude.join("settings.json"),
        json!({"enabledPlugins": {"dev@market": true, "off@market": true,
            "docs@skills": true, "elsewhere@market": true, "gone@market": true}}),
    );
    write(
        &root.join(".claude/settings.local.json"),
        json!({"enabledPlugins": {"off@market": false, "listed@market": ["x"]}}),
    );
    let mut problems = Vec::new();
    let found = enabled(&claude, &root, &mut problems);
    let found: Vec<(&str, String)> = (found.iter())
        .map(|plugin| {
            let directory = plugin.directory.file_name().unwrap().to_string_lossy();
            (plugin.name.as_str(), directory.into_owned())
        })
        .collect();
    let expected = [("dev", "dev"), ("docs", "docs-here"), ("listed", "listed")];
    assert_eq!(found, expected.map(|(n, d)| (n, d.to_owned())));
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].text.contains("gone@market"), "{problems:?}");

    std::fs::write(claude.join("settings.json"), "{").unwrap();
    let mut problems = Vec::new();
    let found = enabled(&claude, &root, &mut problems);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        problems[0].text.contains("not a JSON object"),
        "{problems:?}"
    );
    assert!(enabled(&scratch.0.join("none"), &root, &mut problems).is_empty());
}

#[test]
fn a_plugins_skills_are_where_its_marketplace_entry_or_manifest_lists_them() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-plugin-skills-{}", std::process::id())),
    );
    let (claude, root) = (scratch.0.join("claude"), scratch.0.join("project"));
    let plugin = |name: &str, skills: &[&str]| {
        let directory = scratch.0.join("cache").join(name);
        for skill in skills {
            std::fs::create_dir_all(directory.join(skill)).unwrap();
        }
        std::fs::create_dir_all(&directory).unwrap();
        directory
    };
    let docs = plugin("docs", &["skills/pdf", "skills/xlsx", "skills/art"]);
    let all = plugin("all", &["skills/a", "extra/b"]);
    let own = plugin("own", &["skills/a", "more"]);
    for name in ["away", "plain", "gone"] {
        plugin(name, &["skills/a"]);
    }
    write(
        &own.join(".claude-plugin/plugin.json"),
        json!({"name": "own", "skills": ["./more", "./missing"]}),
    );
    let market = scratch.0.join("market");
    write(
        &market.join(".claude-plugin/marketplace.json"),
        json!({"plugins": [
            {"name": "docs", "source": "./", "strict": false,
             "skills": ["./skills/pdf", "./skills/xlsx"]},
            {"name": "all", "source": ".", "skills": ["./skills", "extra/b"]},
            {"name": "own", "source": "./plugins/own", "skills": ["./skills/a"]},
            {"name": "away", "source": "./", "skills": ["../docs/skills"]},
            {"name": "gone", "source": "./", "skills": ["./nothing"]},
        ]}),
    );
    write(
        &claude.join("plugins/known_marketplaces.json"),
        json!({"m": {"installLocation": market.display().to_string()}}),
    );
    let names = ["docs", "all", "own", "away", "plain", "gone"];
    let installed: Map<String, Value> = (names.iter())
        .map(|name| {
            let directory = scratch.0.join("cache").join(name).display().to_string();
            let entry = json!([{"scope": "user", "installPath": directory}]);
            (format!("{name}@m"), entry)
        })
        .collect();
    write(
        &claude.join("plugins/installed_plugins.json"),
        json!({"plugins": installed}),
    );
    let on: Map<String, Value> = (names.iter())
        .map(|name| (format!("{name}@m"), Value::Bool(true)))
        .collect();
    write(&claude.join("settings.json"), json!({"enabledPlugins": on}));
    std::fs::create_dir_all(&root).unwrap();
    let mut problems = Vec::new();
    let found = enabled(&claude, &root, &mut problems);
    let mut skills: Vec<(String, Option<Vec<PathBuf>>)> =
        (found.into_iter()).map(|p| (p.name, p.skills)).collect();
    skills.sort();
    let expected = [
        ("all", Some(vec![all.join("skills"), all.join("extra/b")])),
        ("away", Some(vec![])),
        (
            "docs",
            Some(vec![docs.join("skills/pdf"), docs.join("skills/xlsx")]),
        ),
        ("gone", None),
        ("own", Some(vec![own.join("skills"), own.join("more")])),
        ("plain", None),
    ];
    assert_eq!(skills, expected.map(|(name, s)| (name.to_owned(), s)));
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].text.contains("../docs/skills"), "{problems:?}");
}
