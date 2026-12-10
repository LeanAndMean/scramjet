use super::*;

#[test]
fn the_catalog_lists_all_listed_models_without_a_scope_and_ids_without_a_card() {
    let model = |id: &str, provider: Option<&str>, name: Option<&str>| ModelOption {
        id: id.into(),
        name: name.map(str::to_owned),
        provider: provider.map(str::to_owned),
        reasoning: true,
        levels: None,
        window: None,
        output: None,
        images: true,
        rate: None,
    };
    let models = [
        model("gpt-x", Some("openai"), Some("GPT X")),
        model("bare", None, None),
        model("claude-y", Some("anthropic"), Some("Claude Y")),
    ];
    assert_eq!(
        catalog(&models, &[]),
        "Available models (provider/id):\n- anthropic/claude-y (Claude Y)\n- bare (bare)\n- \
openai/gpt-x (GPT X)"
    );
    assert_eq!(catalog(&[], &[]), "No models are available.");
    let arguments = json!({"provider":"openai","model":"gpt-x"});
    assert_eq!(summary(&arguments), "openai/gpt-x");
}
