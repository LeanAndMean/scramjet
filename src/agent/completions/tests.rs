use super::*;
use crate::agent::CacheRetention;

fn model(url: &str, entry: Value) -> ModelInfo {
    let compat = Compat::read("local", url, &entry, [None, entry.get("compat")]).unwrap();
    ModelInfo {
        protocol: super::super::client::Protocol::Completions,
        reasoning: entry["reasoning"].as_bool().unwrap_or(false),
        output: entry["maxTokens"].as_u64(),
        compat,
        ..ModelInfo::guess("m")
    }
}

fn tool() -> Value {
    json!({"type":"function","name":"read","description":"Read a file",
        "parameters":{"type":"object","properties":{"path":{"type":"string"}}}})
}

/// A reply that reasoned, said something and made two calls, one answered with an image.
fn history() -> Vec<Value> {
    vec![
        json!({"role":"user","content":[
            {"type":"input_text","text":"What is in a.png?"},
            {"type":"input_image","detail":"auto","image_url":"data:image/png;base64,AAAA"},
        ]}),
        json!({"type":"reasoning","summary":[{"type":"summary_text","text":"Look."}],
            "reasoning_field":"reasoning_content"}),
        json!({"type":"message","role":"assistant","content":[{"type":"output_text","text":"Reading"}]}),
        json!({"type":"function_call","call_id":"call_1","name":"read","arguments":"{\"path\":\"a.png\"}"}),
        json!({"type":"function_call","call_id":"call_2","name":"read","arguments":"cut {"}),
        json!({"type":"function_call_output","call_id":"call_1","output":[
            {"type":"input_text","text":"Read image file [image/png]"},
            {"type":"input_image","detail":"auto","image_url":"data:image/png;base64,BBBB"},
        ]}),
        json!({"role":"user","content":"And now?"}),
    ]
}

fn sent(info: &ModelInfo, effort: Option<&str>) -> Value {
    let mut request = json!({"model":"m","instructions":"Be brief.","input":history(),
        "tools":[tool()],"prompt_cache_key":"session-1"});
    if let Some(effort) = effort {
        request["reasoning"] = json!({"summary":"auto","effort":effort});
    }
    super::request(&request, info)
}

#[test]
fn a_request_is_one_message_a_reply_and_its_results_after_it() {
    let info = model(
        "http://127.0.0.1:8000/v1",
        json!({"id":"m","reasoning":true,"maxTokens":4096}),
    );
    let body = sent(&info, Some("high"));
    assert_eq!(
        body["messages"],
        json!([
            {"role":"developer","content":"Be brief."},
            {"role":"user","content":[
                {"type":"text","text":"What is in a.png?"},
                {"type":"image_url","image_url":{"url":"data:image/png;base64,AAAA"}},
            ]},
            {"role":"assistant","content":"Reading","reasoning_content":"Look.","tool_calls":[
                {"id":"call_1","type":"function","function":{"name":"read","arguments":"{\"path\":\"a.png\"}"}},
                {"id":"call_2","type":"function","function":{"name":"read","arguments":"{}"}},
            ]},
            {"role":"tool","content":"Read image file [image/png]","tool_call_id":"call_1"},
            {"role":"tool","content":"No result provided","tool_call_id":"call_2"},
            {"role":"user","content":[
                {"type":"text","text":"Attached image(s) from tool result:"},
                {"type":"image_url","image_url":{"url":"data:image/png;base64,BBBB"}},
            ]},
            {"role":"user","content":"And now?"},
        ])
    );
    assert_eq!(
        body["tools"],
        json!([{"type":"function","function":{"name":"read","description":"Read a file",
            "parameters":tool()["parameters"],"strict":false}}])
    );
    assert_eq!(body["stream"], true);
    assert_eq!(body["stream_options"], json!({"include_usage":true}));
    assert_eq!(body["store"], false);
    assert_eq!(body["max_completion_tokens"], 4096);
    assert_eq!(body["prompt_cache_key"], "session-1");
    assert_eq!(body["prompt_cache_retention"], "24h");
    assert_eq!(body["reasoning_effort"], "high");
    // Off is the model's default unless its map names a level for it.
    assert!(sent(&info, Some("none")).get("reasoning_effort").is_none());
    assert!(sent(&info, None).get("reasoning_effort").is_none());
    let named = json!({"id":"m","reasoning":true,"thinkingLevelMap":{"off":"none"}});
    let named = model("http://localhost:11434/v1", named);
    assert_eq!(sent(&named, Some("none"))["reasoning_effort"], "none");
    // A model that does not reason gets the system role and nothing of reasoning.
    let plain = model("http://localhost:11434/v1", json!({"id":"m"}));
    let body = sent(&plain, Some("high"));
    assert_eq!(body["messages"][0]["role"], "system");
    assert!(body.get("reasoning_effort").is_none());
    assert!(body.get("max_completion_tokens").is_none());
    // Without tools, a conversation with calls still says it has none.
    let request = json!({"model":"m","input":history()});
    assert_eq!(super::request(&request, &plain)["tools"], json!([]));
    let request = json!({"model":"m","input":[{"role":"user","content":"hi"}]});
    assert!(super::request(&request, &plain).get("tools").is_none());
}

#[test]
fn compat_says_what_a_server_needs() {
    let entry = json!({"id":"m","reasoning":true,"compat":{
        "requiresToolResultName":true,"requiresAssistantAfterToolResult":true,
        "requiresThinkingAsText":true,"maxTokensField":"max_tokens","supportsStore":false,
        "supportsDeveloperRole":false,"supportsUsageInStreaming":false,
        "supportsStrictMode":false,"supportsLongCacheRetention":false,
        "thinkingFormat":"qwen-chat-template"}});
    let info = model("http://localhost:8080/v1", entry);
    let mut request = json!({"model":"m","input":history(),"tools":[tool()],
        "max_output_tokens":100,"prompt_cache_key":"s","reasoning":{"effort":"low"}});
    let body = super::request(&request, &info);
    let messages = body["messages"].as_array().unwrap();
    let roles: Vec<&str> = messages.iter().filter_map(|m| m["role"].as_str()).collect();
    assert_eq!(
        roles,
        [
            "user",
            "assistant",
            "tool",
            "tool",
            "assistant",
            "user",
            "user"
        ]
    );
    assert_eq!(
        messages[1]["content"],
        json!([{"type":"text","text":"Look."},{"type":"text","text":"Reading"}])
    );
    assert!(messages[1].get("reasoning_content").is_none());
    assert_eq!(messages[2]["name"], "read");
    assert_eq!(messages[4], json!({"role":"assistant","content":BRIDGE}));
    assert_eq!(body["max_tokens"], 100);
    assert_eq!(body["tools"][0]["function"].get("strict"), None);
    assert_eq!(
        body["chat_template_kwargs"],
        json!({"enable_thinking":true,"preserve_thinking":true})
    );
    for absent in [
        "store",
        "stream_options",
        "prompt_cache_key",
        "prompt_cache_retention",
    ] {
        assert!(body.get(absent).is_none(), "{absent}");
    }
    request["instructions"] = json!("Be brief.");
    assert_eq!(
        super::request(&request, &info)["messages"][0]["role"],
        "system"
    );

    // Known hosts are told apart by their URL, as in Scramjet.
    let deepseek = model(
        "https://api.deepseek.com",
        json!({"id":"m","reasoning":true}),
    );
    let body = sent(&deepseek, Some("high"));
    assert_eq!(body["thinking"], json!({"type":"enabled"}));
    assert_eq!(body["reasoning_effort"], "high");
    assert_eq!(body["messages"][0]["role"], "system");
    assert!(body.get("store").is_none());
    let body = sent(&deepseek, Some("none"));
    assert_eq!(body["thinking"], json!({"type":"disabled"}));
    assert!(body.get("reasoning_effort").is_none());
    let message = json!({"type":"message","role":"assistant","content":"Hi"});
    let request = json!({"model":"m","input":[message]});
    assert_eq!(
        super::request(&request, &deepseek)["messages"][0],
        json!({"role":"assistant","content":"Hi","reasoning_content":""})
    );
    let together = model(
        "https://api.together.xyz/v1",
        json!({"id":"m","reasoning":true}),
    );
    let body = sent(&together, Some("low"));
    assert_eq!(body["reasoning"], json!({"enabled":true}));
    assert!(body.get("reasoning_effort").is_none());
    assert!(body.get("prompt_cache_key").is_none());
    assert!(body.get("max_tokens").is_none());
    let zai = model(
        "https://api.z.ai/api/paas/v4",
        json!({"id":"m","reasoning":true}),
    );
    assert_eq!(sent(&zai, Some("none"))["enable_thinking"], false);
}

#[test]
fn openrouter_takes_its_routing_and_claude_cache_markers() {
    let entry = json!({"id":"anthropic/claude-opus","reasoning":true,
        "compat":{"openRouterRouting":{"order":["anthropic"]}}});
    let compat = Compat::read(
        "openrouter",
        "https://openrouter.ai/api/v1",
        &entry,
        [None, entry.get("compat")],
    )
    .unwrap();
    let info = ModelInfo {
        reasoning: true,
        compat,
        ..ModelInfo::guess("m")
    };
    let body = sent(&info, Some("medium"));
    assert_eq!(body["reasoning"], json!({"effort":"medium"}));
    assert_eq!(body["provider"], json!({"order":["anthropic"]}));
    let control = json!({"type":"ephemeral","ttl":"1h"});
    assert_eq!(
        body["messages"][0]["content"],
        json!([{"type":"text","text":"Be brief.","cache_control":control}])
    );
    let last = body["messages"].as_array().unwrap().last().unwrap();
    assert_eq!(
        last["content"],
        json!([{"type":"text","text":"And now?","cache_control":control}])
    );
    assert_eq!(body["tools"][0]["cache_control"], control);
    assert_eq!(body["prompt_cache_key"], "session-1");
    assert_eq!(body["prompt_cache_retention"], "24h");

    // Short retention asks for the servers' default; none for no markers.
    let mut request = json!({"model":"m","instructions":"Be brief.","input":history(),
        "tools":[tool()],"prompt_cache_key":"session-1"});
    let body = request_retaining(&request, &info, CacheRetention::Short);
    let control = json!({"type":"ephemeral"});
    assert_eq!(body["tools"][0]["cache_control"], control);
    assert_eq!(body["messages"][0]["content"][0]["cache_control"], control);
    assert!(body.get("prompt_cache_key").is_none());
    assert!(body.get("prompt_cache_retention").is_none());
    // None's request has no key (`request::body`).
    request.as_object_mut().unwrap().remove("prompt_cache_key");
    let body = request_retaining(&request, &info, CacheRetention::None);
    assert!(!body.to_string().contains("cache_control"), "{body}");
    assert_eq!(body["messages"][0]["content"], "Be brief.");
    assert!(body.get("prompt_cache_key").is_none());
}

#[test]
fn openai_takes_the_cache_key_at_any_retention_and_24_hours_at_long() {
    let info = model("https://api.openai.com/v1", json!({"id":"m"}));
    let request = json!({"model":"m","input":history(),"prompt_cache_key":"s"});
    for (retention, kept) in [
        (CacheRetention::Long, Some("24h")),
        (CacheRetention::Short, None),
    ] {
        let body = request_retaining(&request, &info, retention);
        assert_eq!(body["prompt_cache_key"], "s");
        assert_eq!(body["prompt_cache_retention"].as_str(), kept);
    }
}

#[test]
fn a_compat_that_is_not_understood_is_said() {
    let read = |compat: Value| {
        let entry = json!({"id":"m","compat":compat});
        Compat::read(
            "local",
            "http://localhost",
            &entry,
            [None, entry.get("compat")],
        )
    };
    assert_eq!(
        read(json!({"supportsStore":"no"})).unwrap_err(),
        "compat.supportsStore must be true or false"
    );
    assert_eq!(
        read(json!({"thinkingFormat":"mine"})).unwrap_err(),
        "compat.thinkingFormat must be one of openai, openrouter, deepseek, together, zai, \
             qwen, qwen-chat-template"
    );
    assert_eq!(
        read(json!({"supportsFoo":true})).unwrap_err(),
        "compat.supportsFoo is not a Chat Completions setting"
    );
    assert_eq!(read(json!([])).unwrap_err(), "compat must be an object");
    // A model's own fields come over its provider's.
    let entry = json!({"id":"m","compat":{"maxTokensField":"max_tokens"}});
    let provider = json!({"maxTokensField":"max_completion_tokens","supportsStore":false});
    let compat = Compat::read(
        "local",
        "http://localhost",
        &entry,
        [Some(&provider), entry.get("compat")],
    );
    let compat = compat.unwrap();
    assert_eq!(
        (compat.max_tokens_field, compat.store),
        ("max_tokens", false)
    );
}

fn sse(chunks: &[Value]) -> Vec<u8> {
    let mut wire: String = (chunks.iter())
        .map(|chunk| format!("data: {chunk}\r\n\r\n"))
        .collect();
    wire.push_str(": keep-alive\n\ndata: [DONE]\n\n");
    wire.into_bytes()
}

fn decode(wire: &[u8]) -> (Result<Reply, Failure>, Vec<StreamProgress>) {
    let mut stream = Stream::new(&Compat::default());
    let mut updates = Vec::new();
    for piece in wire.chunks(7) {
        if let Err(failure) = stream.feed(piece, &mut |update| updates.push(update)) {
            return (Err(failure), updates);
        }
    }
    (stream.finish(), updates)
}

fn delta(delta: Value) -> Value {
    json!({"id":"chatcmpl-1","object":"chat.completion.chunk","choices":[
        {"index":0,"delta":delta,"finish_reason":null}]})
}

fn finish(reason: &str) -> Value {
    json!({"id":"chatcmpl-1","choices":[{"index":0,"delta":{},"finish_reason":reason}]})
}

fn usage() -> Value {
    json!({"id":"chatcmpl-1","choices":[],"usage":{"prompt_tokens":50,"completion_tokens":12,
        "prompt_tokens_details":{"cached_tokens":30},
        "completion_tokens_details":{"reasoning_tokens":4}}})
}

#[test]
fn a_streamed_reply_becomes_responses_items() {
    let wire = sse(&[
        delta(json!({"role":"assistant","content":""})),
        delta(json!({"reasoning_content":"Need é","reasoning":"Need é"})),
        delta(json!({"reasoning_content":" it."})),
        delta(json!({"content":"Reading"})),
        delta(
            json!({"tool_calls":[{"index":0,"id":"call_a","type":"function",
            "function":{"name":"read","arguments":""}}]}),
        ),
        delta(json!({"tool_calls":[{"index":0,"function":{"arguments":"{\"path\":"}}]})),
        delta(
            json!({"tool_calls":[{"index":1,"id":"call_b","type":"function",
            "function":{"name":"bash","arguments":"{}"}}]}),
        ),
        delta(json!({"tool_calls":[{"index":0,"function":{"arguments":"\"a\"}"}}]})),
        finish("tool_calls"),
        usage(),
    ]);
    let (reply, updates) = decode(&wire);
    let reply = reply.ok().unwrap();
    assert_eq!(
        reply.items,
        [
            json!({"type":"reasoning","summary":[{"type":"summary_text","text":"Need é it."}],
                "reasoning_field":"reasoning_content"}),
            json!({"type":"message","role":"assistant","status":"completed",
                "content":[{"type":"output_text","text":"Reading","annotations":[]}]}),
            json!({"type":"function_call","call_id":"call_a","name":"read",
                "arguments":"{\"path\":\"a\"}","status":"completed"}),
            json!({"type":"function_call","call_id":"call_b","name":"bash","arguments":"{}",
                "status":"completed"}),
        ]
    );
    assert_eq!(
        updates,
        [
            StreamProgress::Reasoning("Need é".into()),
            StreamProgress::Reasoning(" it.".into()),
            StreamProgress::Text("Reading".into()),
            StreamProgress::Call("read".into()),
            StreamProgress::Call("bash".into()),
        ]
    );
    let usage = reply.usage.unwrap();
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.total_tokens),
        (Some(50), Some(12), Some(62))
    );
    assert_eq!(
        (
            usage.cached_input_tokens,
            usage.cache_write_tokens,
            usage.reasoning_tokens
        ),
        (Some(30), Some(0), Some(4))
    );
    assert!(reply.incomplete.is_none());
    // Replayed to the same model, the reasoning goes back in the field it came in.
    let request = json!({"model":"m","input":reply.items});
    let info = model("http://localhost", json!({"id":"m","reasoning":true}));
    let assistant = &super::request(&request, &info)["messages"][0];
    assert_eq!(assistant["reasoning_content"], "Need é it.");
    assert_eq!(
        assistant["tool_calls"][0]["function"]["arguments"],
        "{\"path\":\"a\"}"
    );
}

#[test]
fn gemini_gets_its_thought_signatures_back_and_none_of_the_fields_it_refuses() {
    let signed = json!({"google":{"thought_signature":"c2ln"}});
    let wire = sse(&[
        delta(json!({"role":"assistant","tool_calls":[
            {"id":"function-call-1","type":"function","extra_content":signed,
                "function":{"name":"read","arguments":"{\"path\":\"a\"}"}},
            {"id":"function-call-2","type":"function",
                "function":{"name":"read","arguments":"{\"path\":\"b\"}"}}]})),
        finish("tool_calls"),
    ]);
    let items = decode(&wire).0.ok().unwrap().items;
    assert_eq!(items[0]["extra_content"], signed);
    assert!(items[1].get("extra_content").is_none());
    let url = "https://generativelanguage.googleapis.com/v1beta/openai";
    let info = model(url, json!({"id":"gemini-new","reasoning":true}));
    let mut input = vec![json!({"role":"user","content":"Read a and b."})];
    input.extend(items);
    let outputs = ["function-call-1", "function-call-2"]
        .map(|id| json!({"type":"function_call_output","call_id":id,"output":"text"}));
    input.extend(outputs);
    let request = json!({"model":"gemini-new","instructions":"Be brief.","input":input,
        "tools":[tool()],"prompt_cache_key":"session-1"});
    let body = super::request(&request, &info);
    let calls = &body["messages"][2]["tool_calls"];
    assert_eq!(
        (&calls[0]["extra_content"], calls[1].get("extra_content")),
        (&signed, None)
    );
    assert_eq!(body["messages"][0]["role"], "system");
    for refused in ["store", "prompt_cache_key", "prompt_cache_retention"] {
        assert!(body.get(refused).is_none(), "{refused}: {body}");
    }
    // Calls that lost their signature, or another model made, take Gemini's stand-in.
    let unsigned: Vec<Value> = (request["input"].as_array().unwrap().iter())
        .map(|item| {
            let mut item = item.clone();
            item.as_object_mut().unwrap().remove("extra_content");
            item
        })
        .collect();
    let request = json!({"model":"gemini-new","input":unsigned,"tools":[tool()]});
    let calls = &super::request(&request, &info)["messages"][1]["tool_calls"];
    let stand_in = json!({"google":{"thought_signature":"skip_thought_signature_validator"}});
    assert_eq!(
        (&calls[0]["extra_content"], calls[1].get("extra_content")),
        (&stand_in, None)
    );
    let elsewhere = model("http://127.0.0.1:8000/v1", json!({"id":"m"}));
    let calls = &super::request(&request, &elsewhere)["messages"][1]["tool_calls"];
    assert!(calls[0].get("extra_content").is_none());
}

#[test]
fn calls_without_ids_get_their_own_and_a_last_event_needs_no_blank_line() {
    let call = json!({"tool_calls":[{"function":{"name":"read","arguments":"{\"path\":\"a\"}"}}]});
    let mut wire = sse(&[delta(call), finish("stop")]);
    wire.truncate(wire.len() - "data: [DONE]\n\n".len());
    wire.extend(format!("data: {}", usage()).as_bytes());
    let reply = decode(&wire).0.ok().unwrap();
    let id = reply.items[0]["call_id"].as_str().unwrap();
    assert!(id.starts_with("call_") && id.ends_with("_0"), "{id}");
    assert_eq!(reply.items[0]["arguments"], "{\"path\":\"a\"}");
    assert_eq!(reply.usage.unwrap().input_tokens, Some(50));
}

#[test]
fn replies_cut_short_stopped_early_or_failed_are_failures() {
    let fail = |chunks: &[Value]| decode(&sse(chunks)).0.err().unwrap();
    let text = delta(json!({"content":"partial"}));
    let cut = fail(std::slice::from_ref(&text));
    assert!(
        cut.transient && cut.message.contains("ended before"),
        "{}",
        cut.message
    );
    let filtered = fail(&[text.clone(), finish("content_filter")]);
    assert!(!filtered.transient && filtered.refusal);
    assert_eq!(filtered.message, "response stopped: content_filter");
    assert!(fail(&[text.clone(), finish("network_error")]).transient);
    // The first reason that stops a reply is kept.
    let both = fail(&[finish("content_filter"), finish("stop")]);
    assert_eq!(both.message, "response stopped: content_filter");
    assert!(fail(&[finish("model_context_window_exceeded")]).overflow);
    let error = json!({"error":{"message":"Rate limit reached","type":"rate_limit_error"}});
    let failure = fail(&[text, error]);
    assert!(failure.transient);
    assert_eq!(failure.message, "provider error: Rate limit reached");
    let failure = fail(&[json!({"error":"model not loaded"})]);
    assert_eq!(failure.message, "provider error: model not loaded");
    let invalid = decode(b"data: {not json}\n\n").0.err().unwrap();
    assert!(invalid.message.contains("invalid JSON") && !invalid.transient);
}

#[test]
fn a_reply_at_the_output_limit_keeps_its_text_but_not_its_tool_calls() {
    let call = json!({"tool_calls":[{"index":0,"id":"c","function":{"name":"write",
        "arguments":"{\"path\":\"a"}}]});
    let reply = decode(&sse(&[
        delta(json!({"reasoning":"Plan"})),
        delta(json!({"content":"Writing it"})),
        delta(call.clone()),
        finish("length"),
    ]));
    let reply = reply.0.ok().unwrap();
    let kinds: Vec<&str> = reply
        .items
        .iter()
        .filter_map(|i| i["type"].as_str())
        .collect();
    assert_eq!(kinds, ["reasoning", "message"]);
    assert_eq!(
        reply.incomplete.as_deref(),
        Some(
            "response incomplete: it reached the output token limit \
                 (max_completion_tokens); the tool call it was making did not run"
        )
    );
    let no_text = decode(&sse(&[delta(call), finish("length")]))
        .0
        .ok()
        .unwrap();
    assert!(no_text.items.is_empty() && no_text.incomplete.is_some());
}
