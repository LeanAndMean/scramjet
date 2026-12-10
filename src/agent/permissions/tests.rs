use super::*;

#[test]
fn a_call_needs_directories_and_a_reason() {
    let ok = json!({"write":["../other"],"reason":"The fix spans both repositories."});
    assert_eq!(
        given(&ok).unwrap(),
        (vec!["../other"], "The fix spans both repositories.")
    );
    assert_eq!(summary(&ok), "write ../other");
    let errors = given(&json!({"write":[],"reason":" "})).unwrap_err();
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(given(&json!({"write":["a", 3],"reason":"r"})).is_err());
    assert!(given(&json!({"write":"a","reason":"r"})).is_err());
}

#[test]
fn the_instructions_say_what_is_writable() {
    let root = std::env::temp_dir().join(format!("scramjet-permissions-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(root.clone());
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("docs")).unwrap();
    let root = std::fs::canonicalize(root).unwrap();
    let mut sandbox = Sandbox {
        mode: super::super::SandboxMode::ReadOnly,
        network: false,
        writable: Vec::new(),
    };
    let text = section(&sandbox, &root);
    assert!(
        text.contains(&format!(
            "(read-only): write and edit, and the commands you run, can change \
no file but in {}.",
            super::super::sandbox::TEMPORARY
        )),
        "{text}"
    );
    assert!(
        text.contains(&format!(
            "Commands have no network.{}\nWhen the task needs to write elsewhere, \
ask the user with `request_permissions`",
            super::super::sandbox::UNRUNNABLE
        )),
        "{text}"
    );
    sandbox.grant(&root, "docs").unwrap();
    let text = section(&sandbox, &root);
    let docs = root.join("docs");
    let project = root.display();
    assert!(
        text.contains(&format!(
            "(and in {}): {}. The project ({project}) is read-only outside them.",
            super::super::sandbox::TEMPORARY,
            docs.display()
        )),
        "{text}"
    );
    sandbox.mode = super::super::SandboxMode::WorkspaceWrite;
    sandbox.network = true;
    let text = section(&sandbox, &root);
    let kept = root.join(".git").display().to_string();
    assert!(
        text.contains(&format!(
            ": {project}, {}. Kept read-only within them: {kept}. \
Commands reach the network.",
            docs.display()
        )),
        "{text}"
    );
}
