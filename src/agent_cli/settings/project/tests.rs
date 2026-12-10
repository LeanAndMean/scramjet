use super::super::PathList;
use super::*;

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        _ = std::fs::remove_dir_all(&self.0);
    }
}

fn store(scratch: &Scratch) -> Value {
    let text = std::fs::read_to_string(scratch.0.join(FILE)).unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn a_project_keeps_only_the_rows_changed_there_over_a_later_default() {
    let scratch = std::env::temp_dir().join(format!("scramjet-projects-{}", std::process::id()));
    _ = std::fs::remove_dir_all(&scratch);
    let scratch = Scratch(scratch);
    let (one, two) = (scratch.0.join("one"), scratch.0.join("two"));
    std::fs::create_dir_all(&one).unwrap();
    std::fs::create_dir_all(&two).unwrap();
    let path = scratch.0.join("settings.json");
    let write = |text: &str| std::fs::write(&path, text).unwrap();
    // As a rooted path is kept, on the settings file's drive on Windows.
    let kept = |rooted: &str| scramjet::os::join(&scratch.0, rooted).display().to_string();
    write(
        r#"{"sandbox": {"mode": "workspace-write",
                "filesystem": {"denyRead": ["/hidden/a"], "allowWrite": ["/w"]}}}"#,
    );
    let mut settings = Settings::read(Some(path.clone()));
    settings.in_project(&one);
    let default = settings.rows();
    assert!(!settings.set_here());
    settings.sandbox_network = false;
    settings.reach = Reach::Minimal;
    let added = PathBuf::from(kept("/hidden/b"));
    assert!(settings.add_listed(false, PathList::Hidden, &added));
    let resolved = settings.resolve("/hidden/a");
    assert!(settings.remove_listed(false, PathList::Hidden, &resolved));
    settings.set_subagent_policy(SandboxMode::WorkspaceWrite, true, Some(Reach::Project));
    settings.own_list(PathList::Readable, true);
    settings.remember_project().unwrap();
    assert!(settings.set_here());
    assert!(settings.added_here(false, PathList::Hidden, &added));
    let removed = settings.removed_here(false, PathList::Hidden);
    assert_eq!(removed, [resolved]);
    let real = std::fs::canonicalize(&one).unwrap().display().to_string();
    assert_eq!(
        store(&scratch),
        json!({real.clone(): {"network": false, BLOCK_READS: "minimal",
            "denyRead": {"add": [kept("/hidden/b")], "remove": [kept("/hidden/a")]},
            "subagents": {"mode": "workspace-write", "network": true, BLOCK_READS: true,
                "allowRead": {"add": [], "remove": []}}}})
    );
    let changed = settings.rows();
    let mut again = Settings::read(Some(path.clone()));
    again.in_project(&one);
    assert_eq!(again.rows(), changed);
    assert_eq!(again.sandbox_default(), Some(&default));
    let mut other = Settings::read(Some(path.clone()));
    other.in_project(&two);
    assert_eq!(other.rows(), default);
    // A later default reaches the rows the project did not change.
    write(
        r#"{"sandbox": {"mode": "read-only", "network": true,
                "filesystem": {"denyRead": ["/hidden/a", "/hidden/c"]}}}"#,
    );
    again.reload();
    assert_eq!(again.sandbox, Some(SandboxMode::ReadOnly));
    assert!(!again.sandbox_network);
    assert_eq!(again.deny_read, ["/hidden/c".to_owned(), kept("/hidden/b")]);
    assert!(again.allow_write.is_empty());
    assert_eq!(again.subagent_allow_read, Some(Vec::new()));
    // Saved as the default, the project follows it and keeps nothing of its own.
    let mode = again.sandbox;
    again.save_sandbox_defaults(mode, false).unwrap();
    again.follow_default().unwrap();
    assert_eq!(store(&scratch), json!({}));
    assert!(!again.set_here());
    let mut saved = Settings::read(Some(path.clone()));
    saved.in_project(&two);
    assert_eq!(saved.rows(), again.rows());
    // Reset: the default again, the project forgotten.
    settings.reload();
    settings.allow_write.push("/more".into());
    settings.remember_project().unwrap();
    assert_ne!(store(&scratch), json!({}));
    settings.reset_project().unwrap();
    assert_eq!(store(&scratch), json!({}));
    assert_eq!(Some(&settings.rows()), settings.sandbox_default());
    // What cannot be read is said, and the default kept.
    std::fs::write(
        scratch.0.join(FILE),
        json!({real: {"mode": 1, "denyRead": 2}}).to_string(),
    )
    .unwrap();
    let mut wrong = Settings::read(Some(path));
    wrong.in_project(&one);
    assert_eq!(wrong.rows(), saved.rows());
    assert_eq!(wrong.warnings.len(), 2, "{:?}", wrong.warnings);
}

#[test]
fn grants_kept_before_move_into_the_projects_allow_write_once() {
    let scratch = std::env::temp_dir().join(format!("scramjet-old-grants-{}", std::process::id()));
    _ = std::fs::remove_dir_all(&scratch);
    let scratch = Scratch(scratch);
    let (one, two, docs) = (
        scratch.0.join("one"),
        scratch.0.join("two"),
        scratch.0.join("docs"),
    );
    for directory in [&one, &two, &docs] {
        std::fs::create_dir_all(directory).unwrap();
    }
    let real = |path: &Path| std::fs::canonicalize(path).unwrap().display().to_string();
    let path = scratch.0.join("settings.json");
    std::fs::write(&path, r#"{"sandbox": {"mode": "workspace-write"}}"#).unwrap();
    let old = scratch.0.join(OLD_GRANTS);
    let write_old = |projects: Value| std::fs::write(&old, projects.to_string()).unwrap();
    write_old(json!({real(&one): [real(&docs)], real(&two): [real(&docs)]}));
    let mut settings = Settings::read(Some(path.clone()));
    settings.in_project(&one);
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    let docs = std::fs::canonicalize(&docs).unwrap();
    assert_eq!(settings.allow_write(), std::slice::from_ref(&docs));
    assert!(settings.added_here(false, PathList::Writable, &docs));
    let added = json!({"allowWrite": {"add": [shortened(&real(&docs))], "remove": []}});
    assert_eq!(store(&scratch), json!({real(&one): added}));
    let left: Value = serde_json::from_str(&std::fs::read_to_string(&old).unwrap()).unwrap();
    assert_eq!(left, json!({real(&two): [real(&docs)]}));
    // Read again, the project keeps it from its own rows.
    let mut again = Settings::read(Some(path.clone()));
    again.in_project(&one);
    assert_eq!(again.allow_write(), std::slice::from_ref(&docs));
    // The last project's move removes the file.
    let mut other = Settings::read(Some(path.clone()));
    other.in_project(&two);
    assert_eq!(other.allow_write(), std::slice::from_ref(&docs));
    assert!(!old.exists());
    // One the program cannot read is said and left.
    std::fs::write(&old, "[]").unwrap();
    let mut wrong = Settings::read(Some(path));
    wrong.in_project(&one);
    assert_eq!(wrong.warnings.len(), 1, "{:?}", wrong.warnings);
    assert!(wrong.warnings[0].ends_with("not a JSON object; ignored"));
    assert_eq!(std::fs::read_to_string(&old).unwrap(), "[]");
}
