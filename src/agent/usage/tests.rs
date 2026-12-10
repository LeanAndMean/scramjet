use super::*;
use crate::agent::tests::ScratchDir;
use serde_json::json;

fn write(path: &Path, lines: &[Value]) {
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn responses_are_read_from_every_project_once_each() {
    let scratch =
        ScratchDir::new(std::env::temp_dir().join(format!("sjrs-usage-{}", std::process::id())));
    let sessions = scratch.0.join("sessions");
    let reply = json!({"type": "message", "role": "assistant", "_scramjet_model": "a/one",
        "_scramjet_usage": {"input": 10, "output": 5, "cache_read": 100, "cache_write": 20,
            "cost": 0.5},
        "_scramjet_timing": {"started": 5000, "duration_ms": 2000, "first_output_ms": 500}});
    let old = json!({"type": "function_call", "_scramjet_model": "a/one",
        "_scramjet_usage": {"input": 1, "output": 2, "cache_read": 0, "cache_write": 0}});
    let subagents = json!({"type": "function_call_output", "_scramjet_subagents": {"runs": [
        {"model": "b/two", "usage": {"turns": 1}, "responses": [
            {"usage": {"input": 3, "output": 4, "cache_read": 0, "cache_write": 0,
                "cost": 0.25}, "timing": {"started": 6000, "duration_ms": 900}}]},
        {"model": "b/old", "usage": {"turns": 2, "input_tokens": 50,
            "cached_input_tokens": 30, "cache_write_tokens": 5, "output_tokens": 7}},
        {"model": "b/none", "usage": {"turns": 0}}]}});
    let header = |created: u64| json!({"type": "session", "created": created, "root": "/p"});
    let first = sessions.join("home-p").join("1000-1.jsonl");
    write(
        &first,
        &[
            header(1000),
            json!({"type": "message", "role": "user", "content": "typed\nmore",
                "_scramjet_typed": "/rs:loop\nmore"}),
            reply.clone(),
            old,
        ],
    );
    // A fork of it, which copies the reply, then says one of its own.
    let own = json!({"type": "message", "_scramjet_usage": {"input": 7, "output": 0}});
    let fork = sessions.join("home-p").join("2000-1.jsonl");
    let named = json!({"type": "session_info", "name": "Forked"});
    let compaction = json!({"type": "compaction", "summary": "s", "model": "a/two",
        "_scramjet_usage": {"input": 8, "output": 9}, "_scramjet_timing": {"started": 2500}});
    write(&fork, &[header(2000), reply, named, own, compaction]);
    let other = sessions.join("home-q").join("3000-1.jsonl");
    write(&other, &[header(3000), subagents]);
    write(&sessions.join("home-q").join("notes.txt"), &[json!({})]);
    let elsewhere = scratch.0.join("unsaved").join("4000-1.jsonl");
    write(&elsewhere, &[json!({"type": "not a session"})]);

    let history = History::read(&sessions, &elsewhere);
    assert_eq!(
        history.files,
        [first, fork.clone(), other, elsewhere.clone()]
    );
    assert_eq!(history.session(&fork), Some(1));
    let titles: Vec<_> = (history.summaries.iter())
        .map(|summary| summary.title.as_deref())
        .collect();
    assert_eq!(titles, [Some("/rs:loop"), Some("Forked"), None, None]);
    assert_eq!(history.summaries[0].root.as_deref(), Some(Path::new("/p")));
    let got: Vec<_> = (history.responses.iter())
        .map(|r| {
            let timing = (r.first_output_ms, r.duration_ms);
            let tokens = (r.input, r.output, r.cache_read, r.cache_write);
            (r.session, r.at, r.model.as_str(), tokens, r.cost, timing)
        })
        .collect();
    assert_eq!(
        got,
        [
            (
                0,
                5000,
                "a/one",
                (10, 5, 100, 20),
                Some(0.5),
                (Some(500), Some(2000))
            ),
            (0, 1000, "a/one", (1, 2, 0, 0), None, (None, None)),
            (1, 2000, "", (7, 0, 0, 0), None, (None, None)),
            (1, 2500, "a/two", (8, 9, 0, 0), None, (None, None)),
            (
                2,
                6000,
                "b/two",
                (3, 4, 0, 0),
                Some(0.25),
                (None, Some(900))
            ),
            (2, 3000, "b/old", (15, 7, 30, 5), None, (None, None)),
        ]
    );
    assert!(history.unreadable.is_empty());
}
