use super::*;

fn model(id: &str, name: Option<&str>, provider: Option<&str>) -> ModelOption {
    ModelOption {
        id: id.into(),
        name: name.map(str::to_owned),
        provider: provider.map(str::to_owned),
        reasoning: true,
        levels: None,
        window: None,
        output: None,
        images: true,
        rate: None,
    }
}

fn catalog() -> Vec<ModelOption> {
    vec![
        model(
            "claude-opus-5-5",
            Some("Claude Opus 5.5"),
            Some("anthropic"),
        ),
        model(
            "claude-sonnet-5",
            Some("Claude Sonnet 5"),
            Some("anthropic"),
        ),
        model(
            "claude-sonnet-5-5",
            Some("Claude Sonnet 5.5"),
            Some("anthropic"),
        ),
        model("claude-haiku-4-5-20251001", None, Some("anthropic")),
        model("claude-haiku-5-5", None, Some("anthropic")),
        model("gpt-6-luna", Some("GPT-6 Luna"), Some("openai")),
        model("gpt-5.6-luna", Some("GPT-5.6 Luna"), Some("openai")),
        model("local:7b", None, None),
    ]
}

#[test]
fn the_models_are_grouped_by_provider_the_current_ones_first_a_to_z() {
    let models = [
        model("claude-sonnet-5", None, Some("anthropic")),
        model("gpt-6-luna", None, Some("openai")),
        model("Claude-Opus-5-5", None, Some("anthropic")),
        model("claude-haiku-5-5", None, Some("anthropic")),
        model("claude-sonnet-5", None, Some("github-copilot")),
    ];
    let shown = |current: &str| -> Vec<String> {
        (grouped(&models, current).into_iter())
            .map(|row| match row {
                Row::Provider(provider) => format!("# {provider}"),
                Row::Model(model) => model.id.clone(),
            })
            .collect()
    };
    let copilot = ["# github-copilot", "claude-sonnet-5"];
    let rest = [
        "# anthropic",
        "claude-haiku-5-5",
        "Claude-Opus-5-5",
        "claude-sonnet-5",
    ];
    let rest = [&rest[..], &["# openai", "gpt-6-luna"]].concat();
    assert_eq!(
        shown("github-copilot/claude-sonnet-5"),
        [&copilot[..], &rest[..]].concat()
    );
    // A model no provider offers leaves them in their order.
    let anthropic = [
        "# anthropic",
        "claude-haiku-5-5",
        "Claude-Opus-5-5",
        "claude-sonnet-5",
    ];
    let others = [
        "# openai",
        "gpt-6-luna",
        "# github-copilot",
        "claude-sonnet-5",
    ];
    assert_eq!(shown("local:7b"), [&anthropic[..], &others[..]].concat());
    assert_eq!(shown("anthropic/claude-haiku-5-5"), shown("local:7b"));
}

/// The id of a reference to one of `catalog()`'s models.
fn id(reference: String) -> String {
    match reference.split_once('/') {
        Some((_, id)) => id.to_owned(),
        None => reference,
    }
}

fn ids(patterns: &[&str]) -> (Vec<(String, Option<String>)>, Vec<String>) {
    let patterns: Vec<String> = patterns.iter().map(|p| p.to_string()).collect();
    let (scoped, warnings) = resolve(&patterns, &catalog());
    let ids = scoped.into_iter().map(|s| (id(s.model), s.level)).collect();
    (ids, warnings)
}

fn just(ids: &[&str]) -> Vec<(String, Option<String>)> {
    ids.iter().map(|id| (id.to_string(), None)).collect()
}

#[test]
fn a_reference_names_a_model_by_provider_and_id_or_id_case_aside() {
    let models = catalog();
    let found = |reference| exact(reference, &models).map(|model| model.id.as_str());
    assert_eq!(
        found("anthropic/claude-haiku-5-5"),
        Some("claude-haiku-5-5")
    );
    assert_eq!(found(" OpenAI/GPT-6-Luna "), Some("gpt-6-luna"));
    assert_eq!(found("Local:7B"), Some("local:7b"));
    // Neither part of an id nor an empty reference.
    assert_eq!(found("haiku"), None);
    assert_eq!(found(""), None);
    assert_eq!(found("openai/claude-haiku-5-5"), None);
    // Several of the same id name none, as in Scramjet.
    let twice = [models[4].clone(), models[4].clone()];
    assert_eq!(exact("claude-haiku-5-5", &twice), None);
}

#[test]
fn the_model_option_names_one_model_as_scramjets_does() {
    let models = catalog();
    let named = |pattern| named(pattern, &models).map(|s| (id(s.model), s.level));
    let at = |id: &str, level: Option<&str>| Some((id.to_owned(), level.map(str::to_owned)));
    assert_eq!(named("Claude-Opus-5-5"), at("claude-opus-5-5", None));
    assert_eq!(named("haiku"), at("claude-haiku-5-5", None));
    assert_eq!(named("Sonnet 5.5"), at("claude-sonnet-5-5", None));
    // A level after the last colon, Scramjet's `off` as requests' `none`; an id's own colon.
    assert_eq!(named("opus:high"), at("claude-opus-5-5", Some("high")));
    assert_eq!(named("luna:off"), at("gpt-6-luna", Some("none")));
    assert_eq!(named("local:7b"), at("local:7b", None));
    assert_eq!(named("local:7b:low"), at("local:7b", Some("low")));
    // A provider's prefix limits the models to its own, else it is part of the pattern.
    assert_eq!(named("openai/luna"), at("gpt-6-luna", None));
    assert_eq!(
        named("anthropic/5-5:max"),
        at("claude-sonnet-5-5", Some("max"))
    );
    assert_eq!(named("openai/opus"), None);
    // As Scramjet's strict --model, an unknown level, a glob or no match names none.
    assert_eq!(named("opus:hgih"), None);
    assert_eq!(named("claude-*"), None);
    assert_eq!(named("mistral"), None);
}

#[test]
fn the_model_list_is_sorted_by_provider_with_scramjets_columns() {
    let card = |id: &str, provider, window, output, reasoning, images| ModelOption {
        window,
        output,
        reasoning,
        images,
        ..model(id, None, provider)
    };
    let models = [
        card(
            "gpt-6-luna",
            Some("openai"),
            Some(1_050_000),
            Some(128_000),
            true,
            true,
        ),
        card(
            "claude-haiku-4-5",
            Some("anthropic"),
            Some(200_000),
            Some(64_000),
            false,
            true,
        ),
        card(
            "deepseek-v4.1-flash",
            Some("deepseek"),
            Some(500_000),
            Some(32_768),
            true,
            false,
        ),
        card("bare", None, None, Some(999), true, true),
    ];
    assert_eq!(
        listing(&models, None),
        "provider   model                context  max-out  thinking  images\n\
             \x20          bare                 -        999      yes       yes\n\
             anthropic  claude-haiku-4-5     200K     64K      no        yes\n\
             deepseek   deepseek-v4.1-flash  500K     32.8K    yes       no\n\
             openai     gpt-6-luna           1.1M     128K     yes       yes\n"
    );
    let found = listing(&models, Some("openai luna"));
    assert_eq!(
        found.lines().skip(1).collect::<Vec<_>>(),
        ["openai    gpt-6-luna  1.1M     128K     yes       yes"]
    );
    assert_eq!(
        listing(&models, Some("zzz")),
        "No models matching \"zzz\"\n"
    );
    assert_eq!(listing(&[], None), "No provider offers any model\n");
}

#[test]
fn the_same_id_from_two_providers_is_two_models_named_by_reference() {
    let mut models = catalog();
    models.push(model("gpt-6-luna", None, Some("github-copilot")));
    let patterns = |patterns: &[&str]| -> Vec<String> {
        let patterns: Vec<String> = patterns.iter().map(|p| p.to_string()).collect();
        (resolve(&patterns, &models).0.into_iter())
            .map(|scoped| scoped.model)
            .collect()
    };
    // An id alone is the first provider's, as `--model` takes it.
    assert_eq!(patterns(&["gpt-6-luna"]), ["openai/gpt-6-luna"]);
    assert_eq!(
        patterns(&["github-copilot/gpt-6-luna", "*/gpt-6-luna"]),
        ["github-copilot/gpt-6-luna", "openai/gpt-6-luna"]
    );
    assert_eq!(patterns(&["local:7b"]), ["local:7b"]);
    let named = |pattern| named(pattern, &models).map(|scoped| scoped.model);
    assert_eq!(named("gpt-6-luna").as_deref(), Some("openai/gpt-6-luna"));
    assert_eq!(
        named("github-copilot/luna").as_deref(),
        Some("github-copilot/gpt-6-luna")
    );
    let scope = [&models[5], models.last().unwrap()].map(|model| Scoped {
        model: model.reference(),
        level: None,
    });
    let next = step(&scope, "openai/gpt-6-luna", 1).map(|s| s.model.as_str());
    assert_eq!(next, Some("github-copilot/gpt-6-luna"));
}

#[test]
fn a_pattern_names_a_model_or_the_newest_alias_that_contains_it() {
    assert_eq!(ids(&["CLAUDE-OPUS-5-5"]).0, just(&["claude-opus-5-5"]));
    assert_eq!(ids(&["openai/gpt-6-luna"]).0, just(&["gpt-6-luna"]));
    // The newest alias first, then a dated id; a display name matches too.
    assert_eq!(
        ids(&["sonnet", "haiku", "luna"]).0,
        just(&["claude-sonnet-5-5", "claude-haiku-5-5", "gpt-6-luna"])
    );
    assert_eq!(ids(&["4-5"]).0, just(&["claude-haiku-4-5-20251001"]));
    assert_eq!(ids(&["GPT-5.6 L"]).0, just(&["gpt-5.6-luna"]));
    assert_eq!(ids(&["local:7b"]).0, just(&["local:7b"]));
}

#[test]
fn a_glob_takes_every_model_it_matches_in_the_providers_order_each_once() {
    assert_eq!(
        ids(&["*luna", "anthropic/*sonnet*", "gpt-6-luna"]).0,
        just(&[
            "gpt-6-luna",
            "gpt-5.6-luna",
            "claude-sonnet-5",
            "claude-sonnet-5-5"
        ])
    );
    // `*` does not take a `/`, as minimatch's.
    assert_eq!(
        ids(&["*/gpt-6-luna", "claude-haiku-?-5"]).0,
        just(&["gpt-6-luna", "claude-haiku-5-5"])
    );
    assert_eq!(
        ids(&["claude-[a-o]*", "gpt-[!6]*"]).0,
        just(&[
            "claude-opus-5-5",
            "claude-haiku-4-5-20251001",
            "claude-haiku-5-5",
            "gpt-5.6-luna"
        ])
    );
    assert!(ids(&["anthropic*"]).0.is_empty());
}

#[test]
fn a_level_after_a_pattern_sets_the_effort_and_what_matches_nothing_is_said() {
    let high = |id: &str, level: &str| (id.to_string(), Some(level.to_string()));
    assert_eq!(
        ids(&[
            "sonnet:high",
            "*luna:off",
            "opus:hgih",
            "nothing",
            " ",
            "gemini:low"
        ]),
        (
            vec![
                high("claude-sonnet-5-5", "high"),
                high("gpt-6-luna", "none"),
                high("gpt-5.6-luna", "none"),
                ("claude-opus-5-5".to_string(), None),
            ],
            vec![
                "invalid thinking level \"hgih\" in pattern \"opus:hgih\"; using the default"
                    .to_string(),
                "no models match pattern \"nothing\"".to_string(),
                "no models match pattern \"gemini:low\"".to_string(),
            ]
        )
    );
}

fn chosen(on: Option<&[&str]>) -> Chosen {
    let strings = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect::<Vec<_>>();
    Chosen {
        all: strings(&["a", "b", "c", "d"]),
        on: on.map(strings),
    }
}

fn strings(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| id.to_string()).collect()
}

#[test]
fn the_list_switches_models_as_scramjets_does_and_keeps_those_on_first() {
    let mut list = chosen(None);
    assert_eq!(
        (list.order(), list.count(), list.scope()),
        (strings(&["a", "b", "c", "d"]), "all on".into(), vec![])
    );
    // With all on, the first switch leaves only that one on.
    list.toggle("c");
    assert_eq!(
        (list.order(), list.count(), list.scope()),
        (
            strings(&["c", "a", "b", "d"]),
            "1 of 4 on".into(),
            strings(&["c"])
        )
    );
    list.toggle("a");
    assert_eq!(list.order(), strings(&["c", "a", "b", "d"]));
    list.toggle("c");
    assert_eq!(list, chosen(Some(&["a"])));
    // Those shown, switched on after those on; all of them on is all on.
    list.enable(&strings(&["d", "a", "b"]));
    assert_eq!(list, chosen(Some(&["a", "d", "b"])));
    list.enable(&strings(&["c"]));
    assert_eq!(list, chosen(None));
    list.clear(&strings(&["b", "d"]));
    assert_eq!(list, chosen(Some(&["a", "c"])));
    list.clear(&strings(&["a", "b", "c", "d"]));
    // None on is no scope, as all on.
    assert_eq!((list.count(), list.scope()), ("0 of 4 on".into(), vec![]));
    // A provider's models go on, or off when all of them are on.
    list.provider(&strings(&["b", "c"]));
    assert_eq!(list, chosen(Some(&["b", "c"])));
    list.provider(&strings(&["b", "c"]));
    assert_eq!(list, chosen(Some(&[])));
    let mut all = chosen(None);
    all.provider(&strings(&["b", "c"]));
    assert_eq!(all, chosen(Some(&["a", "d"])));
}

#[test]
fn alt_up_and_down_move_a_model_among_those_on() {
    let mut list = chosen(Some(&["a", "b", "c"]));
    assert!(list.shift("c", -1));
    assert_eq!(list, chosen(Some(&["a", "c", "b"])));
    assert!(list.shift("a", 1));
    assert_eq!(list, chosen(Some(&["c", "a", "b"])));
    // Not past either end, nor one off, nor with all on.
    assert!(!list.shift("c", -1) && !list.shift("b", 1) && !list.shift("d", -1));
    assert!(!chosen(None).shift("a", 1));
    assert_eq!(list, chosen(Some(&["c", "a", "b"])));
}

#[test]
fn ctrl_p_steps_through_the_scope_and_wraps_around() {
    let scope: Vec<Scoped> = ["a", "b", "c"]
        .map(|id| Scoped {
            model: id.into(),
            level: None,
        })
        .to_vec();
    let at = |current: &str, steps| step(&scope, current, steps).map(|s| s.model.as_str());
    assert_eq!(
        [at("a", 1), at("c", 1), at("a", -1), at("b", 4), at("b", -2)],
        [Some("b"), Some("a"), Some("c"), Some("c"), Some("c")]
    );
    // From a model not in it, to the first or the last.
    assert_eq!(
        [at("x", 1), at("x", -1), at("x", 2)],
        [Some("a"), Some("c"), Some("b")]
    );
    // Back where it started, or nowhere to go.
    assert_eq!([at("a", 3), at("a", 0)], [None, None]);
    assert_eq!(step(&scope[..1], "a", 1), None);
    assert_eq!(
        step(&scope[..1], "x", 1).map(|s| s.model.as_str()),
        Some("a")
    );
    assert_eq!(step(&[], "x", 1), None);
}
