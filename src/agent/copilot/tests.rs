use super::*;
use crate::agent::tests::{ScratchDir, serve_json};

fn listed() -> Value {
    json!([
        {"id": "claude-opus-5.5", "name": "Claude Opus 5.5", "policy": {"state": "unconfigured"},
         "model_picker_enabled": true,
         "billing": {"token_prices": {"batch_size": 1000000,
            "default": {"input_price": 400, "output_price": 2000, "cache_price": 20,
                "cache_write_price": 500, "cache_write_1h_price": 800, "context_max": 200000},
            "long_context": {"input_price": 600, "output_price": 2400, "cache_price": 40,
                "cache_write_price": 700, "cache_write_1h_price": 900, "context_max": 872000}}},
         "capabilities": {"type": "chat", "limits": {"max_context_window_tokens": 1000000,
            "max_prompt_tokens": 872000, "max_output_tokens": 128000},
          "supports": {"tool_calls": true, "vision": true, "adaptive_thinking": true,
            "reasoning_effort": ["low", "medium", "high", "max"]}},
         "supported_endpoints": ["/chat/completions", "/v1/messages"]},
        {"id": "gpt-6-luna", "name": "GPT-6 Luna", "policy": {"state": "enabled"},
         "billing": {"token_prices": {"batch_size": 0, "default": {"input_price": 0,
            "output_price": 0, "cache_price": 0, "cache_write_price": 0}}},
         "capabilities": {"type": "chat", "limits": {"max_prompt_tokens": 400000,
            "max_output_tokens": 128000},
          "supports": {"tool_calls": true, "reasoning_effort": ["none", "low", "medium"]}},
         "supported_endpoints": ["/chat/completions", "/responses"]},
        {"id": "kimi-k3", "capabilities": {"type": "chat", "supports": {"tool_calls": true}},
         "billing": {"token_prices": {"batch_size": 1000000, "default": {"input_price": 300,
            "output_price": 1500, "cache_price": 30, "cache_write_price": 0}}}},
        {"id": "gpt-4o-mini", "capabilities": {"type": "chat", "supports": {}}},
        {"id": "gpt-4o", "model_picker_enabled": false,
         "capabilities": {"type": "chat", "supports": {"tool_calls": true}}},
        {"id": "grok-4.6", "policy": {"state": "disabled"},
         "capabilities": {"type": "chat", "supports": {"tool_calls": true}}},
        {"id": "embedder", "capabilities": {"type": "embeddings"}},
    ])
}

#[test]
fn a_device_login_waits_for_the_code_then_saves_a_copilot_token_and_the_models() {
    let expires = (login::now_ms() / 1000.0) as u64 + 1800;
    let mut polls = 0;
    let (base, server) = serve_json(7, move |head, _| {
        let path = head.split(' ').nth(1).unwrap_or_default();
        match path {
            "/login/device/code" => json!({"device_code": "dc-1", "user_code": "ABCD-1234",
                "verification_uri": "https://github.com/login/device", "interval": 0,
                "expires_in": 900}),
            "/login/oauth/access_token" => {
                polls += 1;
                match polls {
                    1 => json!({"error": "authorization_pending"}),
                    2 => json!({"error": "slow_down", "interval": 0.01}),
                    _ => json!({"access_token": "gho_github", "token_type": "bearer"}),
                }
            }
            "/copilot_internal/v2/token" => json!({"expires_at": expires,
                "token": "tid=1;exp=2;proxy-ep=proxy.business.githubcopilot.com;st=dotcom"}),
            "/models" => json!({"data": listed(), "object": "list"}),
            _ => json!({}),
        }
    });
    let urls = Urls {
        device: format!("{base}/login/device/code"),
        token: format!("{base}/login/oauth/access_token"),
        copilot: format!("{base}/copilot_internal/v2/token"),
        api: Some(base.clone()),
    };
    let device = DeviceLogin::start_at(urls, None).unwrap();
    assert_eq!(
        (device.url.as_str(), device.code.as_str()),
        ("https://github.com/login/device", "ABCD-1234")
    );
    let scratch = ScratchDir::new(
        std::env::temp_dir().join(format!("scramjet-copilot-login-{}", std::process::id())),
    );
    let logins = login::Logins {
        auth: scratch.0.join("config/auth.json"),
        lists: scratch.0.join("state/logins"),
    };
    device.finish(&logins, &AtomicBool::new(false)).unwrap();
    let requests = server.join().unwrap();
    let lines: Vec<&str> = (requests.iter())
        .map(|(head, _)| head.lines().next().unwrap())
        .collect();
    assert_eq!(
        lines,
        [
            "POST /login/device/code HTTP/1.1",
            "POST /login/oauth/access_token HTTP/1.1",
            "POST /login/oauth/access_token HTTP/1.1",
            "POST /login/oauth/access_token HTTP/1.1",
            "GET /copilot_internal/v2/token HTTP/1.1",
            "GET /models HTTP/1.1",
            "POST /models/claude-opus-5.5/policy HTTP/1.1",
        ]
    );
    assert_eq!(
        requests[0].1,
        format!("client_id={CLIENT_ID}&scope=read:user")
    );
    assert!(
        requests[1].1.contains("device_code=dc-1&grant_type="),
        "{}",
        requests[1].1
    );
    assert!(
        requests[4]
            .0
            .contains("authorization: Bearer gho_github\r\n")
    );
    assert!(
        requests[5]
            .0
            .contains("authorization: Bearer tid=1;exp=2;proxy-ep=")
    );
    // Each names scramjet-rs; only Copilot's API is told of an editor, which it requires.
    let ours = format!("user-agent: scramjet/{}\r\n", env!("CARGO_PKG_VERSION"));
    for (i, (head, _)) in requests.iter().enumerate() {
        assert!(head.contains(&ours), "{head}");
        let editor = head.contains("editor-version: vscode/1.107.0\r\n");
        assert_eq!(editor, i >= 5, "{head}");
        assert!(!head.contains("copilot-integration-id"), "{head}");
    }
    assert_eq!(requests[6].1, r#"{"state":"enabled"}"#);
    let saved = login::saved(&logins.auth).unwrap();
    let credential = &saved[PROVIDER];
    assert_eq!(credential["refresh"], "gho_github");
    assert_eq!(
        credential["expires"],
        json!(expires as f64 * 1000.0 - EARLY)
    );
    // The models are saved apart; the embedding model is not kept, the one enabled marked so.
    let text = std::fs::read_to_string(logins.listed(PROVIDER)).unwrap();
    let list: Value = serde_json::from_str(&text).unwrap();
    let ids: Vec<&str> = (list["data"].as_array().unwrap().iter())
        .filter_map(|model| model["id"].as_str())
        .collect();
    assert_eq!(
        ids,
        [
            "claude-opus-5.5",
            "gpt-6-luna",
            "kimi-k3",
            "gpt-4o-mini",
            "gpt-4o",
            "grok-4.6"
        ]
    );
    assert_eq!(list["data"][0]["policy"]["state"], "enabled");
    let entry = entry(credential, &list);
    assert_eq!(entry["baseUrl"], "https://api.business.githubcopilot.com");
    assert_eq!(entry["headers"]["X-GitHub-Api-Version"], "2026-06-01");
}

#[test]
fn a_saved_login_reads_its_models_again_and_keeps_them_when_that_fails() {
    let scratch = ScratchDir::new(
        std::env::temp_dir().join(format!("scramjet-copilot-relist-{}", std::process::id())),
    );
    let logins = login::Logins {
        auth: scratch.0.join("auth.json"),
        lists: scratch.0.join("logins"),
    };
    assert_eq!(
        relist_at(&logins, Some("http://127.0.0.1:1")).unwrap_err(),
        "not logged in to GitHub Copilot (/login)"
    );
    let credential = json!({"type": "oauth", "refresh": "gho", "access": "tid=1",
        "expires": login::now_ms() + 60_000.0});
    login::save(&logins.auth, PROVIDER, credential).unwrap();
    let before = json!({"fetched": 0, "data": [listed()[1]]});
    login::save_list(&logins.listed(PROVIDER), &before).unwrap();
    let read = || {
        let text = std::fs::read_to_string(logins.listed(PROVIDER)).unwrap();
        serde_json::from_str::<Value>(&text).unwrap()
    };
    // Unreachable, Copilot leaves the list as it was.
    assert!(relist_at(&logins, Some("http://127.0.0.1:1")).is_err());
    assert_eq!(read(), before);
    let (base, server) = serve_json(2, |head, _| match head.split(' ').nth(1) {
        Some("/models") => json!({"data": listed()}),
        _ => json!({}),
    });
    let started = login::now_ms();
    relist_at(&logins, Some(&base)).unwrap();
    let requests = server.join().unwrap();
    assert!(requests[0].0.contains("authorization: Bearer tid=1\r\n"));
    // As at a login, a model whose terms wait is enabled.
    assert_eq!(
        requests[1].0.lines().next(),
        Some("POST /models/claude-opus-5.5/policy HTTP/1.1")
    );
    let list = read();
    assert!(list["fetched"].as_f64().unwrap() >= started);
    assert_eq!(list["data"].as_array().unwrap().len(), 6);
    assert_eq!(list["data"][0]["policy"]["state"], "enabled");
}

#[test]
fn a_device_login_stops_when_cancelled_even_while_github_has_not_answered() {
    let (base, _) = serve_json(1, |_, _| {
        json!({"device_code": "dc", "user_code": "C", "verification_uri": "u",
            "interval": 0, "expires_in": 900})
    });
    // Takes the poll and never answers it.
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let token = format!(
        "http://{}/login/oauth/access_token",
        silent.local_addr().unwrap()
    );
    let held = std::thread::spawn(move || silent.accept().map(|(connection, _)| connection));
    let urls = Urls {
        device: format!("{base}/login/device/code"),
        token,
        copilot: String::new(),
        api: None,
    };
    let device = DeviceLogin::start_at(urls, None).unwrap();
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    let stop = {
        let cancel = cancel.clone();
        std::thread::spawn(move || {
            let _connection = held.join().unwrap().unwrap();
            std::thread::sleep(Duration::from_millis(50));
            cancel.store(true, Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(500));
        })
    };
    let started = Instant::now();
    let nowhere = login::Logins {
        auth: "/nonexistent/auth.json".into(),
        lists: "/nonexistent".into(),
    };
    let finished = device.finish(&nowhere, &cancel);
    assert_eq!(finished.unwrap_err(), login::CANCELLED);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "{:?}",
        started.elapsed()
    );
    stop.join().unwrap();
}

#[test]
fn the_models_listed_become_a_provider_of_those_that_take_tools() {
    let credential = json!({"access": "tid=1"});
    let mut list = json!({"data": listed()});
    // One not enabled is left out, as its requests would fail.
    assert_eq!(entry(&credential, &list)["models"][0]["id"], "gpt-6-luna");
    list["data"][0]["policy"]["state"] = json!("enabled");
    let entry = entry(&credential, &list);
    assert_eq!(entry["baseUrl"], format!("https://{DEFAULT_HOST}"));
    let levels = |levels: &[(&str, Value)]| {
        Value::Object(
            levels
                .iter()
                .map(|(level, sent)| (level.to_string(), sent.clone()))
                .collect(),
        )
    };
    assert_eq!(
        entry["models"],
        json!([
            {"id": "claude-opus-5.5", "name": "Claude Opus 5.5", "api": "anthropic-messages",
             "reasoning": true, "input": ["text", "image"], "contextWindow": 1000000,
             "maxTokens": 128000, "maxInputTokens": 872000,
             "thinkingLevelMap": levels(&[("off", Value::Null),
                ("minimal", Value::Null), ("low", json!("low")), ("medium", json!("medium")),
                ("high", json!("high")), ("xhigh", Value::Null), ("max", json!("max"))]),
             "cost": {"input": 4.0, "output": 20.0, "cacheRead": 0.2, "cacheWrite": 8.0,
                "longContext": {"above": 200000, "input": 6.0, "output": 24.0,
                    "cacheRead": 0.4, "cacheWrite": 9.0}}},
            {"id": "gpt-6-luna", "name": "GPT-6 Luna", "api": "openai-responses",
             "reasoning": true, "input": ["text"], "contextWindow": 528000,
             "maxTokens": 128000, "maxInputTokens": 400000,
             "thinkingLevelMap": levels(&[("off", json!("none")),
                ("minimal", Value::Null), ("low", json!("low")), ("medium", json!("medium")),
                ("high", Value::Null), ("xhigh", Value::Null), ("max", Value::Null)]),
             "cost": {"input": 0.0, "output": 0.0, "cacheRead": 0.0, "cacheWrite": 0.0}},
            {"id": "kimi-k3", "api": "openai-completions", "reasoning": false,
             "input": ["text"],
             "cost": {"input": 3.0, "output": 15.0, "cacheRead": 0.3, "cacheWrite": 0.0}},
        ])
    );
    // As a provider: Copilot's headers, the login's key, each model on its protocol.
    let providers = super::super::Providers::given(json!({"providers": {PROVIDER: entry}}));
    let model = providers.find("claude-opus-5.5").unwrap();
    let route = model.info.route.as_ref().unwrap();
    assert_eq!(route.authority, DEFAULT_HOST);
    let names: Vec<&str> = route
        .headers
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(
        names,
        ["editor-version", "user-agent", "x-github-api-version"]
    );
    assert_eq!(
        model.info.levels.as_deref().unwrap(),
        ["low", "medium", "high", "max"]
    );
    assert!(model.info.images);
    assert_eq!(model.info.input, Some(872000));
}

#[test]
fn a_request_says_who_asked_for_it_and_whether_it_holds_images() {
    let asked = |input: Value| request_headers(&json!({"input": input}), true);
    let user = json!({"role": "user", "content": [{"type": "input_text", "text": "hi"}]});
    let result = json!({"type": "function_call_output", "call_id": "c", "output": "x"});
    assert_eq!(
        asked(json!([user])),
        [
            ("x-initiator", "user".to_owned()),
            ("openai-intent", "conversation-edits".to_owned())
        ]
    );
    assert_eq!(
        asked(json!([user, result]))[0],
        ("x-initiator", "agent".to_owned())
    );
    // A summary's or a subagent's request ends with a user message too.
    let summary = request_headers(&json!({"input": [user]}), false);
    assert_eq!(summary[0], ("x-initiator", "agent".to_owned()));
    let image = json!({"role": "user", "content": [{"type": "input_image",
        "image_url": "data:image/png;base64,AAAA"}]});
    assert_eq!(
        asked(json!([image]))[2],
        ("copilot-vision-request", "true".to_owned())
    );
}

#[test]
fn an_enterprise_url_or_domain_names_its_host() {
    assert_eq!(enterprise_domain("  ").unwrap(), None);
    for typed in [
        "company.ghe.com",
        "https://company.ghe.com/",
        "https://user@Company.ghe.com:8443/login?x",
    ] {
        assert_eq!(
            enterprise_domain(typed).unwrap().as_deref(),
            Some("company.ghe.com")
        );
    }
    assert!(enterprise_domain("not a domain").is_err());
}

#[test]
fn a_token_names_the_host_its_requests_go_to() {
    let token = "tid=1;exp=2;proxy-ep=proxy.business.githubcopilot.com;st=dotcom";
    assert_eq!(host(token, None), "api.business.githubcopilot.com");
    assert_eq!(
        host("tid=1;exp=2", Some("company.ghe.com")),
        "copilot-api.company.ghe.com"
    );
    assert_eq!(host("tid=1", None), DEFAULT_HOST);
}
