use super::*;
use crate::agent::CacheRetention;

#[test]
fn adaptive_thinking_is_for_claude_4_6_and_later() {
    for model in [
        "claude-opus-5-5",
        "claude-haiku-5-5",
        "claude-sonnet-4-6",
        "claude-opus-5",
        "claude-opus-4.7",
        "claude-sonnet-5.5",
    ] {
        assert!(adaptive_thinking(model), "{model}");
    }
    for model in [
        "claude-sonnet-4-5",
        "claude-haiku-4-5-20251001",
        "claude-sonnet-4-20250514",
        "claude-3-7-sonnet-20250219",
        "claude-haiku-4.5",
        "gpt-6-luna",
        "deepseek-v4-pro",
    ] {
        assert!(!adaptive_thinking(model), "{model}");
    }
}

#[test]
fn an_image_in_a_tool_result_is_sent_as_an_image_block() {
    let output = json!([
        {"type":"input_text","text":"Read image file [image/png]"},
        {"type":"input_image","detail":"auto","image_url":"data:image/png;base64,iVBORw0K"},
    ]);
    let request = json!({"model":"claude-opus-5-5","input":[
        {"type":"function_call","call_id":"c","name":"read","arguments":"{\"path\":\"a.png\"}"},
        {"type":"function_call_output","call_id":"c","output":output},
    ]});
    let body = super::request(&request, 9, false, None).unwrap();
    assert_eq!(
        body["messages"][1],
        json!({"role":"user","content":[{"type":"tool_result","tool_use_id":"c","content":[
            {"type":"text","text":"Read image file [image/png]"},
            {"type":"image","source":{"type":"base64","media_type":"image/png","data":"iVBORw0K"}},
        ],"cache_control":{"type":"ephemeral","ttl":"1h"}}]})
    );
}

#[test]
fn a_user_messages_images_follow_its_text() {
    let request = json!({"model":"claude-opus-5-5","input":[
        {"role":"user","content":[
            {"type":"input_text","text":"<file name=\"/p/a.png\"></file>\nWhat is it?"},
            {"type":"input_image","detail":"auto","image_url":"data:image/png;base64,iVBORw0K"},
        ],"_scramjet_typed":"@a.png What is it?"},
    ]});
    let body = super::request(&request, 9, false, None).unwrap();
    assert_eq!(
        body["messages"],
        json!([{"role":"user","content":[
            {"type":"text","text":"<file name=\"/p/a.png\"></file>\nWhat is it?"},
            {"type":"image","source":{"type":"base64","media_type":"image/png","data":"iVBORw0K"},
             "cache_control":{"type":"ephemeral","ttl":"1h"}},
        ]}])
    );
}

#[test]
fn other_models_history_becomes_alternating_messages() {
    let request = json!({
        "model": "claude-opus-5-5",
        "instructions": "Be brief.",
        "max_output_tokens": 500,
        "reasoning": {"summary": "auto", "effort": "minimal"},
        "input": [
            {"role":"user","content":"first"},
            {"type":"reasoning","encrypted_content":"opaque","summary":[]},
            {"type":"message","role":"assistant","content":[{"type":"output_text","text":"Looking"}]},
            {"type":"function_call","call_id":"call|1","name":"bash","arguments":"{\"command\":\"ls\"}"},
            {"type":"function_call_output","call_id":"call|1","output":"a.txt"},
            {"type":"function_call","call_id":"call_2","name":"read","arguments":"not json"},
            {"type":"function_call","call_id":"call_3","name":"read","arguments":"{}"},
            {"type":"function_call_output","call_id":"call_2","output":"Error: bad"},
            {"role":"user","content":"  "},
            {"role":"user","content":"second"},
        ],
    });
    let body = super::request(&request, 9, true, None).unwrap();
    assert_eq!(body["max_tokens"], 500);
    assert_eq!(body["output_config"], json!({"effort":"low"}));
    assert!(body.get("tools").is_none());
    assert_eq!(
        body["messages"],
        json!([
            {"role":"user","content":[{"type":"text","text":"first"}]},
            {"role":"assistant","content":[
                {"type":"text","text":"Looking"},
                {"type":"tool_use","id":"call_1","name":"bash","input":{"command":"ls"}},
            ]},
            {"role":"user","content":[{"type":"tool_result","tool_use_id":"call_1","content":"a.txt"}]},
            {"role":"assistant","content":[
                {"type":"tool_use","id":"call_2","name":"read","input":{}},
                {"type":"tool_use","id":"call_3","name":"read","input":{}},
            ]},
            {"role":"user","content":[
                {"type":"tool_result","tool_use_id":"call_2","content":"Error: bad"},
                {"type":"tool_result","tool_use_id":"call_3","content":"No result provided","is_error":true},
                {"type":"text","text":"second","cache_control":{"type":"ephemeral","ttl":"1h"}},
            ]},
        ])
    );
    let plain = super::request(
        &json!({"model":"claude-sonnet-4-5","input":[]}),
        9,
        false,
        None,
    );
    let plain = plain.unwrap();
    assert_eq!(plain["max_tokens"], 9);
    assert!(plain.get("thinking").is_none());
    assert_eq!(betas(&plain), None);
    let deepseek = json!({"model":"deepseek-v4-pro","input":[]});
    assert!(
        super::request(&deepseek, 9, true, None)
            .unwrap()
            .get("thinking")
            .is_none()
    );
    let none = json!({"model":"m","input":[],"reasoning":{"effort":"none"}});
    assert!(
        super::request(&none, 9, true, None)
            .unwrap()
            .get("thinking")
            .is_none()
    );
}

#[test]
fn older_claude_models_get_budget_thinking_by_effort() {
    let budgets = [
        (None, 8192),
        (Some("minimal"), 1024),
        (Some("low"), 2048),
        (Some("medium"), 8192),
        (Some("high"), 16384),
        (Some("xhigh"), 16384),
        (Some("max"), 16384),
    ];
    for (effort, expected) in budgets {
        let mut request = json!({"model":"claude-sonnet-4-5","input":[],"max_output_tokens":40000});
        if let Some(effort) = effort {
            request["reasoning"] = json!({"effort":effort});
        }
        let body = super::request(&request, DEFAULT_MAX_TOKENS, true, None).unwrap();
        assert_eq!(body["max_tokens"], 40000);
        assert_eq!(
            body["thinking"],
            json!({"type":"enabled","budget_tokens":expected,"display":"summarized"}),
            "{effort:?}"
        );
        assert_eq!(betas(&body).as_deref(), Some(INTERLEAVED_THINKING_BETA));
        assert!(body.get("output_config").is_none());
    }
    let card = json!({"model":"claude-haiku-4-5-20251001","input":[]});
    let body = super::request(&card, 4096, true, None).unwrap();
    assert_eq!(body["max_tokens"], 4096);
    // No effort is medium, 8192, more than the 4096 limit: the budget becomes 4096 - 1024.
    assert_eq!(body["thinking"]["budget_tokens"], 3072);
}

#[test]
fn budget_thinking_leaves_room_for_the_reply_or_fails_before_sending() {
    let request = |max: u64, effort: &str| {
        json!({"model":"claude-sonnet-4-5","input":[],"max_output_tokens":max,
            "reasoning":{"effort":effort}})
    };
    // A limit at or below the budget gives the budget the limit less 1024 tokens.
    let body = super::request(&request(8192, "medium"), 0, true, None).unwrap();
    assert_eq!(body["thinking"]["budget_tokens"], 7168);
    let body = super::request(&request(2048, "high"), 0, true, None).unwrap();
    assert_eq!(body["thinking"]["budget_tokens"], 1024);
    let error = super::request(&request(2047, "high"), 0, true, None).unwrap_err();
    assert_eq!(
        error,
        "Insufficient output space for Anthropic thinking; reduce input or request more output space."
    );
    assert!(super::request(&request(1024, "low"), 0, true, None).is_err());
    // Without thinking, the limit alone decides.
    let body = super::request(&request(1000, "low"), 0, false, None).unwrap();
    assert!(body.get("thinking").is_none());
}

fn sse(events: &[Value]) -> Vec<u8> {
    events
        .iter()
        .map(|event| {
            format!(
                "event: {}\r\ndata: {event}\r\n\r\n",
                event["type"].as_str().unwrap()
            )
        })
        .collect::<String>()
        .into_bytes()
}

fn decode(events: &[Value]) -> (Result<Reply, Failure>, Vec<StreamProgress>) {
    decode_in(Stream::default(), events)
}

fn decode_in(
    mut stream: Stream,
    events: &[Value],
) -> (Result<Reply, Failure>, Vec<StreamProgress>) {
    let mut updates = Vec::new();
    for chunk in sse(events).chunks(7) {
        if let Err(failure) = stream.feed(chunk, &mut |update| updates.push(update)) {
            return (Err(failure), updates);
        }
    }
    (stream.finish(), updates)
}

fn start() -> Value {
    json!({"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}})
}

fn block_start(index: u64, block: Value) -> Value {
    json!({"type":"content_block_start","index":index,"content_block":block})
}

fn block_stop(index: u64) -> Value {
    json!({"type":"content_block_stop","index":index})
}

fn end(reason: &str) -> [Value; 2] {
    [
        json!({"type":"message_delta","delta":{"stop_reason":reason},"usage":{"output_tokens":9}}),
        json!({"type":"message_stop"}),
    ]
}

#[test]
fn a_streamed_reply_becomes_responses_items() {
    let events = [
        vec![
            start(),
            block_start(0, json!({"type":"redacted_thinking","data":"opaque"})),
            block_stop(0),
            block_start(1, json!({"type":"thinking","thinking":""})),
            json!({"type":"content_block_delta","index":1,"delta":{"type":"thinking_delta","thinking":"Plan é"}}),
            json!({"type":"content_block_delta","index":1,"delta":{"type":"signature_delta","signature":"s"}}),
            block_stop(1),
            block_start(2, json!({"type":"text","text":""})),
            json!({"type":"content_block_delta","index":2,"delta":{"type":"text_delta","text":"Done"}}),
            block_stop(2),
            block_start(3, json!({"type":"tool_use","id":"toolu_9","name":"bash","input":{}})),
            block_stop(3),
            block_start(4, json!({"type":"server_tool_use","id":"x"})),
            block_stop(4),
        ],
        end("tool_use").to_vec(),
    ]
    .concat();
    let (reply, updates) = decode(&events);
    let reply = reply.ok().unwrap();
    assert_eq!(
        reply.items,
        [
            json!({"type":"reasoning","summary":[],"redacted":"opaque"}),
            json!({"type":"reasoning","summary":[{"type":"summary_text","text":"Plan é"}],"signature":"s"}),
            json!({"type":"message","id":"msg_1_2","role":"assistant","status":"completed",
                "content":[{"type":"output_text","text":"Done","annotations":[]}]}),
            json!({"type":"function_call","call_id":"toolu_9","name":"bash","arguments":"{}","status":"completed"}),
        ]
    );
    assert_eq!(
        updates,
        [
            StreamProgress::Reasoning("Plan é".into()),
            StreamProgress::Reasoning("\n\n".into()),
            StreamProgress::Text("Done".into()),
            StreamProgress::Call("bash".into()),
        ]
    );
    let usage = reply.usage.unwrap();
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.total_tokens),
        (Some(3), Some(9), Some(12))
    );
}

#[test]
fn the_cache_writes_kept_for_an_hour_are_counted_apart() {
    // As the local proxy's Bedrock route answered on 2026-11-25.
    let usage = |hour: Value| {
        json!({"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":8,
            "cache_creation_input_tokens":30_001,"cache_read_input_tokens":0,
            "cache_creation":{"ephemeral_5m_input_tokens":0,"ephemeral_1h_input_tokens":hour},
            "output_tokens":5}}})
    };
    let decoded = |asked_hour: bool, start: Value| {
        let events = [vec![start], end("end_turn").to_vec()].concat();
        let usage = decode_in(Stream::new(asked_hour), &events)
            .0
            .ok()
            .unwrap()
            .usage
            .unwrap();
        (usage.cache_write_tokens, usage.cache_write_long_tokens)
    };
    for asked_hour in [false, true] {
        let split = decoded(asked_hour, usage(json!(30_001)));
        assert_eq!(split, (Some(30_001), Some(30_001)));
        assert_eq!(
            decoded(asked_hour, usage(json!(0))),
            (Some(30_001), Some(0))
        );
    }
    // A reply that does not split them had them kept as long as the request asked.
    assert_eq!(decoded(false, usage(json!(null))), (Some(30_001), None));
    assert_eq!(
        decoded(true, usage(json!(null))),
        (Some(30_001), Some(30_001))
    );
    assert_eq!(decoded(true, start()), (Some(0), Some(0)));
}

#[test]
fn replies_cut_short_stopped_early_or_failed_are_failures() {
    let text = [
        start(),
        block_start(0, json!({"type":"text","text":"partial"})),
        block_stop(0),
    ];
    let fail = |events: Vec<Value>| decode(&events).0.err().unwrap();
    let cut = fail(text.to_vec());
    assert!(cut.transient && cut.message.contains("ended before"));
    let refusal = fail([&text[..], &end("refusal")].concat());
    assert!(!refusal.transient && !refusal.overflow && refusal.refusal);
    let overflow = fail([&text[..], &end("model_context_window_exceeded")].concat());
    assert!(overflow.overflow && !overflow.refusal);
    let unfinished = [&text[..2], &end("end_turn")].concat();
    assert!(
        fail(unfinished)
            .message
            .contains("unfinished content block")
    );
    let overloaded =
        json!({"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}});
    let failure = fail(vec![start(), overloaded]);
    assert!(failure.transient);
    assert_eq!(failure.message, "provider error: Overloaded");
    let invalid =
        json!({"type":"error","error":{"type":"invalid_request_error","message":"retry later"}});
    assert!(!fail(vec![invalid]).transient);
}

#[test]
fn a_reply_at_the_output_limit_keeps_its_text_but_not_its_tool_calls() {
    let thinking = [
        block_start(0, json!({"type":"thinking","thinking":"Plan"})),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"s"}}),
        block_stop(0),
    ];
    let text = [
        block_start(1, json!({"type":"text","text":"Writing it"})),
        block_stop(1),
    ];
    let call = |index| {
        [
            block_start(
                index,
                json!({"type":"tool_use","id":"toolu_1","name":"write","input":{}}),
            ),
            json!({"type":"content_block_delta","index":index,"delta":{"type":"input_json_delta","partial_json":"{\"path\":\"a"}}),
            block_stop(index),
        ]
    };
    let decoded = |blocks: &[&[Value]]| {
        let events = [&[start()][..], &blocks.concat(), &end("max_tokens")].concat();
        decode(&events).0.ok().unwrap()
    };
    let reply = decoded(&[&thinking, &text, &call(2)]);
    assert_eq!(
        reply.items,
        [
            json!({"type":"reasoning","summary":[{"type":"summary_text","text":"Plan"}],"signature":"s"}),
            json!({"type":"message","id":"msg_1_1","role":"assistant","status":"completed",
                "content":[{"type":"output_text","text":"Writing it","annotations":[]}]}),
        ]
    );
    assert_eq!(
        reply.incomplete.as_deref(),
        Some(
            "response incomplete: it reached the output token limit (max_tokens); the tool \
call it was making did not run"
        )
    );
    assert_eq!(reply.usage.unwrap().output_tokens, Some(9));
    let text_only = decoded(&[&text]);
    assert_eq!(text_only.items.len(), 1);
    assert_eq!(
        text_only.incomplete.as_deref(),
        Some("response incomplete: it reached the output token limit (max_tokens)")
    );
    let mut second = call(3);
    second[0]["content_block"]["id"] = json!("toolu_2");
    let calls = decoded(&[&text, &call(2), &second]);
    assert!(
        calls
            .incomplete
            .unwrap()
            .ends_with("the 2 tool calls in it did not run")
    );
    // Without text there is nothing to keep, not even the reasoning before a cut-off call.
    let no_text = decoded(&[&thinking, &call(1)]);
    assert!(no_text.items.is_empty());
    assert!(no_text.incomplete.is_some());
    let complete = decode(&[&[start()][..], &text, &end("end_turn")].concat()).0;
    assert!(complete.ok().unwrap().incomplete.is_none());
}

#[test]
fn requests_with_tools_ask_for_fine_grained_tool_streaming() {
    let tool = json!({"name":"read","description":"Read","parameters":{"type":"object"}});
    let request = |model: &str, tools: Value| {
        super::request(
            &json!({"model":model,"input":[],"tools":tools,"max_output_tokens":40000}),
            0,
            true,
            None,
        )
        .unwrap()
    };
    let adaptive = request("claude-opus-5-5", json!([tool]));
    assert_eq!(
        betas(&adaptive).as_deref(),
        Some("fine-grained-tool-streaming-2025-05-14")
    );
    assert_eq!(
        adaptive["system"][0]["cache_control"],
        json!({"type":"ephemeral","ttl":"1h"})
    );
    assert!(adaptive["tools"][0].get("cache_control").is_none());
    let budget = request("claude-sonnet-4-5", json!([tool]));
    assert_eq!(
        betas(&budget).as_deref(),
        Some("fine-grained-tool-streaming-2025-05-14,interleaved-thinking-2025-05-14")
    );
    assert_eq!(betas(&request("claude-opus-5-5", json!([]))), None);
}

#[test]
fn short_retention_drops_the_hour_and_none_the_markers() {
    let request = json!({"model":"claude-test","instructions":"Be brief.","input":[
        {"type":"message","role":"user","content":[{"type":"input_text","text":"Hi"}]}],
        "tools":[{"name":"t","description":"d","parameters":{"type":"object",
            "properties":{"cache_control":{"type":"string"}}}}]});
    let body = super::request(&request, 1000, false, None).unwrap();
    let hour = json!({"type":"ephemeral","ttl":"1h"});
    let marks = |body: &Value| {
        let last = &body["messages"][0]["content"][0];
        (
            body["system"][0].get("cache_control").cloned(),
            last.get("cache_control").cloned(),
        )
    };
    assert_eq!(marks(&body), (Some(hour.clone()), Some(hour)));
    let schema = body["tools"].clone();
    let short = retained(body.clone(), CacheRetention::Short);
    let default = json!({"type":"ephemeral"});
    assert_eq!(marks(&short), (Some(default.clone()), Some(default)));
    let none = retained(body.clone(), CacheRetention::None);
    assert_eq!(marks(&none), (None, None));
    assert_eq!(none["tools"], schema);
    assert_eq!(retained(body.clone(), CacheRetention::Long), body);
}
