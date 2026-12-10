use crate::agent::tests::{Recorder, agent, serve, stream, tool_call};
use crate::provider_fixture as fixture;
use serde_json::{Value, json};
use std::sync::atomic::AtomicBool;

#[test]
fn a_file_read_brings_in_its_rules_and_claude_md_once_and_a_failed_read_none() {
    let (endpoint, server) = serve(vec![
        tool_call("call_1", "read", json!({"path": "sub/a.rs"})),
        tool_call("call_2", "read", json!({"path": "sub/a.rs"})),
        tool_call("call_3", "read", json!({"path": "other/missing.rs"})),
        stream(&fixture::text_events("Done.", fixture::known_usage())),
    ]);
    let (mut agent, scratch) = agent(endpoint, "guidance");
    let root = scratch.0.clone();
    for directory in ["sub", "other", ".claude/rules"] {
        std::fs::create_dir_all(root.join(directory)).unwrap();
    }
    std::fs::write(root.join("sub/a.rs"), "fn main() {}\n").unwrap();
    std::fs::write(root.join("sub/CLAUDE.md"), "Sub rules.\n").unwrap();
    std::fs::write(root.join("other/CLAUDE.md"), "Other rules.\n").unwrap();
    std::fs::write(
        root.join(".claude/rules/rust.md"),
        "---\npaths: \"**/*.rs\"\n---\nRust rule.\n",
    )
    .unwrap();
    let (mut ui, cancel) = (Recorder::default(), AtomicBool::new(false));
    agent.turn("look", &mut ui, &cancel).unwrap();
    let requests = server.join().unwrap();
    let last = |at: usize| -> Value {
        let input = requests[at]["input"].as_array().unwrap();
        input.last().unwrap().clone()
    };
    let told = last(1)["content"].as_str().unwrap().to_owned();
    // The user's own `~/.claude/rules` that match would come first.
    let expected = format!(
        "Contents of {}:\n\nSub rules.\n\nContents of {}:\n\nRust rule.\n</system-reminder>",
        crate::os::join(&root, "sub/CLAUDE.md").display(),
        crate::os::join(&root, ".claude/rules/rust.md").display()
    );
    assert!(told.starts_with("<system-reminder>\n"), "{told}");
    assert!(told.ends_with(&expected), "{told}");
    assert_eq!(last(1)["role"], "user");
    // Read again, and read where it failed: nothing more is added.
    assert_eq!(last(2)["type"], "function_call_output");
    assert_eq!(last(3)["type"], "function_call_output");
    let notices: Vec<&String> = (ui.shown.iter())
        .filter(|shown| shown.starts_with("notice Loaded"))
        .collect();
    assert_eq!(notices.len(), 1, "{:?}", ui.shown);
    let shown = |path: &str| crate::os::join(std::path::Path::new(""), path);
    let loaded = format!(
        "{}, {}",
        shown("sub/CLAUDE.md").display(),
        shown(".claude/rules/rust.md").display()
    );
    assert!(notices[0].ends_with(&loaded), "{notices:?}");
}

#[test]
#[cfg_attr(windows, ignore = "needs the sandbox, which Windows lacks")]
fn a_subagents_read_brings_in_its_files_once_for_that_child() {
    let (endpoint, server) = serve(vec![
        tool_call(
            "call_1",
            "subagent",
            json!({"agent":"reader","task":"Read sub/a.rs"}),
        ),
        tool_call("call_2", "read", json!({"path": "sub/a.rs"})),
        tool_call("call_3", "read", json!({"path": "sub/a.rs"})),
        stream(&fixture::text_events("Read.", fixture::known_usage())),
        stream(&fixture::text_events("Done.", fixture::known_usage())),
    ]);
    let (mut agent, scratch) = agent(endpoint, "child-guidance");
    let root = scratch.0.clone();
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::write(root.join("sub/a.rs"), "fn main() {}\n").unwrap();
    std::fs::write(root.join("sub/CLAUDE.md"), "Sub rules.\n").unwrap();
    let agents = root.join("agents");
    std::fs::create_dir_all(&agents).unwrap();
    std::fs::write(
        agents.join("reader.md"),
        "---\nname: reader\ndescription: Reads\ntools: read\n---\n\nYou read.\n",
    )
    .unwrap();
    agent.agents_directories = vec![agents];
    let (mut ui, cancel) = (Recorder::default(), AtomicBool::new(false));
    agent.turn("go", &mut ui, &cancel).unwrap();
    let requests = server.join().unwrap();
    let last = |at: usize| -> Value {
        let input = requests[at]["input"].as_array().unwrap();
        input.last().unwrap().clone()
    };
    let expected = format!(
        "<system-reminder>\nContents of {}:\n\nSub rules.\n</system-reminder>",
        root.join("sub/CLAUDE.md").display()
    );
    assert_eq!(last(2), json!({"role": "user", "content": expected}));
    // Read again: nothing more is added.
    assert_eq!(last(3)["type"], "function_call_output");
    let notices: Vec<&String> = (ui.shown.iter())
        .filter(|shown| shown.contains("loaded"))
        .collect();
    assert_eq!(notices, ["notice reader loaded sub/CLAUDE.md"]);
}
