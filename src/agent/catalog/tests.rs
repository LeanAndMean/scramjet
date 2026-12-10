use super::*;

#[test]
fn a_catalog_offers_its_providers_in_their_protocols() {
    let catalog = r#"{
            "proxy-messages": {"id": "proxy-messages", "npm": "@ai-sdk/anthropic",
                "api": "http://127.0.0.1:9/v1", "env": [], "name": "Proxy", "models": {
                "claude-b": {"id": "claude-b", "name": "Claude B", "reasoning": true,
                    "tool_call": true, "reasoning_options": [{"type": "toggle"},
                        {"type": "effort", "values": ["none", "low", "high", "max"]}],
                    "modalities": {"input": ["text", "image", "pdf"], "output": ["text"]},
                    "limit": {"context": 1000000, "output": 128000},
                    "cost": {"input": 5, "output": 25, "cache_read": 0.5, "cache_write": 6.25,
                        "tiers": [{"input": 10, "output": 37.5, "tier": {"type": "context",
                            "size": 200000}}]}},
                "claude-a": {"id": "claude-a", "tool_call": true, "reasoning": false,
                    "limit": {"context": 200000, "output": 0}, "status": "beta"},
                "old": {"id": "old", "tool_call": true, "status": "deprecated"},
                "embed": {"id": "embed", "tool_call": false}}},
            "proxy-responses": {"npm": "@ai-sdk/openai", "api": "http://127.0.0.1:9/v1/",
                "env": ["SCRAMJET_TEST_UNSET_KEY"], "models": {
                "gpt": {"id": "gpt", "tool_call": true, "reasoning": true,
                    "limit": {"context": 400000, "output": 128000, "input": 272000},
                    "cost": {"input": 2, "output": 12, "context_over_200k": {"input": 4}}}}},
            "elsewhere": {"npm": "@ai-sdk/openai-compatible", "models": {
                "m": {"id": "m", "tool_call": true}}},
            "routed": {"npm": "@ai-sdk/openai-compatible", "api": "https://r.example/v1",
                "models": {
                    "own": {"id": "own", "tool_call": true,
                        "provider": {"npm": "@ai-sdk/anthropic", "api": "https://a.example/v1"}},
                    "filled": {"id": "filled", "tool_call": true,
                        "provider": {"api": "${ACCOUNT}/v1"}},
                    "gateway": {"id": "gateway", "tool_call": true,
                        "provider": {"npm": "@ai-sdk/gateway"}}}},
            "gateway": {"npm": "@ai-sdk/gateway", "models": {}},
            "broken": {"npm": "@ai-sdk/openai", "models": []}
        }"#;
    let offered = offered(catalog).unwrap();
    let names: Vec<&str> = offered.providers.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["proxy-messages", "proxy-responses", "routed"]);
    let skipped: Vec<(&str, &str)> = (offered.skipped.iter())
        .map(|(name, why)| (name.as_str(), why.as_str()))
        .collect();
    assert_eq!(
        skipped,
        [
            ("elsewhere", "it lists no models that take tools"),
            (
                "gateway",
                "its protocol (@ai-sdk/gateway) is not supported yet"
            ),
            ("broken", "it is not a provider with models"),
        ]
    );
    assert_eq!(offered.models(), 4);
    let (_, messages) = &offered.providers[0];
    // In the catalog's order, under Messages from the root; Anthropic's levels as it lists
    // them, `none` for off.
    assert_eq!(
        messages,
        &json!({"api": "anthropic-messages", "baseUrl": "http://127.0.0.1:9", "models": [
            {"id": "claude-b", "name": "Claude B", "reasoning": true,
                "input": ["text", "image"], "contextWindow": 1_000_000, "maxTokens": 128_000,
                "thinkingLevelMap": {"off": "none", "minimal": null, "low": "low",
                    "medium": null, "high": "high", "xhigh": null, "max": "max"},
                "cost": {"input": 5.0, "output": 25.0, "cacheRead": 0.5, "cacheWrite": 6.25,
                    "longContext": {"input": 10.0, "output": 37.5, "above": 200_000}}},
            {"id": "claude-a", "reasoning": false, "input": ["text"],
                "contextWindow": 200_000}]})
    );
    // A variable not set is no key.
    let (_, responses) = &offered.providers[1];
    assert_eq!(responses.get("apiKey"), None);
    assert_eq!(responses["baseUrl"], "http://127.0.0.1:9/v1");
    assert_eq!(
        responses["models"][0]["cost"],
        json!({"input": 2.0, "output": 12.0, "longContext": {"input": 4.0, "above": 200_000}})
    );
    assert_eq!(responses["models"][0]["maxInputTokens"], 272_000);
    let (_, routed) = &offered.providers[2];
    assert_eq!(
        routed["models"],
        json!([{"id": "own", "api": "anthropic-messages", "baseUrl": "https://a.example",
            "reasoning": false, "input": ["text"]}])
    );
    assert!(super::offered("[]").is_err());
    assert!(super::offered("{\"a\": 1}").unwrap().providers.is_empty());
}

#[test]
fn the_gateway_extension_gives_rates_by_header_and_rejected_fields() {
    let catalog = r#"{"gw": {"npm": "@ai-sdk/anthropic", "models": {
            "claude": {"id": "claude", "tool_call": true,
                "cost": {"input": 3, "output": 15},
                "provider": {"npm": "@ai-sdk/anthropic", "api": "http://127.0.0.1:9/v1"},
                "x-gateway": {"cost_by_header": {"header": "X-LLM-Backend", "values": {
                    "a": {"input": 3, "output": 15, "cache_write": 3.75,
                        "tiers": [{"input": 6, "tier": {"type": "context", "size": 200000}}]},
                    "b": {"input": 4},
                    "broken": {"input": "free"}}}}},
            "gpt": {"id": "gpt", "tool_call": true,
                "provider": {"npm": "@ai-sdk/openai", "api": "http://127.0.0.1:9/v1"},
                "x-gateway": {"unsupported_request_fields":
                    ["prompt_cache_retention", "prompt_cache_options"],
                    "cost_by_header": {"header": "x", "values": {}}}}}}}"#;
    let offered = offered(catalog).unwrap();
    let models = &offered.providers[0].1["models"];
    assert_eq!(
        models[0]["cost"],
        json!({"input": 3.0, "output": 15.0, "header": "X-LLM-Backend", "byHeader": {
            "a": {"input": 3.0, "output": 15.0, "cacheWrite": 3.75,
                "longContext": {"input": 6.0, "above": 200_000}},
            "b": {"input": 4.0}}})
    );
    let prices = super::super::pricing::Prices::of(&models[0]["cost"]);
    assert_eq!(prices.header(), Some("x-llm-backend"));
    assert_eq!(models[0].get("compat"), None);
    assert_eq!(models[1].get("cost"), None);
    assert_eq!(
        models[1]["compat"],
        json!({"supportsLongCacheRetention": false})
    );
}

#[test]
fn a_model_that_reasons_with_an_empty_effort_list_takes_no_level() {
    let catalog = r#"{"p": {"npm": "@ai-sdk/anthropic", "api": "http://127.0.0.1:9/v1",
            "models": {
                "ergo": {"id": "ergo", "tool_call": true, "reasoning": true,
                    "reasoning_options": [{"type": "effort", "values": []}]},
                "luna": {"id": "luna", "tool_call": true, "reasoning": true}}}}"#;
    let offered = offered(catalog).unwrap();
    let (name, entry) = &offered.providers[0];
    let providers = super::super::providers::Providers::given(json!({"providers": {
        name.as_str(): entry,
    }}));
    let levels = |id: &str| providers.find(id).unwrap().info.levels.clone();
    assert_eq!(levels("ergo"), Some(Vec::new()));
    // Without effort options, the levels a model that reasons takes unless told otherwise.
    assert_eq!(
        levels("luna").unwrap(),
        ["none", "minimal", "low", "medium", "high"]
    );
}

#[test]
fn long_urls_make_short_file_names() {
    assert_eq!(
        file_name("http://127.0.0.1:8/c"),
        "http%3A%2F%2F127%2E0%2E0%2E1%3A8%2Fc"
    );
    let long = format!("https://example.com/{}", "a".repeat(300));
    let name = file_name(&long);
    assert_eq!(name.len(), 117);
    assert_ne!(name, file_name(&format!("{long}b")));
}
