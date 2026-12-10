use super::*;
use crate::agent::tests::ScratchDir;

#[test]
fn a_damaged_file_approves_nothing_and_the_next_approval_replaces_it() {
    assert_eq!(
        digest("abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let scratch = ScratchDir::new(
        std::env::temp_dir().join(format!("scramjet-approvals-{}", std::process::id())),
    );
    let path = scratch.0.join("state/approved-agents.json");
    let agent = Definition {
        name: "p".into(),
        description: "P".into(),
        tools: None,
        disallowed: Vec::new(),
        model: None,
        worktree: false,
        prompt: String::new(),
        source: "project",
        path: PathBuf::from("/repo/.scramjet/agents/p.md"),
        digest: digest("p"),
        diagnostics: Vec::new(),
    };
    assert!(!Approvals::read(Some(&path)).known(&agent));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "{\"/repo/.scramjet/agents/p.md\": ").unwrap();
    assert!(!Approvals::read(Some(&path)).known(&agent));
    remember(&path, &[&agent]).unwrap();
    let approved = Approvals::read(Some(&path));
    assert!(approved.approved(&agent));
    let changed = Definition {
        digest: digest("p, changed"),
        ..agent.clone()
    };
    assert!(approved.known(&changed) && !approved.approved(&changed));
    // Forgetting a project's agents keeps those of other projects.
    let other = Definition {
        path: PathBuf::from("/other/.scramjet/agents/p.md"),
        ..agent.clone()
    };
    remember(&path, &[&other]).unwrap();
    let directory = Path::new("/repo/.scramjet/agents");
    assert_eq!(forget(&path, directory).unwrap(), 1);
    let left = Approvals::read(Some(&path));
    assert!(!left.known(&agent) && left.approved(&other));
    assert_eq!(forget(&path, directory).unwrap(), 0);
}
