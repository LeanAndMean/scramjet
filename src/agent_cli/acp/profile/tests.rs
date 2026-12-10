use super::*;
use serde_json::json;

#[test]
fn a_profile_refuses_what_it_does_not_know_naming_it() {
    let refused = |given: Value| Profile::parse(&given).unwrap_err();
    assert_eq!(refused(json!([])), "profile must be an object");
    assert_eq!(
        refused(json!({"writeable": true})),
        "profile.writeable is not a profile key"
    );
    assert_eq!(
        refused(json!({"writable": "yes"})),
        "profile.writable must be true or false"
    );
    assert_eq!(
        refused(json!({"tools": "read"})),
        "profile.tools must be a list of strings"
    );
    assert_eq!(
        refused(json!({"tools": ["read", 1]})),
        "profile.tools must be a list of strings"
    );
    assert_eq!(
        refused(json!({"tools": ["read", "fly"]})),
        "profile.tools: fly is not one of Scramjet's tools"
    );
    assert_eq!(
        refused(json!({"read": ["refs"]})),
        "profile.read: refs is not an absolute path"
    );
    assert_eq!(
        refused(json!({"model": 4})),
        "profile.model must be a string"
    );
    assert!(
        refused(json!({"thinkingLevel": "lots"}))
            .starts_with("profile.thinkingLevel: lots is none of off, minimal, low"),
    );
    for tokens in [json!(0), json!(-5), json!(1.5), json!("4096")] {
        assert_eq!(
            refused(json!({"maxTokens": tokens})),
            "profile.maxTokens must be a positive whole number"
        );
    }
}

#[test]
fn a_profile_sets_the_sessions_instructions_and_tools_over_the_launch_options() {
    let given = json!({
        "systemPrompt": "/etc/hostname",
        "appendSystemPrompt": ["one", "two"],
        "contextFiles": false,
        "directives": false,
        "tools": ["read", "bash"],
        "model": "local/qwen3.8:27b",
        "thinkingLevel": "low",
        "maxTokens": 4096,
    });
    let profile = Profile::parse(&given).unwrap();
    assert!(!profile.confines());
    let arguments = [
        "--system-prompt",
        "launch",
        "--append-system-prompt",
        "x",
        "--model",
        "test/launch",
        "--provider",
        "test",
        "--thinking",
        "high",
    ];
    let mut options = Options::parse(arguments.iter().map(Into::into))
        .unwrap()
        .unwrap();
    profile.apply(&mut options);
    let prompt = &options.prompt;
    assert_eq!(prompt.system.as_deref(), Some("/etc/hostname"));
    assert!(prompt.system_text && prompt.append_text);
    assert_eq!(prompt.append, ["one", "two"]);
    assert!(prompt.no_context_files && prompt.no_directives);
    assert_eq!(options.only_tools, Some(vec!["read".into(), "bash".into()]));
    assert_eq!(options.model.as_deref(), Some("local/qwen3.8:27b"));
    assert_eq!(options.provider, None);
    assert_eq!(options.effort.as_deref(), Some("low"));
    assert_eq!(options.max_output_tokens, Some(4096));
    assert_eq!(profile.given, given);

    // What it leaves unset stays the launch's.
    let mut options = Options::parse(arguments.iter().map(Into::into))
        .unwrap()
        .unwrap();
    Profile::parse(&json!({"appendSystemPrompt": "only"}))
        .unwrap()
        .apply(&mut options);
    assert_eq!(options.prompt.system.as_deref(), Some("launch"));
    assert!(!options.prompt.system_text);
    assert_eq!(options.prompt.append, ["only"]);
    assert_eq!(options.only_tools, None);
    assert_eq!(options.model.as_deref(), Some("test/launch"));
    assert_eq!(options.effort.as_deref(), Some("high"));
}

#[cfg(unix)]
#[test]
fn any_reach_key_confines_the_session_read_only_and_off_the_network_by_default() {
    let profile = Profile::parse(&json!({"read": ["/data/refs"]})).unwrap();
    let reach = profile.reach.unwrap();
    assert_eq!(reach.read, [PathBuf::from("/data/refs")]);
    assert!(!reach.writable && !reach.network && reach.allow_write.is_empty());
    let profile = Profile::parse(&json!({"network": true})).unwrap();
    assert!(profile.confines());
}
