use super::*;
use serde_json::json;

fn follow(entries: &[Value]) -> ModelChanges {
    let mut changes = ModelChanges::default();
    let mut model: Option<String> = None;
    for entry in entries {
        changes.see(entry, model.as_deref());
        if let Some(next) = (entry["model"].as_str()).or(entry["_scramjet_model"].as_str()) {
            model = Some(next.to_owned());
        }
    }
    changes
}

fn at(at: usize, from: &str, to: &str) -> ModelChange {
    ModelChange {
        at,
        from: from.into(),
        to: to.into(),
    }
}

#[test]
fn a_change_after_a_reply_is_kept_where_it_happened() {
    let changes = follow(&[
        json!({"type":"model_change","model":"a"}),
        json!({"role":"user","content":"one"}),
        json!({"type":"model_change","model":"b"}),
        json!({"type":"message","role":"assistant","_scramjet_model":"b"}),
        json!({"type":"model_change","model":"c"}),
        json!({"role":"user","content":"two"}),
        json!({"type":"message","role":"assistant","_scramjet_model":"c"}),
        json!({"type":"model_change","model":"a"}),
    ]);
    // Before any reply there is nothing to tell apart.
    assert_eq!(changes.list(), [at(2, "b", "c"), at(4, "c", "a")]);
}

#[test]
fn a_burst_of_changes_makes_one_and_one_that_comes_back_none() {
    let reply = json!({"type":"message","role":"assistant","_scramjet_model":"a"});
    let change = |model: &str| json!({"type":"model_change","model":model});
    let burst = follow(&[reply.clone(), change("b"), change("c")]);
    assert_eq!(burst.list(), [at(1, "a", "c")]);
    let back = follow(&[reply, change("b"), change("a")]);
    assert_eq!(back.list(), []);
}

#[test]
fn the_agents_own_switch_is_not_a_change_to_mark() {
    let changes = follow(&[
        json!({"type":"function_call","call_id":"s","name":"switch_scramjet_model",
            "_scramjet_model":"a"}),
        json!({"type":"model_change","model":"b"}),
        json!({"type":"function_call_output","call_id":"s"}),
        json!({"type":"model_change","model":"c"}),
    ]);
    assert_eq!(changes.list(), [at(2, "b", "c")]);
}

#[test]
fn a_compaction_drops_the_changes_it_summarized_and_moves_the_rest() {
    let reply = |model: &str| json!({"type":"message","role":"assistant","_scramjet_model":model});
    let change = |model: &str| json!({"type":"model_change","model":model});
    let changes = follow(&[
        reply("a"),
        change("b"),
        reply("b"),
        change("c"),
        reply("c"),
        change("d"),
        json!({"type":"compaction","first_kept":2,"summary":"s"}),
    ]);
    assert_eq!(changes.list(), [at(1, "b", "c"), at(2, "c", "d")]);
}
