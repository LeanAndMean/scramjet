use super::*;

#[test]
fn each_list_says_what_it_knows_of_its_models() {
    // Anthropic's: limits, thinking, its effort levels and images.
    let claude = json!({"id": "claude-opus-5-5", "type": "model", "display_name": "Claude Opus 5.5",
        "max_input_tokens": 1_000_000, "max_tokens": 128_000, "lifecycle": "active",
        "capabilities": {"image_input": {"supported": true},
            "thinking": {"supported": true, "types": {"adaptive": {"supported": true},
                "disabled": {"supported": true}}},
            "effort": {"supported": true, "low": {"supported": true},
                "medium": {"supported": true}, "high": {"supported": true},
                "xhigh": {"supported": true}, "max": {"supported": false}}}});
    let model = model(&claude).unwrap();
    assert_eq!(
        model,
        json!({"id": "claude-opus-5-5", "name": "Claude Opus 5.5", "reasoning": true,
            "input": ["text", "image"], "contextWindow": 1_000_000, "maxTokens": 128_000,
            "thinkingLevelMap": {"off": "none", "minimal": null, "low": "low",
                "medium": "medium", "high": "high", "xhigh": "xhigh", "max": null}})
    );
    let retired = json!({"id": "claude-2", "lifecycle": "retired"});
    assert_eq!(super::model(&retired), None);
    // OpenRouter's: prices a token, those that take tools, and its levels.
    let routed = json!({"id": "openai/gpt-6-luna", "name": "OpenAI: GPT-6 Luna",
        "context_length": 400_000, "top_provider": {"max_completion_tokens": 128_000},
        "architecture": {"input_modalities": ["text", "image", "file"]},
        "supported_parameters": ["tools", "reasoning", "max_tokens"],
        "reasoning": {"mandatory": true, "supported_efforts": ["low", "medium", "high"]},
        "pricing": {"prompt": "0.0000025", "completion": "0.00002",
            "input_cache_read": "0.00000025", "input_cache_write": null, "request": "0"}});
    let model = super::model(&routed).unwrap();
    assert_eq!(
        (
            &model["contextWindow"],
            &model["maxTokens"],
            &model["input"]
        ),
        (&json!(400_000), &json!(128_000), &json!(["text", "image"]))
    );
    assert_eq!(
        model["cost"],
        json!({"input": 2.5, "output": 20.0, "cacheRead": 0.25})
    );
    assert_eq!(model["thinkingLevelMap"]["off"], Value::Null);
    assert_eq!(model["thinkingLevelMap"]["medium"], "medium");
    let chat_only = json!({"id": "x/chat", "supported_parameters": ["temperature"]});
    assert_eq!(super::model(&chat_only), None);
    let auto = json!({"id": "openrouter/auto", "supported_parameters": ["tools"],
        "pricing": {"prompt": "-1", "completion": "-1"}});
    assert_eq!(super::model(&auto).unwrap().get("cost"), None);
    // `cacheWrite` is five minutes' rate; replies say which writes were kept for an hour.
    let pricing = json!({"input_cache_write": "0.00000375", "input_cache_write_1h": "0.000006"});
    assert_eq!(cost(&pricing).unwrap()["cacheWrite"], json!(3.75));
    // Its rates for long prompts, from their least number of tokens.
    let tiered = json!({"prompt": "0.0000001", "completion": "0.0000005", "overrides": [
        {"min_prompt_tokens": 200_000, "prompt": "0.0000004"},
        {"min_prompt_tokens": 100_000, "prompt": "0.0000002", "completion": "0.0000025"}]});
    assert_eq!(
        cost(&tiered).unwrap(),
        json!({"input": 0.1, "output": 0.5,
            "longContext": {"input": 0.2, "output": 2.5, "above": 99_999}})
    );
    // Mistral's, Groq's and vLLM's windows; Mistral's embedders and Groq's inactive models go.
    let mistral = json!({"id": "mistral-large", "max_context_length": 131_072,
        "capabilities": {"completion_chat": true, "function_calling": true, "vision": true}});
    let mistral = super::model(&mistral).unwrap();
    assert_eq!(
        (&mistral["contextWindow"], &mistral["input"][1]),
        (&json!(131_072), &json!("image"))
    );
    let embedder = json!({"id": "mistral-embed",
        "capabilities": {"completion_chat": false, "function_calling": false}});
    assert_eq!(super::model(&embedder), None);
    let groq = json!({"id": "llama", "context_window": 131_072, "max_completion_tokens": 32_768});
    let groq = super::model(&groq).unwrap();
    assert_eq!(
        (&groq["contextWindow"], &groq["maxTokens"]),
        (&json!(131_072), &json!(32_768))
    );
    assert_eq!(super::model(&json!({"id": "old", "active": false})), None);
    let vllm = super::model(&json!({"id": "qwen", "max_model_len": 32_768})).unwrap();
    assert_eq!(vllm["contextWindow"], 32_768);
    // OpenAI's and Ollama's say nothing but the id: Scramjet's defaults.
    let plain = super::model(&json!({"id": "gpt-6", "object": "model", "owned_by": "openai"}));
    assert_eq!(
        plain,
        Some(json!({"id": "gpt-6", "reasoning": false, "input": ["text"]}))
    );
    assert_eq!(super::model(&json!({"object": "model"})), None);
}

#[test]
fn overrides_say_what_a_list_does_not() {
    let listed = json!({"id": "gpt-6", "reasoning": false, "input": ["text"],
        "cost": {"input": 1.0, "output": 8.0}});
    let overrides = json!({"gpt-6": {"id": "renamed", "reasoning": true, "contextWindow": 400_000,
        "cost": {"output": 10.0}}, "other": {"reasoning": true}});
    let overridden = overridden(listed, overrides.as_object().unwrap());
    assert_eq!(
        overridden,
        json!({"id": "gpt-6", "reasoning": true, "input": ["text"], "contextWindow": 400_000,
            "cost": {"input": 1.0, "output": 10.0}})
    );
}

#[test]
fn patterns_of_ids_override_before_the_id_itself() {
    let overrides = json!({
        "*": {"contextWindow": 128_000},
        "claude-*": {"api": "anthropic-messages", "contextWindow": 1_000_000,
            "compat": {"a": 1}},
        "claude-haiku-4-*": {"contextWindow": 200_000, "compat": {"b": 2}},
        "claude-haiku-4-5": {"reasoning": false},
        "gpt-*-luna": {"api": "openai-responses"}});
    let overrides = overrides.as_object().unwrap();
    let model = |id: &str| overridden(json!({"id": id, "reasoning": true}), overrides);
    assert_eq!(
        model("claude-haiku-4-5"),
        json!({"id": "claude-haiku-4-5", "reasoning": false, "api": "anthropic-messages",
            "contextWindow": 200_000, "compat": {"a": 1, "b": 2}})
    );
    assert_eq!(model("claude-opus-5")["contextWindow"], 1_000_000);
    assert_eq!(model("gpt-6-luna")["api"], "openai-responses");
    assert_eq!(model("gpt-6-sol").get("api"), None);
    assert_eq!(model("deepseek")["contextWindow"], 128_000);
    assert!(matches("a*b*c", "abc") && matches("a*b*c", "axxbyyc"));
    assert!(!matches("a*b*c", "acb") && !matches("ab*ba", "aba") && !matches("a", "ab"));
}

#[test]
fn names_are_kept_inside_the_directory() {
    assert_eq!(file_name("openrouter"), "openrouter");
    assert_eq!(file_name("../my.provider"), "%2E%2E%2Fmy%2Eprovider");
    assert_eq!(query("a b/c"), "a%20b%2Fc");
}
