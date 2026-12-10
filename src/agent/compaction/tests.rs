use super::*;
use crate::agent::tests::*;
use crate::agent::{AgentConfig, Compacting, Session, SessionChoice, Tokens};
use crate::provider_fixture as fixture;

#[test]
fn text_serialization_matches_scramjet_and_bounds_tool_results() {
    let items = vec![
        json!({"role":"user", "content":[{"type":"input_text","text":"fix it"}]}),
        json!({"type":"reasoning", "summary":[{"text":"a thought"}], "encrypted_content":"not text"}),
        json!({"type":"message", "role":"assistant", "content":[{"type":"output_text","text":"reading"}]}),
        json!({"type":"function_call", "name":"read", "arguments":"{\"path\":\"a.rs\",\"limit\":2}"}),
        json!({"type":"function_call_output", "output":"é".repeat(2003)}),
    ];
    assert_eq!(
        serialize(&items),
        format!(
            "[User]: fix it\n\n[Assistant thinking]: a thought\n\n[Assistant]: reading\n\n[Assistant tool calls]: read(limit=2, path=\"a.rs\")\n\n[Tool result]: {}\n\n[... 3 more characters truncated]",
            "é".repeat(2000)
        )
    );
    assert!(estimate(&items) > 500);
    // An image's text is serialized; the image counts as Scramjet counts one.
    let image = json!({"type":"function_call_output", "output":[
        {"type":"input_text","text":"Read image file [image/png]"},
        {"type":"input_image","image_url":format!("data:image/png;base64,{}", "A".repeat(100_000))},
    ]});
    assert_eq!(
        serialize(std::slice::from_ref(&image)),
        "[Tool result]: Read image file [image/png]"
    );
    assert_eq!(estimate(&[image]), (27 + 4800_u64).div_ceil(4));
    let attached = json!({"role":"user","content":[
        {"type":"input_text","text":"<file name=\"/p/a.png\"></file>\n"},
        {"type":"input_image","image_url":format!("data:image/png;base64,{}", "A".repeat(100_000))},
    ]});
    assert_eq!(
        serialize(std::slice::from_ref(&attached)),
        "[User]: <file name=\"/p/a.png\"></file>\n"
    );
    assert_eq!(estimate(&[attached]), (30 + 4800_u64).div_ceil(4));
}

#[test]
fn cuts_on_user_or_assistant_boundaries_not_inside_parallel_calls() {
    let items = vec![
        json!({"role":"user","content":"old"}),
        json!({"type":"reasoning","summary":[{"text":"think"}]}),
        json!({"type":"function_call","call_id":"a","name":"read","arguments":"{}"}),
        json!({"type":"function_call","call_id":"b","name":"read","arguments":"{}"}),
        json!({"type":"function_call_output","call_id":"a","output":"x".repeat(8000)}),
        json!({"type":"message","role":"assistant","content":[{"text":"still pending"}]}),
        json!({"type":"function_call_output","call_id":"b","output":"ok"}),
        json!({"type":"message","role":"assistant","content":[{"text":"done"}]}),
    ];
    assert_eq!(cut_point(&items, 0, 20_000), 0);
    assert_eq!(cut_point(&items, 0, 1000), 7);
    assert_eq!(cut_point(&items, 0, estimate(&items[1..])), 1);
    assert_eq!(cut_point(&items, 0, 1), 7);
    let reply = vec![
        json!({"role":"user","content":"old"}),
        json!({"type":"reasoning","encrypted_content":"opaque"}),
        json!({"type":"message","role":"assistant","content":[{"text":"reading"}]}),
        json!({"type":"function_call","id":"fc_a","call_id":"a","name":"read","arguments":"{}"}),
        json!({"type":"function_call_output","call_id":"a","output":"large output".repeat(1000)}),
    ];
    // The reply with its output alone passes the budget: the cut comes just before it.
    assert_eq!(cut_point(&reply, 0, 10), 1);
    assert_eq!(cut_point(&reply, 0, estimate(&reply[2..])), 1);
    let users = vec![
        json!({"role":"user","content":"old"}),
        json!({"role":"user","content":"x".repeat(80_000)}),
    ];
    assert_eq!(cut_point(&users, 0, 20_000), 1);
}

#[test]
fn replies_count_as_many_tokens_as_the_context_grew_by_them_up_to_their_output() {
    let usage = |input: u64, output: u64| json!({"input": 4, "cache_read": input - 4, "cache_write": 0, "output": output});
    let call = |id: &str, usage: Value| {
        json!({"type":"function_call","call_id":id,"name":"read","arguments":"{}",
            "_scramjet_usage":usage})
    };
    let thinking = json!({"type":"reasoning","summary":[{"text":"a short summary"}]});
    let output = |id: &str| json!({"type":"function_call_output","call_id":id,"output":"ok"});
    let items = |second: u64, third: u64| {
        vec![
            json!({"role":"user","content":"start"}),
            thinking.clone(),
            call("a", usage(20_000, 30_000)),
            output("a"),
            thinking.clone(),
            call("b", usage(second, 30_000)),
            output("b"),
            json!({"type":"message","role":"assistant","content":[{"text":"done"}],
                "_scramjet_usage":usage(third, 10)}),
        ]
    };
    // Claude's thinking stays in the context in full: each reply took 30k of it, and the
    // budget is reached within the later one.
    let claude = items(50_001, 80_002);
    assert_eq!(cut_point(&claude, 0, 20_000), 4);
    assert_eq!(cut_point(&claude, 0, 40_000), 1);
    // Thinking the provider drops from the context, or input that shrank, as when kept
    // items' usage predates a compaction, counts as estimated.
    let dropped = items(20_100, 20_200);
    assert_eq!(cut_point(&dropped, 0, 20_000), 0);
    let shrunk = items(50_001, 5_000);
    assert_eq!(cut_point(&shrunk, 0, 20_000), 1);
}

#[test]
fn file_lists_merge_earlier_ones_and_list_modified_files_once() {
    let call = |name: &str, arguments: &str| json!({"type":"function_call","name":name,"arguments":arguments});
    let earlier = FileLists {
        read: vec!["z.rs".into(), "w.rs".into()],
        modified: vec!["m.rs".into()],
    };
    let lists = earlier.with_calls(&[
        call("read", r#"{"path":"b.rs","offset":3}"#),
        call("read", r#"{"path":"a.rs"}"#),
        call("read", r#"{"path":"a.rs"}"#),
        call("edit", r#"{"path":"w.rs","edits":[]}"#),
        call("write", r#"{"path":"~/n.rs","content":""}"#),
        call("bash", r#"{"path":"x.rs","command":"ls"}"#),
        call("read", r#"{"path":""}"#),
        call("read", "not json"),
        json!({"type":"function_call_output","name":"read","output":r#"{"path":"o.rs"}"#}),
    ]);
    assert_eq!(lists.read, ["a.rs", "b.rs", "z.rs"]);
    assert_eq!(lists.modified, ["m.rs", "w.rs", "~/n.rs"]);
    assert_eq!(
        lists.format(),
        "\n\n<read-files>\na.rs\nb.rs\nz.rs\n</read-files>\n\n<modified-files>\nm.rs\nw.rs\n~/n.rs\n</modified-files>"
    );
    assert_eq!(FileLists::default().format(), "");
    let modified_only = FileLists::default().with_calls(&[call("edit", r#"{"path":"e.rs"}"#)]);
    assert_eq!(
        modified_only.format(),
        "\n\n<modified-files>\ne.rs\n</modified-files>"
    );
}

#[test]
fn a_branch_keeps_its_latest_items_within_the_budget_and_squeezes_in_summaries() {
    let reply = |text: &str| json!({"type":"message","role":"assistant","content":[{"text":text}]});
    let user = json!({"role":"user","content":"a".repeat(400)});
    let compaction = json!({"type":"compaction","summary":"s".repeat(400),"first_kept":0});
    let entries = [
        json!({"type":"model_change","model":"m"}),
        user.clone(),
        json!({"type":"function_call_output","call_id":"c","output":"hidden"}),
        reply(&"b".repeat(40)),
    ];
    let branch = Branch::of(&entries);
    let conversation = |prompt: Option<String>| {
        prompt.map(|prompt| prompt.split("\n</conversation>").next().unwrap().to_owned())
    };
    assert_eq!(
        conversation(branch.prompt(50, "")),
        Some(format!("<conversation>\n[Assistant]: {}", "b".repeat(40)))
    );
    assert!(
        conversation(branch.prompt(110, ""))
            .unwrap()
            .contains("[User]: aaa")
    );
    assert_eq!(branch.prompt(5, ""), None);
    let summarized = Branch::of(&[compaction, reply(&"b".repeat(40))]);
    assert!(
        conversation(summarized.prompt(50, ""))
            .unwrap()
            .contains("<summary>\nsss")
    );
    assert!(
        !conversation(summarized.prompt(11, ""))
            .unwrap()
            .contains("sss")
    );
    assert!(Branch::of(&entries[..1]).is_empty());
    assert!(!Branch::of(&entries[1..2]).is_empty());
}

#[test]
fn compaction_runs_past_the_window_less_the_reserve() {
    const R: u64 = 16_384;
    assert!(!should_compact(20_000, 36_384, None, R));
    assert!(should_compact(20_001, 36_384, None, R));
    assert!(should_compact(u64::MAX, u64::MAX, None, R));
    assert!(!should_compact(1_000_000, R, None, R));
    assert!(!should_compact(0, 0, None, R));
    // A model's input limit below its window is a threshold of its own.
    assert!(!should_compact(272_000, 400_000, Some(272_000), R));
    assert!(should_compact(272_001, 400_000, Some(272_000), R));
    assert!(!should_compact(272_001, R, Some(272_000), R));
    // The settings' reserve moves the threshold.
    assert!(!should_compact(30_000, 36_384, None, 6_384));
    assert!(should_compact(30_001, 36_384, None, 6_384));
    assert!(should_compact(2, 1, None, 0));
    assert_eq!(
        (summary_tokens(16_384), turn_prefix_tokens(16_384)),
        (13_107, 8192)
    );
    assert_eq!((summary_tokens(1), turn_prefix_tokens(1)), (1, 1));
    assert_eq!(summary_tokens(u64::MAX), u64::MAX / 5);
}

#[test]
fn prompts_use_previous_summary_and_optional_focus() {
    let items = [json!({"role":"user","content":"new work"})];
    assert_eq!(
        prompt(&items, None, ""),
        format!("<conversation>\n[User]: new work\n</conversation>\n\n{PROMPT}")
    );
    assert_eq!(
        prompt(&items, Some("old summary"), "tests"),
        format!(
            "<conversation>\n[User]: new work\n</conversation>\n\n<previous-summary>\nold summary\n</previous-summary>\n\n{UPDATE_PROMPT}\n\nAdditional focus: tests"
        )
    );
    assert_eq!(
        previous_summary(&[summary_message("summary")]),
        Some("summary")
    );
}

#[test]
fn compaction_summarizes_older_items_and_resumes_compacted() {
    let (endpoint, server) = serve(vec![
        stream(&fixture::text_events(
            "first summary",
            fixture::known_usage(),
        )),
        stream(&fixture::text_events(
            "updated summary",
            fixture::known_usage(),
        )),
        stream(&fixture::text_events("continued", fixture::known_usage())),
    ]);
    let (mut agent, scratch) = agent(endpoint, "compact");
    let rates = scratch.0.join("output-rates.json");
    agent.rates = Some(rates.clone());
    let add_call = |agent: &mut Agent, name: &str, path: &str| {
        let arguments = json!({"path":path}).to_string();
        let id = format!("{name}-{path}");
        let call = json!({"type":"function_call","call_id":id,"name":name,"arguments":arguments});
        agent.add(call).unwrap();
        let output = json!({"type":"function_call_output","call_id":id,"output":"ok"});
        agent.add(output).unwrap();
    };
    let old = json!({"role":"user", "content":"remember the goal"});
    let recent = json!({"role":"user", "content":"recent work ".repeat(7000)});
    agent.add(old).unwrap();
    add_call(&mut agent, "read", "a.rs");
    add_call(&mut agent, "edit", "b.rs");
    add_call(&mut agent, "bash", "ignored.rs");
    agent.add(recent.clone()).unwrap();
    // No response of the current model gave this count, so the conversation is estimated.
    agent.usage.context_tokens = Some(30_000);
    let estimate = estimate(agent.conversation());
    let mut ui = Recorder::default();
    let cancel = AtomicBool::new(false);
    let first = agent
        .compact("file paths", None, &mut ui, &cancel)
        .unwrap()
        .unwrap();
    assert_eq!((first.kept_items, first.tokens_before), (1, estimate));
    assert_eq!(
        first.summary,
        "first summary\n\n<read-files>\na.rs\n</read-files>\n\n<modified-files>\nb.rs\n</modified-files>"
    );
    assert_eq!(agent.usage.context_tokens, None);
    // The footer is told the context is not known now, and the summary's tokens.
    let summary = Tokens {
        input: 7,
        output: 5,
        cache_read: 3,
        unpriced: true,
        ..Tokens::default()
    };
    assert_eq!(ui.usage.last(), Some(&(summary, None)));
    // A summary's rate is not a reply's, as in Scramjet.
    assert!(!rates.exists());
    assert_eq!(agent.conversation()[1], recent);
    assert_eq!(
        agent.conversation()[0]["content"],
        format!("{}{}{}", SUMMARY_PREFIX, first.summary, SUMMARY_SUFFIX)
    );
    let (session, resumed, _) = Session::open(agent.session_path()).unwrap();
    assert_eq!(resumed, agent.conversation());
    assert_eq!(session.context_tokens(), None);
    agent.session = session;
    add_call(&mut agent, "read", "c.rs");
    add_call(&mut agent, "read", "b.rs");
    let newest = json!({"role":"user", "content":"newer work ".repeat(8000)});
    agent.add(newest.clone()).unwrap();
    let second = agent.compact("", None, &mut ui, &cancel).unwrap().unwrap();
    assert_eq!(second.kept_items, 1);
    assert!(second.tokens_before > 20_000);
    assert_eq!(
        second.summary,
        "updated summary\n\n<read-files>\na.rs\nc.rs\n</read-files>\n\n<modified-files>\nb.rs\n</modified-files>"
    );
    let (session, resumed, prompts) = Session::open(agent.session_path()).unwrap();
    assert_eq!(resumed, agent.conversation());
    assert_eq!(prompts.len(), 3);
    assert_eq!(session.tokens().output, 2 * 5);
    agent.session = session;
    agent.conversation = resumed;
    agent.turn("continue", &mut ui, &cancel).unwrap();
    let requests = server.join().unwrap();
    for request in &requests[..2] {
        assert_eq!(request["instructions"], SYSTEM_PROMPT);
        assert!(request.get("tools").is_none());
        assert!(request.get("tool_choice").is_none());
        assert_eq!(request["input"].as_array().unwrap().len(), 1);
    }
    let first_prompt = requests[0]["input"][0]["content"].as_str().unwrap();
    assert!(first_prompt.contains("[User]: remember the goal"));
    assert!(!first_prompt.contains("recent work"));
    assert!(first_prompt.ends_with("Additional focus: file paths"));
    let second_prompt = requests[1]["input"][0]["content"].as_str().unwrap();
    assert!(second_prompt.contains(&format!(
        "<previous-summary>\n{}\n</previous-summary>",
        first.summary
    )));
    assert!(second_prompt.contains("[User]: recent work"));
    assert!(!second_prompt.contains("newer work"));
    assert_eq!(requests[2]["input"][1], newest);
    assert_eq!(
        requests[2]["input"][0]["content"],
        format!("{}{}{}", SUMMARY_PREFIX, second.summary, SUMMARY_SUFFIX)
    );
    assert!(requests[2]["input"][0].get(PRODUCER).is_none());
    assert_eq!(ui.replies, ["continued"]);
    assert!(ui.calls.is_empty());
}

#[test]
fn a_turn_cut_in_two_is_summarized_apart_from_the_history_before_it() {
    let (endpoint, server) = serve(vec![
        stream(&fixture::text_events("history", fixture::known_usage())),
        stream(&fixture::text_events("prefix", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "compact-split");
    let call = |id: &str, name: &str| json!({"type":"function_call","call_id":id,"name":name,"arguments":json!({"path":format!("{id}.rs")}).to_string()});
    let output =
        |id: &str, text: String| json!({"type":"function_call_output","call_id":id,"output":text});
    for item in [
        json!({"role":"user","content":"old goal"}),
        json!({"type":"message","role":"assistant","content":[{"text":"noted"}]}),
        json!({"role":"user","content":"long task"}),
        call("a", "read"),
        output("a", "x".repeat(90_000)),
        call("b", "edit"),
        output("b", "y".repeat(1000)),
        json!({"type":"message","role":"assistant","content":[{"text":"done"}]}),
    ] {
        agent.add(item).unwrap();
    }
    let mut ui = Recorder::default();
    let compacted = agent
        .compact("focus", None, &mut ui, &AtomicBool::new(false))
        .unwrap()
        .unwrap();
    assert_eq!(compacted.kept_items, 3);
    assert_eq!(
        compacted.summary,
        "history\n\n---\n\n**Turn Context (split turn):**\n\nprefix\n\n<read-files>\na.rs\n</read-files>"
    );
    assert_eq!(agent.conversation()[1]["call_id"], "b");
    let requests = server.join().unwrap();
    let prompt = |n: usize| {
        requests[n]["input"][0]["content"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert!(prompt(0).contains("[User]: old goal\n\n[Assistant]: noted\n</conversation>"));
    assert!(prompt(0).ends_with("Additional focus: focus"));
    assert!(prompt(1).starts_with(
        "<conversation>\n[User]: long task\n\n[Assistant tool calls]: read(path=\"a.rs\")"
    ));
    assert!(prompt(1).contains("[... 88000 more characters truncated]\n</conversation>"));
    assert!(prompt(1).ends_with("Focus on what's needed to understand the kept suffix."));
    assert_eq!(requests[0]["max_output_tokens"], 13_107);
    assert_eq!(requests[1]["max_output_tokens"], 8192);
}

#[test]
fn summaries_are_capped_as_scramjets_and_a_branch_summary_does_not_reason() {
    let text = |text: &str| stream(&fixture::text_events(text, fixture::known_usage()));
    let claude = messages_stream(&[
        json!({"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":"s"}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":1}}),
        json!({"type":"message_stop"}),
    ]);
    let (endpoint, server) = serve(vec![text("a"), text("b"), text("c"), claude]);
    let (mut agent, _scratch) = agent(endpoint, "summary-caps");
    agent.set_effort("high").unwrap();
    let mut ui = Recorder::default();
    let cancel = AtomicBool::new(false);
    let mut summarize = |agent: &mut Agent, purpose, tokens| {
        agent
            .summarize(
                "p".into(),
                purpose,
                tokens,
                &mut Spent::default(),
                &mut ui,
                &cancel,
            )
            .unwrap()
    };
    summarize(
        &mut agent,
        Purpose::Compaction(None),
        summary_tokens(16_384),
    );
    agent.info.output = Some(4000);
    summarize(&mut agent, Purpose::BranchSummary, 2048);
    agent.config.max_output_tokens = Some(1000);
    summarize(
        &mut agent,
        Purpose::Compaction(None),
        turn_prefix_tokens(16_384),
    );
    agent.config.max_output_tokens = None;
    agent.set_model("claude-opus-5-5").unwrap();
    summarize(&mut agent, Purpose::BranchSummary, 2048);
    let bodies = server.join().unwrap();
    assert_eq!(bodies[0]["max_output_tokens"], 13_107);
    assert_eq!(
        bodies[0]["reasoning"],
        json!({"summary":"auto","effort":"high"})
    );
    assert_eq!(bodies[1]["max_output_tokens"], 2048);
    assert_eq!(
        bodies[1]["reasoning"],
        json!({"summary":"auto","effort":"none"})
    );
    assert_eq!(bodies[2]["max_output_tokens"], 1000);
    assert_eq!(bodies[3]["max_tokens"], 2048);
    assert!(bodies[3].get("thinking").is_none(), "{}", bodies[3]);
    assert!(bodies[3].get("output_config").is_none());
}

#[test]
fn a_reused_summary_keeps_one_file_list() {
    let (endpoint, server) = serve(vec![stream(&fixture::text_events(
        "prefix",
        fixture::known_usage(),
    ))]);
    let (mut agent, _scratch) = agent(endpoint, "compact-reuse");
    let previous = "earlier\n\n<read-files>\na.rs\n</read-files>";
    agent
        .session
        .append(
            &json!({"type":"compaction","summary":previous,"first_kept":0,"read_files":["a.rs"]}),
        )
        .unwrap();
    agent.conversation = vec![summary_message(previous)];
    let call = |id: &str| json!({"type":"function_call","call_id":id,"name":"write","arguments":json!({"path":"a.rs"}).to_string()});
    let output =
        |id: &str, text: String| json!({"type":"function_call_output","call_id":id,"output":text});
    for item in [
        json!({"role":"user","content":"long task"}),
        call("a"),
        output("a", "x".repeat(90_000)),
        call("b"),
        output("b", "ok".into()),
    ] {
        agent.add(item).unwrap();
    }
    let compacted = agent
        .compact("", None, &mut Recorder::default(), &AtomicBool::new(false))
        .unwrap()
        .unwrap();
    assert_eq!(
        compacted.summary,
        "earlier\n\n---\n\n**Turn Context (split turn):**\n\nprefix\n\n<modified-files>\na.rs\n</modified-files>"
    );
    assert_eq!(server.join().unwrap().len(), 1);
}

#[test]
fn failed_or_textless_compactions_leave_history_unchanged() {
    let mut failed = fixture::text_events("partial", fixture::known_usage());
    let terminal = failed.last_mut().unwrap();
    terminal["type"] = json!("response.failed");
    terminal["response"]["status"] = json!("failed");
    terminal["response"]["error"] = json!({"code":"invalid_prompt","message":"Invalid prompt"});
    let (endpoint, server) = serve(vec![
        stream(&failed),
        stream(&fixture::text_events(" ", fixture::known_usage())),
        stream(&fixture::call_events("{}", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "compact-failure");
    agent.add(json!({"role":"user","content":"old"})).unwrap();
    agent
        .add(json!({"role":"user","content":"recent ".repeat(12000)}))
        .unwrap();
    let before = agent.conversation().to_vec();
    let log = std::fs::read(agent.session_path()).unwrap();
    let mut ui = Recorder::default();
    for _ in 0..3 {
        assert!(
            agent
                .compact("", None, &mut ui, &AtomicBool::new(false))
                .is_err()
        );
        assert_eq!(agent.conversation(), before);
        assert_eq!(std::fs::read(agent.session_path()).unwrap(), log);
    }
    assert!(matches!(
        agent.compact("", None, &mut ui, &AtomicBool::new(true)),
        Err(AgentError::Cancelled)
    ));
    assert_eq!(agent.conversation(), before);
    assert_eq!(server.join().unwrap().len(), 3);
    assert!(ui.calls.is_empty());
    assert!(ui.replies.is_empty());
    assert!(ui.retries.is_empty());
}

#[test]
fn short_history_compaction_is_a_no_op_without_a_request() {
    let (mut agent, _scratch) = agent(([127, 0, 0, 1], 9).into(), "compact-short");
    let mut ui = Recorder::default();
    let cancel = AtomicBool::new(false);
    assert!(agent.compact("", None, &mut ui, &cancel).unwrap().is_none());
    agent.add(json!({"role":"user","content":"hi"})).unwrap();
    let log = std::fs::read(agent.session_path()).unwrap();
    assert!(agent.compact("", None, &mut ui, &cancel).unwrap().is_none());
    assert_eq!(std::fs::read(agent.session_path()).unwrap(), log);
    assert_eq!(agent.usage.requests, 0);
}

#[test]
fn a_summary_of_reasoning_only_is_asked_for_again_without_reasoning() {
    let reasoning = json!({"type":"reasoning","id":"rs_1","status":"completed",
        "summary":[{"type":"summary_text","text":"thinking"}]});
    let only_reasoning = || {
        stream(&[
            json!({"type":"response.created","response":{"id":"resp_1","status":"in_progress","output":[]}}),
            json!({"type":"response.output_item.added","output_index":0,
                "item":{"type":"reasoning","id":"rs_1","summary":[]}}),
            json!({"type":"response.output_item.done","output_index":0,"item":reasoning}),
            json!({"type":"response.completed","response":{"id":"resp_1","status":"completed",
                "output":[reasoning],"usage":fixture::known_usage()}}),
        ])
    };
    let (endpoint, server) = serve(vec![
        only_reasoning(),
        stream(&fixture::text_events("summary", fixture::known_usage())),
        only_reasoning(),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "summary-reasoning-only");
    agent.set_effort("high").unwrap();
    let mut ui = Recorder::default();
    let cancel = AtomicBool::new(false);
    let mut spent = Spent::default();
    let mut summarize = |agent: &mut Agent, purpose| {
        agent.summarize("p".into(), purpose, 2048, &mut spent, &mut ui, &cancel)
    };
    assert_eq!(
        summarize(&mut agent, Purpose::Compaction(None)).unwrap(),
        "summary"
    );
    // Already asked without reasoning: not asked again.
    assert_eq!(
        summarize(&mut agent, Purpose::BranchSummary)
            .unwrap_err()
            .to_string(),
        "provider: the model returned no summary"
    );
    let bodies = server.join().unwrap();
    let efforts: Vec<_> = bodies
        .iter()
        .map(|body| &body["reasoning"]["effort"])
        .collect();
    assert_eq!(efforts, ["high", "none", "none"]);
}

/// Usage of a response that filled `total` tokens of context.
fn full_usage(total: u64) -> Value {
    json!({"input_tokens": total - 10, "output_tokens": 10, "total_tokens": total})
}

#[test]
fn a_resumed_session_knows_its_context_size_until_a_compaction() {
    let (endpoint, server) = serve(vec![
        stream(&fixture::text_events("first answer", full_usage(29_000))),
        stream(&fixture::text_events("summary", fixture::known_usage())),
        stream(&fixture::text_events("continued", fixture::known_usage())),
    ]);
    let (mut first, scratch) = agent(endpoint, "resume-context");
    let cancel = AtomicBool::new(false);
    first
        .turn("initial", &mut Recorder::default(), &cancel)
        .unwrap();
    first
        .add(json!({"role":"user", "content":"recent work ".repeat(7000)}))
        .unwrap();
    let path = first.session_path().to_owned();
    drop(first);

    let config = AgentConfig {
        providers: crate::agent::tests::serving(endpoint),
        model: "m".into(),
        root: scratch.0.clone(),
        effort: None,
        max_output_tokens: None,
        ask: false,
        retries: Default::default(),
        compacting: Default::default(),
        tools: crate::agent::DEFAULT_TOOLS.map(String::from).to_vec(),
        harness_off: Vec::new(),
        only_tools: None,
        command_sets: Vec::new(),
        skills: Vec::new(),
        skill_options: Default::default(),
        claude_code: crate::agent::ClaudeCode::ALL,
        prompt: Default::default(),
        mcp_servers: Vec::new(),
        mcp_disabled: Vec::new(),
        sandbox: None,
        session_dir: None,
    };
    let mut resumed = Agent::start(config, SessionChoice::Open(path.clone())).unwrap();
    assert_eq!(resumed.usage.context_tokens, Some(29_000));
    resumed.set_context_window(Some(30_000));
    let mut ui = Recorder::default();
    resumed.turn("continue", &mut ui, &cancel).unwrap();
    assert_eq!(ui.compactions.len(), 1);
    assert_eq!(ui.compactions[0].2, Some(AutoCompaction::Threshold));
    assert_eq!(ui.replies, ["continued"]);
    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[1]["instructions"], SYSTEM_PROMPT);
    assert!(!requests[2].to_string().contains("\"_scramjet_"));
    let (session, _, _) = Session::open(&path).unwrap();
    assert_eq!(session.context_tokens(), Some(15));

    // Saved before the compaction, the first answer's count is not trusted after it.
    let text = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let compaction = lines
        .iter()
        .position(|line| line.contains("\"type\":\"compaction\""))
        .unwrap();
    assert!(
        lines[..compaction]
            .concat()
            .contains("\"_scramjet_context_tokens\":29000")
    );
    let cut = scratch.0.join("cut.jsonl");
    std::fs::write(&cut, lines[..=compaction].join("\n")).unwrap();
    assert_eq!(Session::open(&cut).unwrap().0.context_tokens(), None);
}

/// A conversation with a small old prompt and ~21k tokens of recent work to keep.
fn seed_long_conversation(agent: &mut Agent) {
    agent
        .add(json!({"role":"user", "content":"remember the goal"}))
        .unwrap();
    agent
        .add(json!({"role":"user", "content":"recent work ".repeat(7000)}))
        .unwrap();
}

#[test]
fn with_automatic_compaction_off_only_compact_compacts() {
    let (endpoint, server) = serve(vec![
        stream(&fixture::text_events("done", full_usage(10_000))),
        stream(&overflow_events()),
        stream(&fixture::text_events("summary", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "auto-off");
    seed_long_conversation(&mut agent);
    agent.set_context_window(Some(20_000));
    agent.set_compacting(Compacting {
        automatic: false,
        ..Default::default()
    });
    let mut ui = Recorder::default();
    let cancel = AtomicBool::new(false);
    agent.turn("continue", &mut ui, &cancel).unwrap();
    let error = agent.turn("more", &mut ui, &cancel).unwrap_err();
    assert_eq!(
        error.to_string(),
        "context overflow: test/m: provider error: Your input exceeds the context window of this \
model. (automatic compaction is off: /compact, or turn it on in /settings)"
    );
    assert!(ui.compactions.is_empty());
    assert!(agent.compact("", None, &mut ui, &cancel).unwrap().is_some());
    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[2]["instructions"], SYSTEM_PROMPT);
}

#[test]
fn the_settings_reserve_and_kept_tokens_say_when_and_how_far() {
    let (endpoint, server) = serve(vec![stream(&fixture::text_events(
        "done",
        full_usage(70_000),
    ))]);
    let (mut roomy, _scratch) = agent(endpoint, "auto-reserve-small");
    seed_long_conversation(&mut roomy);
    roomy.set_context_window(Some(80_000));
    roomy.set_compacting(Compacting {
        reserve: 5_000,
        ..Default::default()
    });
    let mut ui = Recorder::default();
    let cancel = AtomicBool::new(false);
    roomy.turn("continue", &mut ui, &cancel).unwrap();
    assert_eq!(server.join().unwrap().len(), 1);
    assert!(ui.compactions.is_empty());

    let (endpoint, server) = serve(vec![
        stream(&fixture::text_events("done", full_usage(70_000))),
        stream(&fixture::text_events("summary", fixture::known_usage())),
        stream(&fixture::text_events("prefix", fixture::known_usage())),
    ]);
    let (mut tight, _scratch) = agent(endpoint, "auto-reserve-large");
    seed_long_conversation(&mut tight);
    tight.set_context_window(Some(80_000));
    tight.set_compacting(Compacting {
        reserve: 12_000,
        keep_recent: 1,
        ..Default::default()
    });
    tight.turn("continue", &mut ui, &cancel).unwrap();
    assert_eq!(
        ui.compactions,
        [(70_000, 1, Some(AutoCompaction::Threshold))]
    );
    let requests = server.join().unwrap();
    assert_eq!(requests[1]["max_output_tokens"], 9_600);
    // Keeping one token cuts the last turn: its start is summarized apart.
    assert_eq!(requests[2]["max_output_tokens"], 6_000);
    assert!(
        requests[1]["input"][0]["content"]
            .as_str()
            .unwrap()
            .contains("recent work recent work")
    );
}

#[test]
fn a_full_context_is_compacted_after_the_turn() {
    let (endpoint, server) = serve(vec![
        stream(&fixture::text_events("done", full_usage(70_000))),
        stream(&fixture::text_events("summary", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "auto-threshold");
    seed_long_conversation(&mut agent);
    agent.set_context_window(Some(80_000));
    let mut ui = Recorder::default();
    agent
        .turn("continue", &mut ui, &AtomicBool::new(false))
        .unwrap();
    assert_eq!(ui.replies, ["done"]);
    assert_eq!(
        ui.compactions,
        [(70_000, 3, Some(AutoCompaction::Threshold))]
    );
    assert_eq!(
        ui.waits,
        [
            Purpose::Reply,
            Purpose::Compaction(Some(AutoCompaction::Threshold))
        ]
    );
    // The turn ends after compacting: no further request is sent.
    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1]["instructions"], SYSTEM_PROMPT);
    assert!(
        requests[1]["input"][0]["content"]
            .as_str()
            .unwrap()
            .contains("[User]: remember the goal")
    );
    assert_eq!(agent.usage.context_tokens, None);
    assert!(ui.calls.is_empty());
    assert!(ui.retries.is_empty());
}

#[test]
fn a_failed_automatic_compaction_is_reported_as_such_after_the_reply() {
    let (endpoint, server) = serve(vec![
        stream(&fixture::text_events("done", full_usage(70_000))),
        b"HTTP/1.1 400 Bad Request\r\ncontent-length: 4\r\n\r\nnope".to_vec(),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "auto-threshold-failed");
    seed_long_conversation(&mut agent);
    agent.set_context_window(Some(80_000));
    let mut ui = Recorder::default();
    let error = agent
        .turn("continue", &mut ui, &AtomicBool::new(false))
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "automatic compaction failed: provider: test/m: HTTP 400 Bad Request: nope"
    );
    assert_eq!(server.join().unwrap().len(), 2);
    assert_eq!(ui.replies, ["done"]);
    assert!(ui.compactions.is_empty());
    // The reply, then the error, which a resume shows.
    assert_eq!(agent.conversation().len(), 5);
    assert_eq!(
        agent.conversation()[4],
        json!({"type":"turn_stopped","error":error.to_string()})
    );
}

#[test]
fn a_turn_left_without_a_reply_is_compacted_before_the_next_prompt() {
    let (endpoint, server) = serve(vec![
        stream(&fixture::text_events(
            "counted by another model",
            full_usage(100),
        )),
        b"HTTP/1.1 400 Bad Request\r\ncontent-length: 4\r\n\r\nnope".to_vec(),
        stream(&fixture::text_events("sent anyway", full_usage(100))),
        stream(&fixture::text_events("summary", full_usage(100))),
        stream(&fixture::text_events("compacted first", full_usage(100))),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "auto-before-prompt");
    agent.set_context_window(Some(80_000));
    // A turn cancelled after a tool call: its output is not in the last response's count.
    let cancelled = |producer: &str| {
        vec![
            json!({"role":"user","content":"old goal"}),
            json!({"type":"message","role":"assistant","content":[{"text":"noted"}],"_scramjet_model":producer}),
            json!({"role":"user","content":"big task ".repeat(9000)}),
            json!({"type":"function_call","call_id":"a","name":"read","arguments":"{}","_scramjet_model":producer}),
            json!({"type":"function_call_output","call_id":"a","output":"y".repeat(20_000)}),
        ]
    };
    let mut ui = Recorder::default();
    for (producer, prompt) in [("other", "one"), ("m", "two"), ("m", "three")] {
        agent.conversation = cancelled(producer);
        agent.usage.context_tokens = Some(60_000);
        agent
            .turn(prompt, &mut ui, &AtomicBool::new(false))
            .unwrap();
    }
    assert_eq!(
        ui.replies,
        ["counted by another model", "sent anyway", "compacted first"]
    );
    assert_eq!(
        ui.failed_compactions,
        ["provider: test/m: HTTP 400 Bad Request: nope"]
    );
    assert_eq!(
        ui.compactions,
        [(65_000, 3, Some(AutoCompaction::Threshold))]
    );
    assert_eq!(
        ui.waits,
        [
            Purpose::Reply,
            Purpose::Compaction(Some(AutoCompaction::Threshold)),
            Purpose::Reply,
            Purpose::Compaction(Some(AutoCompaction::Threshold)),
            Purpose::Reply
        ]
    );
    let requests = server.join().unwrap();
    assert_eq!(requests[0]["input"].as_array().unwrap().len(), 6);
    assert_eq!(requests[2]["input"].as_array().unwrap().len(), 6);
    assert_eq!(requests[2]["input"][5]["content"], "two");
    assert!(
        requests[3]["input"][0]["content"]
            .as_str()
            .unwrap()
            .contains("[User]: old goal\n\n[Assistant]: noted\n</conversation>")
    );
    let input = requests[4]["input"].as_array().unwrap();
    assert_eq!(input.len(), 5);
    assert_eq!(input[0], summary_message("summary"));
    assert_eq!(input[4]["content"], "three");
}

#[test]
fn the_threshold_needs_a_known_window_and_a_full_enough_context() {
    let (endpoint, server) = serve(vec![stream(&fixture::text_events(
        "done",
        full_usage(1_000_000),
    ))]);
    let (mut unknown, _scratch) = agent(endpoint, "auto-threshold-unknown");
    let mut ui = Recorder::default();
    unknown
        .turn("hi", &mut ui, &AtomicBool::new(false))
        .unwrap();
    assert_eq!(server.join().unwrap().len(), 1);
    assert!(ui.compactions.is_empty());

    let (endpoint, server) = serve(vec![stream(&fixture::text_events(
        "done",
        fixture::known_usage(),
    ))]);
    let (mut low, _scratch) = agent(endpoint, "auto-threshold-low");
    low.set_context_window(Some(20_000));
    low.turn("hi", &mut ui, &AtomicBool::new(false)).unwrap();
    assert_eq!(server.join().unwrap().len(), 1);
    assert!(ui.compactions.is_empty());
}

/// A stream that ends with the provider saying the input exceeded the context window.
fn overflow_events() -> Vec<Value> {
    let mut events = fixture::text_events("partial", fixture::known_usage());
    events.truncate(4);
    events.push(json!({"type":"error","code":"context_length_exceeded",
        "message":"Your input exceeds the context window of this model."}));
    events
}

#[test]
fn the_threshold_check_comes_before_each_request_of_a_turn() {
    let call = || {
        let events = fixture::call_events(r#"{"command":"true"}"#, full_usage(23_000));
        let text = serde_json::to_string(&events).unwrap();
        stream(&serde_json::from_str::<Vec<Value>>(&text.replace("\"inert\"", "\"bash\"")).unwrap())
    };
    let run = |runtime: Option<crate::agent::local::Runtime>, name: &str| {
        let mut responses = Vec::new();
        if runtime.is_some() {
            responses.extend(runtime_says("m", 30_000));
        }
        responses.push(call());
        responses.push(stream(&fixture::text_events(
            "summary",
            fixture::known_usage(),
        )));
        responses.push(stream(&fixture::text_events(
            "done",
            fixture::known_usage(),
        )));
        let (endpoint, server) = serve(responses);
        let (mut agent, _scratch) = agent(endpoint, name);
        agent.set_context_window(Some(30_000));
        agent.info.runtime = runtime;
        let model = agent.config.model.clone();
        (agent.runtime_windows).insert(model, super::super::turn::RuntimeWindow::Read(30_000));
        // Below the threshold with the system prompt and tools, which a runtime's check counts.
        for content in ["remember the goal".to_owned(), "recent work ".repeat(3000)] {
            agent
                .add(json!({"role":"user", "content":content}))
                .unwrap();
        }
        let mut ui = Recorder::default();
        agent.turn("go", &mut ui, &AtomicBool::new(false)).unwrap();
        let requests = server.join().unwrap();
        (
            ui,
            requests
                .into_iter()
                .filter(|body| !body.is_null())
                .collect::<Vec<_>>(),
        )
    };
    // Ollama answers a prompt past its window, cut, and vLLM with a shorter reply: on
    // either, as on any provider, compaction comes before the request.
    for (runtime, name) in [
        (
            Some(crate::agent::local::Runtime::Ollama),
            "runtime-threshold",
        ),
        (None, "provider-threshold"),
    ] {
        let (ui, requests) = run(runtime, name);
        assert_eq!(
            ui.waits,
            [
                Purpose::Reply,
                Purpose::Compaction(Some(AutoCompaction::Threshold)),
                Purpose::Reply
            ]
        );
        let last = requests.len() - 1;
        assert_eq!(requests[last]["input"][0], summary_message("summary"));
        assert_eq!(
            requests[last]["input"].as_array().unwrap().last().unwrap()["type"],
            "function_call_output"
        );
    }
}

#[test]
fn a_failed_compaction_within_a_turn_is_tried_again_once_the_context_grows() {
    let call = |total| {
        let events = fixture::call_events(r#"{"command":"true"}"#, full_usage(total));
        let text = serde_json::to_string(&events).unwrap();
        stream(&serde_json::from_str::<Vec<Value>>(&text.replace("\"inert\"", "\"bash\"")).unwrap())
    };
    let failure = || b"HTTP/1.1 400 Bad Request\r\ncontent-length: 4\r\n\r\nnope".to_vec();
    // A window of 30,000 compacts from 22,500 and tries again 1,500 tokens after a failure.
    let (endpoint, server) = serve(vec![
        call(23_000),
        failure(),
        call(24_000),
        call(24_500),
        failure(),
        call(26_000),
        failure(),
        call(28_000),
        call(30_000),
        stream(&fixture::text_events("done", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "within-turn-retry");
    agent.set_context_window(Some(30_000));
    for content in ["remember the goal".to_owned(), "recent work ".repeat(3000)] {
        agent
            .add(json!({"role":"user", "content":content}))
            .unwrap();
    }
    let mut ui = Recorder::default();
    agent.turn("go", &mut ui, &AtomicBool::new(false)).unwrap();
    let compaction = Purpose::Compaction(Some(AutoCompaction::Threshold));
    let reply = Purpose::Reply;
    // After three failures none is tried until the next turn.
    assert_eq!(
        ui.waits,
        [
            reply, compaction, reply, reply, compaction, reply, compaction, reply, reply, reply
        ]
    );
    assert_eq!(ui.failed_compactions.len(), 3);
    assert_eq!(ui.replies, ["done"]);
    assert_eq!(server.join().unwrap().len(), 10);
}

#[test]
fn a_runtime_models_count_below_chars_over_4_does_not_hold_compaction_back() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    // A 30,000-token window, so a threshold of 22,500; the first request is about 22,000
    // tokens at chars/4, and a 16,000-character output adds 4,000 more.
    let run = |runtime: crate::agent::local::Runtime, input: u64, name: &str| {
        let arguments = json!({"command": "head -c 16000 /dev/zero | tr '\\0' x"});
        let usage = json!({"input_tokens": input, "output_tokens": 10,
            "total_tokens": input + 10});
        let events = fixture::call_events(&arguments.to_string(), usage);
        let text = serde_json::to_string(&events).unwrap();
        let call = serde_json::from_str::<Vec<Value>>(&text.replace("\"inert\"", "\"bash\""));
        let [models, version] = runtime_says("m", 30_000);
        let (endpoint, server) = serve(vec![
            models,
            version,
            stream(&call.unwrap()),
            stream(&fixture::text_events("summary", fixture::known_usage())),
            stream(&fixture::text_events("done", fixture::known_usage())),
        ]);
        let (mut agent, _scratch) = agent(endpoint, name);
        agent.set_context_window(Some(30_000));
        agent.info.runtime = Some(runtime);
        let model = agent.config.model.clone();
        (agent.runtime_windows).insert(model, super::super::turn::RuntimeWindow::Read(30_000));
        let base = request_estimate(&agent.request());
        assert!(base < 20_000);
        let filler = "word ".repeat(((21_900 - base) * 4 / 50) as usize);
        for _ in 0..10 {
            agent.add(json!({"role":"user", "content":filler})).unwrap();
        }
        let mut ui = Recorder::default();
        agent.turn("go", &mut ui, &AtomicBool::new(false)).unwrap();
        drop(server);
        ui.waits
    };
    let compacted = [
        Purpose::Reply,
        Purpose::Compaction(Some(AutoCompaction::Threshold)),
        Purpose::Reply,
    ];
    // A runtime's lower count does not hold compaction back: the larger, chars/4, decides.
    for (runtime, name) in [
        (crate::agent::local::Runtime::Ollama, "ollama"),
        (crate::agent::local::Runtime::LlamaCpp, "llama-cpp"),
        (crate::agent::local::Runtime::Other, "other"),
    ] {
        assert_eq!(run(runtime, 12_000, name), compacted);
    }
}

/// A turn on an Ollama model with a `window`: a 4,000-character output, then a 60,000 one,
/// then a reply. Returns the agent, what it showed and the requests.
fn large_output_turn(window: u64, name: &str) -> (Agent, ScratchDir, Recorder, Vec<Value>) {
    let call = |chars: u64, total: u64| {
        let arguments = json!({"command": format!("head -c {chars} /dev/zero | tr '\\0' x")});
        let events = fixture::call_events(&arguments.to_string(), full_usage(total));
        let text = serde_json::to_string(&events).unwrap();
        stream(&serde_json::from_str::<Vec<Value>>(&text.replace("\"inert\"", "\"bash\"")).unwrap())
    };
    let [models, version] = runtime_says("m", window);
    let (endpoint, server) = serve(vec![
        models,
        version,
        call(4_000, 1_000),
        call(60_000, 3_000),
        stream(&fixture::text_events("prefix", fixture::known_usage())),
        stream(&fixture::text_events("done", fixture::known_usage())),
    ]);
    let (mut agent, scratch) = agent(endpoint, name);
    agent.set_context_window(Some(window));
    agent.info.runtime = Some(crate::agent::local::Runtime::Ollama);
    let model = agent.config.model.clone();
    (agent.runtime_windows).insert(model, super::super::turn::RuntimeWindow::Read(window));
    let mut ui = Recorder::default();
    agent.turn("go", &mut ui, &AtomicBool::new(false)).unwrap();
    let requests = server.join().unwrap();
    let requests: Vec<Value> = requests
        .into_iter()
        .filter(|body| !body.is_null())
        .collect();
    for request in &requests {
        let text = request.to_string();
        for saved in text.split("; all of it is in ").skip(1) {
            let _ = std::fs::remove_file(saved.split(']').next().unwrap());
        }
    }
    (agent, scratch, ui, requests)
}

#[test]
fn a_runtime_model_compacts_before_an_output_too_large_to_keep_and_cuts_it_to_fit() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    let (agent, _scratch, ui, requests) = large_output_turn(16_000, "runtime-output-cut");
    // The first output fits; the second, cut at the tool's 50 KB, alone passes
    // `keepRecentTokens` (4,000 here) and the window: the turn's start and first call are
    // summarized, the second call is kept, and its output is cut to half the room the rest
    // of the request leaves below the window (about 9,800 tokens of 16,000) at two
    // characters a token, the session keeping it whole.
    assert_eq!(
        ui.waits,
        [
            Purpose::Reply,
            Purpose::Reply,
            Purpose::Compaction(Some(AutoCompaction::Threshold)),
            Purpose::Reply
        ]
    );
    let input = requests[3]["input"].as_array().unwrap();
    assert_eq!(input.len(), 3);
    assert!(text(&input[0]).contains("prefix"));
    assert_eq!(input[1]["type"], "function_call");
    let sent = tools::result_text(&input[2]["output"]);
    assert!(sent.len() < 8_000 && sent.len() > 4_000, "{}", sent.len());
    assert!(sent.starts_with("[Output truncated") && sent.trim_end().ends_with("xxxx"));
    assert!(sent.contains("characters cut here: the whole output does not fit m's 16000"));
    assert!(request_estimate(&requests[3]) <= 12_000);
    let kept = (agent.conversation.iter())
        .rfind(|item| item["type"] == "function_call_output")
        .unwrap();
    assert!(tools::result_text(&kept["output"]).len() > 40_000);
    let notices: Vec<&String> = (ui.shown.iter())
        .filter(|s| s.starts_with("notice"))
        .collect();
    assert_eq!(notices.len(), 1);
    assert!(
        notices[0].contains("Cut a tool output in the middle")
            && notices[0].contains("m's 16000-token window"),
        "{notices:?}"
    );
}

#[test]
fn a_runtime_model_whose_instructions_and_tools_alone_pass_the_window_cuts_nothing_and_says_so() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    // The test agent's instructions and tools are about 9,800 tokens, past an 8,000-token
    // window: cutting outputs cannot make a request fit.
    let (_agent, _scratch, ui, requests) = large_output_turn(8_000, "runtime-output-kept");
    let outputs: Vec<String> = (requests.iter())
        .flat_map(|request| request["input"].as_array().unwrap())
        .filter(|item| item["type"] == "function_call_output")
        .map(|item| tools::result_text(&item["output"]))
        .collect();
    assert!(outputs.iter().any(|output| output.len() > 40_000));
    assert!(
        !outputs
            .iter()
            .any(|output| output.contains("characters cut here"))
    );
    let notices: Vec<&String> = (ui.shown.iter())
        .filter(|s| s.starts_with("notice"))
        .collect();
    assert_eq!(notices.len(), 1);
    assert!(
        notices[0].contains("past m's 8000-token window")
            && notices[0].contains("Ollama drops the conversation's start"),
        "{notices:?}"
    );
}

#[test]
fn outputs_are_cut_largest_first_to_fit_their_budget() {
    let output = |text: String| json!({"type":"function_call_output","call_id":"a","output":text});
    let mut input = vec![
        json!({"role":"user","content":"x".repeat(5_000)}),
        output("a".repeat(500)),
        output(format!("{}{}", "b".repeat(5_000), "c".repeat(5_000))),
        output("d".repeat(3_000)),
        json!({"type":"function_call_output","call_id":"i","output":[{"type":"input_image"}]}),
    ];
    let note = |chars: usize| format!("[{chars} cut]");
    assert_eq!(fit_outputs(&mut input, 20_000, note), 0);
    assert_eq!(fit_outputs(&mut input, 4_500, note), 2);
    let sizes: Vec<usize> = (input[1..4].iter())
        .map(|item| item["output"].as_str().unwrap().chars().count())
        .collect();
    assert_eq!(sizes[0], 500);
    assert!(sizes.iter().sum::<usize>() <= 4_500, "{sizes:?}");
    assert!(sizes[1] >= 1_900 && sizes[1] == sizes[2], "{sizes:?}");
    let cut = input[2]["output"].as_str().unwrap();
    assert!(cut.starts_with("bbb") && cut.ends_with("ccc"));
    assert!(cut.contains(" cut]"));
    assert_eq!(input[0]["content"].as_str().unwrap().len(), 5_000);
}

#[test]
fn a_known_window_keeps_at_most_a_quarter_of_itself_in_reserve_and_whole() {
    let (mut agent, _scratch) = agent(([127, 0, 0, 1], 9).into(), "window-quarter");
    agent.set_context_window(None);
    assert_eq!(agent.reserve_and_kept(), (16_384, 20_000));
    agent.set_context_window(Some(40_960));
    assert_eq!(agent.reserve_and_kept(), (10_240, 10_240));
    agent.info.runtime = Some(crate::agent::local::Runtime::Ollama);
    assert_eq!(agent.reserve_and_kept(), (10_240, 10_240));
    assert!(!agent.full(30_720, 40_960));
    assert!(agent.full(30_721, 40_960));
    // A smaller setting stays, and so do both on a window four times theirs or more.
    agent.set_compacting(Compacting {
        reserve: 4_000,
        ..Default::default()
    });
    assert_eq!(agent.reserve_and_kept(), (4_000, 10_240));
    agent.set_compacting(Compacting::default());
    agent.set_context_window(Some(131_072));
    assert_eq!(agent.reserve_and_kept(), (16_384, 20_000));
}

#[test]
fn an_overflowing_request_is_compacted_and_sent_again() {
    let (endpoint, server) = serve(vec![
        stream(&overflow_events()),
        stream(&fixture::text_events("summary", fixture::known_usage())),
        stream(&fixture::text_events("done", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "auto-overflow");
    seed_long_conversation(&mut agent);
    let mut ui = Recorder::default();
    agent
        .turn("continue", &mut ui, &AtomicBool::new(false))
        .unwrap();
    assert_eq!(ui.replies, ["done"]);
    assert!(matches!(
        ui.compactions[..],
        [(_, 2, Some(AutoCompaction::Overflow))]
    ));
    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[1]["instructions"], SYSTEM_PROMPT);
    let retried = requests[2]["input"].as_array().unwrap();
    assert_eq!(
        retried[0]["content"],
        format!("{}summary{}", SUMMARY_PREFIX, SUMMARY_SUFFIX)
    );
    assert_eq!(retried[2], json!({"role":"user","content":"continue"}));
    assert!(ui.calls.is_empty());
    assert!(ui.retries.is_empty());
}

#[test]
fn a_second_overflow_fails_the_turn_with_a_clear_message() {
    let (endpoint, server) = serve(vec![
        stream(&overflow_events()),
        stream(&fixture::text_events("summary", fixture::known_usage())),
        stream(&overflow_events()),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "auto-overflow-twice");
    seed_long_conversation(&mut agent);
    let mut ui = Recorder::default();
    let error = agent
        .turn("continue", &mut ui, &AtomicBool::new(false))
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "context overflow: test/m: provider error: Your input exceeds the context window of this \
model. (again after compacting once; reduce the context or switch to a larger-context model)"
    );
    assert_eq!(server.join().unwrap().len(), 3);
    assert_eq!(ui.compactions.len(), 1);
    assert!(ui.replies.is_empty());
    assert!(ui.retries.is_empty());
}

#[test]
fn an_overflow_that_cannot_compact_fails_the_turn() {
    let (endpoint, server) = serve(vec![stream(&overflow_events())]);
    let (mut agent, _scratch) = agent(endpoint, "auto-overflow-nothing");
    let mut ui = Recorder::default();
    let error = agent
        .turn("hi", &mut ui, &AtomicBool::new(false))
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "context overflow: test/m: provider error: Your input exceeds the context window of this \
model. (nothing is old enough to compact)"
    );
    assert_eq!(server.join().unwrap().len(), 1);
    assert!(ui.compactions.is_empty());
    assert!(ui.replies.is_empty());
    assert!(ui.retries.is_empty());
}

#[test]
fn pre_and_post_compact_hooks_block_instruct_and_see_the_summary() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    let (endpoint, server) = serve(vec![
        stream(&overflow_events()),
        stream(&fixture::text_events("summary", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "compact-hooks");
    let root = agent.root().to_owned();
    let settings = json!({
        "PreCompact": [
            {"matcher": "manual", "hooks": [{"type": "command",
                "command": "cat >> pre.jsonl; echo >> pre.jsonl; echo Keep the file names"}]},
            {"matcher": "auto", "hooks": [{"type": "command",
                "command": "echo Commit first >&2; exit 2"}]},
        ],
        "PostCompact": [{"hooks": [{"type": "command",
            "command": "cat >> post.jsonl; echo '{\"systemMessage\": \"dropped\"}'"}]}],
    });
    let mut warnings = Vec::new();
    let hooks = crate::agent::hooks::Hooks::read(&settings, "settings.json", &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    agent.set_hooks(std::sync::Arc::new(hooks));
    seed_long_conversation(&mut agent);
    let mut ui = Recorder::default();
    let cancel = AtomicBool::new(false);
    // A blocked compaction after an overflow ends the turn on the overflow.
    let error = agent.turn("continue", &mut ui, &cancel).unwrap_err();
    assert!(matches!(error, AgentError::ContextOverflow(_)), "{error}");
    let said = error.to_string();
    assert!(
        said.ends_with("(compaction blocked by PreCompact hook: Commit first)"),
        "{said}"
    );
    assert!(ui.compactions.is_empty());
    let before = agent.conversation().to_vec();
    // A blocked compaction past the threshold leaves the conversation as it was.
    let blocked = agent.compact("", Some(AutoCompaction::Threshold), &mut ui, &cancel);
    let Err(blocked) = blocked else {
        panic!("a compaction ran");
    };
    assert_eq!(agent.conversation(), before);
    assert_eq!(
        blocked.to_string(),
        "compaction blocked by PreCompact hook: Commit first"
    );
    let compaction = agent.compact("the plan", None, &mut ui, &cancel).unwrap();
    let summary = compaction.unwrap().summary;
    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 2);
    let asked = requests[1]["input"].to_string();
    assert!(
        asked.contains(r"Additional focus: the plan\nKeep the file names"),
        "{asked}"
    );
    let read = |name: &str| -> Value {
        serde_json::from_str(std::fs::read_to_string(root.join(name)).unwrap().trim()).unwrap()
    };
    let pre = read("pre.jsonl");
    assert_eq!(pre["hook_event_name"], "PreCompact");
    assert_eq!(pre["trigger"], "manual");
    assert_eq!(pre["custom_instructions"], "the plan");
    let post = read("post.jsonl");
    assert_eq!(post["hook_event_name"], "PostCompact");
    assert_eq!(post["trigger"], "manual");
    assert_eq!(post["compact_summary"], summary.as_str());
    assert!(
        !ui.shown.iter().any(|shown| shown.contains("dropped")),
        "{:?}",
        ui.shown
    );
}
