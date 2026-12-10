use super::*;
use crate::agent::tests::{Recorder, agent, serve, stream, tool_call};
use crate::provider_fixture as fixture;

#[test]
fn the_verdict_is_read_from_the_json_in_the_answer() {
    let met = Verdict {
        met: true,
        impossible: false,
        reason: "tests pass".into(),
    };
    assert_eq!(
        verdict(r#"{"ok": true, "reason": "tests pass"}"#),
        Some(met)
    );
    let fenced = "Checked.\n```json\n{\"ok\": false, \"impossible\": true, \"reason\": \"x\"}\n```";
    let fenced = verdict(fenced).unwrap();
    assert!(!fenced.met && fenced.impossible);
    // A met goal is never impossible.
    let both = verdict(r#"{"ok": true, "impossible": true, "reason": "y"}"#).unwrap();
    assert!(both.met && !both.impossible);
    assert_eq!(verdict("It is met."), None);
    assert_eq!(verdict(r#"{"ok": true}"#), None);
}

#[test]
fn a_goal_check_sends_the_turns_request_and_keeps_nothing_until_kept() {
    let (endpoint, server) = serve(vec![
        stream(&fixture::text_events(
            r#"{"ok": false, "reason": "the tests were not run"}"#,
            fixture::known_usage(),
        )),
        tool_call("call_9", "bash", json!({"command":"cargo test"})),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "goal-check");
    agent
        .add(json!({"role":"user","content":"fix the build"}))
        .unwrap();
    let conversation = agent.conversation().to_vec();
    let turn = agent.request();
    let (mut ui, cancel) = (Recorder::default(), AtomicBool::new(false));

    let check = agent
        .check_goal("cargo test passes", &mut ui, &cancel)
        .unwrap();
    assert!(!check.verdict.met);
    assert_eq!(check.verdict.reason, "the tests were not run");
    // A reply that only calls a tool is no verdict, and its call does not run.
    let error = agent
        .check_goal("cargo test passes", &mut ui, &cancel)
        .unwrap_err();
    assert!(error.to_string().contains("no answer"), "{error}");
    assert_eq!(agent.conversation(), conversation);

    agent.keep_goal_check(check).unwrap();
    let kept = agent.conversation().last().unwrap();
    assert_eq!(
        (&kept["type"], &kept["met"], &kept["condition"]),
        (
            &json!("goal_check"),
            &json!(false),
            &json!("cargo test passes")
        )
    );
    assert_eq!(agent.session_tokens().output, 5);
    assert_eq!(agent.request()["input"], turn["input"]);

    let requests = server.join().unwrap();
    let sent = &requests[0];
    for key in ["instructions", "tools", "tool_choice", "prompt_cache_key"] {
        assert_eq!(sent[key], turn[key], "{key}");
    }
    let input = sent["input"].as_array().unwrap();
    assert_eq!(input[..1], turn["input"].as_array().unwrap()[..]);
    let asked = input[1]["content"].as_str().unwrap();
    assert!(asked.starts_with("<system-reminder>"), "{asked}");
    assert!(asked.ends_with("The goal: cargo test passes"), "{asked}");
    assert_eq!(input.len(), 2);
}
