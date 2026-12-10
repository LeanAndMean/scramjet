use super::*;
use crate::agent::tests::{ScratchDir, serve_json};
use serde_json::json;

fn route(models: &Providers, id: &str) -> Route {
    models.find(id).unwrap().info.route.clone().unwrap()
}

#[test]
fn entries_say_where_requests_go_and_what_each_model_takes() {
    let providers = Providers::given(json!({"providers": {
        "local": {
            "baseUrl": "http://127.0.0.1:18080/v1/",
            "api": "openai-responses",
            "apiKey": "literal-key",
            "headers": {"X-Team": "core"},
            "models": [
                {"id": "luna", "name": "Luna", "reasoning": true, "input": ["text", "image"],
                    "contextWindow": 1_050_000, "maxTokens": 128_000, "maxInputTokens": 922_000,
                    "thinkingLevelMap": {"minimal": null, "xhigh": "xhigh"}},
                {"id": "claude", "api": "anthropic-messages", "baseUrl": "http://[::1]:9",
                    "authHeader": true, "headers": {"x-team": "messages"}},
                {"id": "plain"},
                {"id": "chat", "api": "openai-completions", "baseUrl": "http://localhost:11434/v1",
                    "compat": {"maxTokensField": "max_tokens"}},
            ],
        },
    }}));
    assert_eq!(providers.problems(), [] as [String; 0]);
    let luna = providers.find("luna").unwrap();
    assert_eq!(
        (luna.name.as_deref(), luna.provider.as_str()),
        (Some("Luna"), "local")
    );
    let info = &luna.info;
    assert_eq!(info.protocol, Protocol::Responses);
    assert_eq!((info.window, info.output), (Some(1_050_000), Some(128_000)));
    assert_eq!(info.input, Some(922_000));
    assert!(info.reasoning && info.images);
    assert_eq!(
        info.levels.as_deref().unwrap(),
        ["none", "low", "medium", "high", "xhigh"]
    );
    // A level sent as another's is taken once, as in Scramjet's maps for GPT-5.
    let (shared, renamed) = levels(&json!({"xhigh": "xhigh", "minimal": "low"}));
    assert_eq!(shared, ["none", "low", "medium", "high", "xhigh"]);
    assert_eq!(renamed, []);
    // A level sent as a text of the map's own keeps Scramjet's name, and is sent as that text.
    let (named, renamed) = levels(&json!({"off": "disabled", "xhigh": "max"}));
    assert_eq!(named, ["none", "minimal", "low", "medium", "high", "xhigh"]);
    let pair = |level: &str, text: &str| (level.to_owned(), text.to_owned());
    assert_eq!(renamed, [pair("none", "disabled"), pair("xhigh", "max")]);
    let local = route(&providers, "luna");
    assert_eq!((local.host.as_str(), local.port), ("127.0.0.1", 18080));
    assert_eq!(
        (local.authority.as_str(), local.path.as_str()),
        ("127.0.0.1:18080", "/v1")
    );
    let headers = [("authorization", "Bearer literal-key"), ("x-team", "core")];
    let headers = headers.map(|(name, value)| (name.to_owned(), value.to_owned()));
    assert_eq!(local.headers, headers);
    // A model's own fields come first; Messages has its key in x-api-key.
    let claude = route(&providers, "claude");
    assert_eq!(
        providers.find("claude").unwrap().info.protocol,
        Protocol::Messages
    );
    assert_eq!(
        (claude.host.as_str(), claude.port, claude.path.as_str()),
        ("::1", 9, "")
    );
    let names: Vec<&str> = claude
        .headers
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(names, ["x-api-key", "authorization", "x-team"]);
    assert_eq!(claude.headers[2].1, "messages");
    // Scramjet's defaults: no reasoning, text only, nothing known of its limits or prices.
    let plain = &providers.find("plain").unwrap().info;
    assert!(!plain.reasoning && !plain.images && plain.levels.is_none());
    assert_eq!(
        (plain.window, plain.output, plain.prices.header()),
        (None, None, None)
    );
    // Keys are not shown.
    assert!(!format!("{:?}", providers.models()).contains("literal-key"));
    // Chat Completions takes the key as Responses does.
    let chat = providers.find("chat").unwrap();
    assert_eq!(chat.info.protocol, Protocol::Completions);
    assert_eq!(route(&providers, "chat").headers[0], headers[0]);
    assert_ne!(chat.info.compat, Compat::default());
    assert_eq!(providers.options()[0].provider.as_deref(), Some("local"));
    assert_eq!(providers.info("unknown"), ModelInfo::guess("unknown"));
}

#[test]
fn keys_and_headers_are_read_from_the_variables_they_name() {
    // SAFETY: no other test reads or writes this variable.
    unsafe { std::env::set_var("SCRAMJET_RS_PROVIDERS_TEST_KEY", "from-the-environment") };
    let providers = Providers::given(json!({"providers": {"p": {
        "baseUrl": "http://localhost", "api": "anthropic-messages",
        "apiKey": "SCRAMJET_RS_PROVIDERS_TEST_KEY", "models": [{"id": "m"}],
    }}}));
    let route = route(&providers, "m");
    assert_eq!((route.port, route.authority.as_str()), (80, "localhost"));
    let key = ("x-api-key".to_owned(), "from-the-environment".to_owned());
    assert_eq!(route.headers, [key]);
}

#[test]
fn commands_are_kept_to_run_at_each_request_and_a_later_value_replaces_one() {
    let providers = Providers::given(json!({"providers": {"p": {
        "baseUrl": "http://localhost", "api": "anthropic-messages", "apiKey": "!pass key", "authHeader": true,
        "headers": {"x-team": "!pass team", "X-Api-Key": "literal"},
        "models": [{"id": "m", "headers": {"x-team": "t", "x-user": "!whoami"}}],
    }}}));
    assert_eq!(providers.problems(), [] as [&str; 0]);
    let route = route(&providers, "m");
    let header = |name: &str, value: &str| (name.to_owned(), value.to_owned());
    assert_eq!(
        route.headers,
        [header("x-api-key", "literal"), header("x-team", "t")]
    );
    let commanded: Vec<(&str, &str, &str, &str)> = (route.commanded.iter())
        .map(|c| {
            (
                c.header.as_str(),
                c.prefix,
                c.command.as_str(),
                c.what.as_str(),
            )
        })
        .collect();
    assert_eq!(
        commanded,
        [
            ("authorization", "Bearer ", "pass key", "apiKey"),
            ("x-user", "", "whoami", "the header x-user"),
        ]
    );
    assert!(!format!("{route:?}").contains("pass"));
}

/// `tests/compatibility`'s `models.json` files, the user's and packages', read with no
/// problem, each key still one the reader takes: in its place, a value of no field's type is
/// said, where a key no longer read would be passed over in silence (the compatibility
/// promise).
#[test]
fn earlier_versions_models_files_are_read_as_they_were() {
    fn leaves(value: &Value, at: Vec<String>, found: &mut Vec<Vec<String>>) {
        match value {
            Value::Object(object) if !object.is_empty() => {
                for (key, value) in object {
                    let mut path = at.clone();
                    path.push(key.clone());
                    leaves(value, path, found);
                }
            }
            Value::Array(items) if items.iter().any(Value::is_object) => {
                for (n, item) in items.iter().enumerate() {
                    let mut path = at.clone();
                    path.push(n.to_string());
                    leaves(item, path, found);
                }
            }
            _ => found.push(at),
        }
    }
    fn models_files(directory: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            match path.is_dir() {
                true => models_files(&path, found),
                false if path.ends_with("models.json") => found.push(path),
                false => {}
            }
        }
    }
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/compatibility");
    let mut files = Vec::new();
    models_files(&fixtures, &mut files);
    assert!(files.len() >= 2, "{files:?}");
    let mut unread = Vec::new();
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap().replace("PORT", "1");
        let document: Value = serde_json::from_str(&text).unwrap();
        let providers = Providers::given(document.clone());
        assert!(
            providers.problems().is_empty(),
            "{}: {:?}",
            path.display(),
            providers.problems()
        );
        assert!(!providers.models().is_empty(), "{}", path.display());
        let mut found = Vec::new();
        leaves(&document, Vec::new(), &mut found);
        for leaf in found {
            let mut changed = document.clone();
            let mut value = &mut changed;
            for key in &leaf {
                value = match value {
                    Value::Array(items) => &mut items[key.parse::<usize>().unwrap()],
                    _ => &mut value[key],
                };
            }
            *value = json!([["no field's type"]]);
            if Providers::given(changed).problems().is_empty() {
                unread.push(format!("{}: {leaf:?}", path.display()));
            }
        }
    }
    assert!(unread.is_empty(), "not read: {unread:#?}");
}

#[test]
fn a_models_json_needing_a_later_scramjet_is_not_read_but_hides_its_stores() {
    let running = env!("CARGO_PKG_VERSION");
    let wanting = |wanted: Value| {
        let document = json!({"engines": wanted, "credentialFiles": ["/stores/a"],
            "logins": {"co": {"command": ["./login"]}},
            "providers": {"a": {"baseUrl": "http://a/v1", "api": "openai-responses",
                "models": [{"id": "m"}]}}});
        Providers::given(document)
    };
    for met in [
        json!({"scramjet": format!(">={running}")}),
        json!({"scramjet": ">= 2.0.0"}),
        json!({"node": ">=99"}),
    ] {
        let providers = wanting(met);
        assert_eq!(providers.models().len(), 1);
        assert_eq!(providers.login_programs().len(), 1);
        assert!(
            providers.problems().is_empty(),
            "{:?}",
            providers.problems()
        );
    }
    let later = wanting(json!({"scramjet": ">=99.0.0"}));
    assert!(later.models().is_empty() && later.login_programs().is_empty());
    assert!((later.credential_files().iter()).any(|file| file.ends_with("stores/a")));
    assert_eq!(
        later.problems(),
        [format!(
            "models: needs Scramjet 99.0.0 or later, and this is {running}; \
                 `scramjet update self` updates it"
        )]
    );
    for unread in [
        json!("2.0.0"),
        json!({"scramjet": "^2.0.0"}),
        json!({"scramjet": 2}),
        json!({"scramjet": ">=2.0"}),
        json!({"scramjet": ">=2.0.x"}),
    ] {
        let providers = wanting(unread);
        assert!(providers.models().is_empty());
        assert_eq!(
            providers.problems(),
            [
                "models: engines must be {\"scramjet\": \">=X.Y.Z\"}, the earliest \
                  Scramjet it works with; not read"
            ]
        );
    }
}

#[test]
fn a_models_field_of_the_wrong_type_is_said_and_ignored() {
    let providers = Providers::given(json!({"providers": {"a": {
    "baseUrl": "http://a/v1", "api": "openai-responses", "models": [
        {"id": "m", "name": 7, "reasoning": "yes", "input": "image",
            "contextWindow": "200000", "maxTokens": 1.5, "maxInputTokens": null,
            "cost": {"input": "1.25", "output": 10, "longContext": {"above": -1},
                "byHeader": {"eu": 2}}},
        {"id": "n", "cost": [1, 2]},
    ]}}}));
    let ids: Vec<String> = (providers.models().iter()).map(Model::reference).collect();
    assert_eq!(ids, ["a/m", "a/n"]);
    let m = &providers.models()[0];
    assert_eq!(
        (m.name.as_deref(), m.info.window, m.info.output),
        (None, None, None)
    );
    assert!(!m.info.reasoning && !m.info.images);
    let said = |problem: &str| format!("models: provider a: model {problem}; ignored");
    assert_eq!(
        providers.problems(),
        [
            said("m: name must be a text"),
            said("m: reasoning must be true or false"),
            said("m: input must be a list such as [\"text\", \"image\"]"),
            said("m: contextWindow must be a number of tokens"),
            said("m: maxTokens must be a whole number of tokens"),
            said("m: cost.input must be a number of dollars per million tokens"),
            said("m: cost.longContext.above must be a whole number of tokens"),
            said("m: cost.byHeader.eu must be an object of prices"),
            said("n: cost must be an object of prices"),
        ]
    );
}

#[test]
fn a_mistyped_key_is_said_with_the_one_meant_and_others_pass() {
    let providers = Providers::given(json!({
        "providersComand": ["./list"], "$schema": "x",
        "providers": {
            "a": {"base_url": "http://a/v1", "baseUrl": "http://a/v1", "api": "openai-responses",
                "modelOverides": {}, "somethingNew": 1, "models": [
                {"id": "m", "contextWindw": 5, "MaxTokens": 3, "requestLimits": {},
                    "cost": {"inptu": 1, "output": 2}},
                {"id": "n", "api": "openai-respones"},
            ]},
            "b": {"baseUrl": "http://b/v1", "api": "anthropic-mesages"},
        },
    }));
    let ids: Vec<String> = (providers.models().iter()).map(Model::reference).collect();
    assert_eq!(ids, ["a/m"]);
    assert_eq!(
        providers.problems(),
        [
            "models: providersComand is not read; did you mean providersCommand?",
            "models: provider a: base_url is not read; did you mean baseUrl?",
            "models: provider a: modelOverides is not read; did you mean modelOverrides?",
            "models: provider a: model m: MaxTokens is not read; did you mean maxTokens?",
            "models: provider a: model m: contextWindw is not read; did you mean \
                 contextWindow?",
            "models: provider a: model m: cost.inptu is not read; did you mean cost.input?",
            "models: provider a: model n: api openai-respones is not one Scramjet takes \
                 (openai-responses, anthropic-messages or openai-completions); did you mean \
                 openai-responses?",
            "models: provider b: lists no models, and its api anthropic-mesages is not one \
                 whose server it asks for them (openai-responses, anthropic-messages or \
                 openai-completions); did you mean anthropic-messages?",
        ]
    );
}

#[test]
fn an_agent_files_model_names_the_newest_of_its_family() {
    let providers = Providers::given(json!({
        "providers": {
            "a": {"baseUrl": "http://a/v1", "api": "anthropic-messages", "models": [
                {"id": "claude-sonnet-4-5"}, {"id": "claude-sonnet-5-20261001"},
                {"id": "claude-haiku-4-5"},
            ]},
            "b": {"baseUrl": "http://b/v1", "api": "anthropic-messages", "models": [
                {"id": "claude-sonnet-5"}, {"id": "claude-opus-5-5"},
            ]},
        },
    }));
    let family = |name, provider| providers.family(name, provider).map(Model::reference);
    assert_eq!(
        family("sonnet", "a").as_deref(),
        Some("a/claude-sonnet-4-5")
    );
    assert_eq!(family("Sonnet", "b").as_deref(), Some("b/claude-sonnet-5"));
    assert_eq!(family("opus", "a").as_deref(), Some("b/claude-opus-5-5"));
    assert_eq!(
        family("a/claude-haiku-4-5", "b").as_deref(),
        Some("a/claude-haiku-4-5")
    );
    assert_eq!(family("gpt", "a"), None);
}

#[test]
fn what_is_wrong_is_said_and_the_rest_is_offered() {
    let providers = Providers::given(json!({
        "providers": {
            "a": {"baseUrl": "http://a/v1", "api": "openai-responses", "models": [
                {"id": "m"}, {"name": "no id"}, {"id": "chat", "api": "google-generative-ai"},
                {"id": "odd", "api": "openai-completions", "compat": {"supportsStore": 1}},
                {"id": "shell", "headers": {"x shell": "!pass show key"}},
                {"id": "bad", "headers": {"x-bad": "line\nbreak"}},
                {"id": "m", "name": "again"},
            ]},
            "b": {"baseUrl": "http://b/v1", "api": "openai-responses",
                "models": [{"id": "m"}, {"id": "n"}]},
            "c": {"baseUrl": "http://c"},
        },
        "providersCommand": "not a list",
    }));
    let ids: Vec<String> = (providers.models().iter()).map(Model::reference).collect();
    assert_eq!(ids, ["a/m", "b/m", "b/n"]);
    // Its reference names a provider's model; its id, the first's.
    let provider = |name| providers.find(name).map(|model| model.provider.as_str());
    assert_eq!((provider("m"), provider("b/m")), (Some("a"), Some("b")));
    assert_eq!(
        (provider("c/m"), provider("a/n"), provider("/m")),
        (None, None, None)
    );
    assert_eq!(providers.reference("m"), "a/m");
    assert_eq!(providers.reference("z/m"), "z/m");
    assert_eq!(providers.info("b/m").id, "m");
    assert_eq!(providers.info("z/m"), ModelInfo::guess("z/m"));
    assert_eq!(
        providers.problems(),
        [
            "models: provider a: a model has no id",
            "models: provider a: model chat: api google-generative-ai is not one Scramjet takes \
                 (openai-responses, anthropic-messages or openai-completions)",
            "models: provider a: model odd: compat.supportsStore must be true or false",
            "models: provider a: model shell: the header x shell is not valid in HTTP",
            "models: provider a: model bad: the header x-bad is not valid in HTTP",
            "models: provider a: model m is listed already; not offered here",
            "models: provider c: lists no models, and has no baseUrl and api \
                 (openai-responses, anthropic-messages or openai-completions) to ask its server \
                 for them",
            "models: providersCommand must be a program and its arguments, as a list of strings",
        ]
    );
}

#[test]
#[cfg_attr(windows, ignore = "runs `sh` scripts as programs")]
fn a_program_lists_more_providers_and_its_failures_are_said() {
    let scratch = ScratchDir::new(
        std::env::temp_dir().join(format!("scramjet-rs-providers-{}", std::process::id())),
    );
    let script = |name: &str, body: &str| {
        crate::agent::tests::script(&scratch.0.join(name), body);
    };
    let listed = json!({"version": 1, "providers": {"served": {
        "baseUrl": "http://127.0.0.1:1/v1", "api": "openai-responses",
        "models": [{"id": "from-program"}],
    }}});
    script(
        "list",
        &format!(
            "[ \"$1\" = arg ] && [ \"$PWD\" = \"{}\" ] && echo '{listed}'",
            // macOS's temporary directory is under /var, a link to /private/var.
            std::fs::canonicalize(&scratch.0).unwrap().display()
        ),
    );
    script("fail", "echo 'cannot reach the server' >&2; exit 3");
    script("old", "echo '{\"version\": 2}'");
    script("slow", "sleep 10 & echo $! > slow.pid; wait");
    script(
        "background",
        &format!("sleep 10 & echo $! > background.pid; echo '{listed}'"),
    );
    script(
        "noisy",
        &format!(
            "i=0; while [ $i -lt 3000 ]; do echo \"progress line $i of many\" >&2; i=$((i+1)); done; echo '{listed}'"
        ),
    );
    let file = scratch.0.join("models.json");
    let write = |document: Value| std::fs::write(&file, document.to_string()).unwrap();
    write(json!({
        "providers": {"own": {"baseUrl": "http://x", "api": "openai-responses",
            "models": [{"id": "own"}]}},
        "providersCommand": ["./list", "arg"],
    }));
    let mut providers = Providers::read(vec![file.clone(), scratch.0.join("absent.json")], None);
    let ids: Vec<&str> = providers.models().iter().map(|m| m.id.as_str()).collect();
    assert_eq!(
        (ids, providers.problems()),
        (vec!["own", "from-program"], &[] as &[String])
    );
    assert_eq!(route(&providers, "from-program").provider, "served");
    let shown = file.display();
    for (program, problem) in [
        (
            "./fail",
            "./fail failed (exit status: 3): cannot reach the server".to_owned(),
        ),
        ("./old", "./old speaks version 2, not 1".to_owned()),
        (
            "./absent",
            format!(
                "cannot run ./absent: there is no {}",
                scratch.0.join("absent").display()
            ),
        ),
    ] {
        write(json!({"providersCommand": [program]}));
        providers.reload();
        assert_eq!(providers.problems(), [format!("{shown}: {problem}")]);
        assert!(providers.models().is_empty());
    }
    // More than the 64 KiB of errors kept.
    write(json!({"providersCommand": ["./noisy"]}));
    providers.reload();
    assert_eq!(providers.problems(), [] as [String; 0]);
    assert_eq!(providers.models().len(), 1);
    // The limit holds for a program and what it leaves running on its output, which ends.
    let gone = |name: &str| {
        let pid = std::fs::read_to_string(scratch.0.join(name)).unwrap();
        let process = PathBuf::from(format!("/proc/{}", pid.trim()));
        let until = Instant::now() + Duration::from_secs(2);
        while process.exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        !process.exists()
    };
    for program in ["slow", "background"] {
        write(json!({"providersCommand": [format!("./{program}")]}));
        let started = Instant::now();
        providers.reload();
        assert!(started.elapsed() < COMMAND_TIMEOUT + Duration::from_secs(1));
        assert_eq!(
            providers.problems(),
            [format!("{shown}: ./{program} gave no answer within 2s")]
        );
        assert!(gone(&format!("{program}.pid")), "{program}");
    }
    std::fs::write(&file, "{").unwrap();
    providers.reload();
    assert!(providers.problems()[0].starts_with(&format!("{shown}: EOF while parsing")));
    assert_eq!(
        providers.files(),
        [file.as_path(), &scratch.0.join("absent.json")]
    );
}

#[test]
fn a_login_adds_its_models_after_the_files_unless_a_file_names_its_provider() {
    let scratch = ScratchDir::new(
        std::env::temp_dir().join(format!("scramjet-providers-login-{}", std::process::id())),
    );
    let logins = Logins {
        auth: scratch.0.join("auth.json"),
        lists: scratch.0.join("logins"),
    };
    let auth = logins.auth.clone();
    let listed = |id: &str| {
        json!({"id": id, "capabilities": {"type": "chat", "supports": {"tool_calls": true}},
            "supported_endpoints": ["/responses"]})
    };
    let credential = json!({"type": "oauth", "access": "tid=1;proxy-ep=proxy.x.example"});
    super::super::login::save(&auth, "github-copilot", credential).unwrap();
    // Logged in without the list, the login is to be done again.
    let providers = Providers::given_logged_in(json!({}), logins.clone());
    assert_eq!(
        providers.problems(),
        ["github-copilot (/login): the login listed no models that take tools; /login again"]
    );
    let list = json!({"data": [listed("gpt-6-luna"), listed("grok-4.6"), listed("gpt-6-sol")]});
    std::fs::create_dir_all(&logins.lists).unwrap();
    std::fs::write(logins.listed("github-copilot"), list.to_string()).unwrap();
    let openai = json!({"baseUrl": "http://127.0.0.1:9/v1", "api": "openai-responses",
        "apiKey": "k", "models": [{"id": "gpt-6-luna"}, {"id": "gpt-6-sol"}]});
    let providers =
        Providers::given_logged_in(json!({"providers": {"openai": openai}}), logins.clone());
    // Models another provider offers too are the login's as well.
    let ids: Vec<String> = (providers.models().iter()).map(Model::reference).collect();
    assert_eq!(
        ids,
        [
            "openai/gpt-6-luna",
            "openai/gpt-6-sol",
            "github-copilot/gpt-6-luna",
            "github-copilot/grok-4.6",
            "github-copilot/gpt-6-sol"
        ]
    );
    assert_eq!(providers.problems(), [] as [String; 0]);
    let luna = route(&providers, "github-copilot/gpt-6-luna");
    assert_eq!((luna.provider.as_str(), luna.tls), ("github-copilot", true));
    let grok = route(&providers, "grok-4.6");
    assert_eq!((grok.tls, grok.authority.as_str()), (true, "api.x.example"));
    assert_eq!(grok.login.unwrap().file, auth);
    // A file that names the provider replaces the login's list, and takes its token to the
    // login's own server only.
    let named = json!({"providers": {"github-copilot": {"baseUrl": "https://API.x.example",
        "api": "openai-completions", "models": [{"id": "kimi-k3"},
            {"id": "local", "baseUrl": "http://127.0.0.1:9"},
            {"id": "proxied", "baseUrl": "https://proxy.x.example"},
            {"id": "open", "baseUrl": "http://api.x.example:443"}]}}});
    let providers = Providers::given_logged_in(named, logins.clone());
    let ids: Vec<&str> = providers
        .models()
        .iter()
        .map(|model| model.id.as_str())
        .collect();
    assert_eq!(ids, ["kimi-k3", "local"]);
    assert!(route(&providers, "kimi-k3").login.is_some());
    assert_eq!(
        providers.problems(),
        [
            "models: provider github-copilot: model proxied: github-copilot's login is for \
                 https://api.x.example:443, not https://proxy.x.example:443; its token goes only \
                 to the servers its login names and to this machine",
            "models: provider github-copilot: model open: github-copilot's login would go \
                 over http:// to http://api.x.example:443, unencrypted; a login's token goes \
                 over http:// only to this machine"
        ]
    );
    // Logged out, the login's models go.
    super::super::login::logout(&logins, "github-copilot").unwrap();
    assert!(!logins.listed("github-copilot").exists());
    assert!(
        Providers::given_logged_in(json!({}), logins)
            .models()
            .is_empty()
    );
}

#[test]
fn a_listed_provider_routes_each_model_by_the_protocol_its_pattern_gives() {
    let scratch = ScratchDir::new(
        std::env::temp_dir().join(format!("scramjet-providers-routed-{}", std::process::id())),
    );
    let logins = Logins {
        auth: scratch.0.join("auth.json"),
        lists: scratch.0.join("logins"),
    };
    let (base, server) = serve_json(
        1,
        |_, _| json!({"data": [{"id": "claude-a", "display_name": "Claude A"}, {"id": "gpt-b"}]}),
    );
    let document = json!({"providers": {"proxy": {
        "baseUrl": base, "api": "anthropic-messages", "apiKey": "k",
        "modelOverrides": {
            "claude-*": {"reasoning": true, "contextWindow": 1_000_000},
            "gpt-*": {"api": "openai-responses", "baseUrl": format!("{base}/v1"),
                "contextWindow": 400_000}}}}});
    let providers = Providers::given_logged_in(document, logins);
    assert_eq!(providers.problems(), [] as [String; 0]);
    let claude = &providers.find("proxy/claude-a").unwrap().info;
    assert_eq!(
        (claude.protocol, claude.window, claude.reasoning),
        (Protocol::Messages, Some(1_000_000), true)
    );
    let gpt = &providers.find("proxy/gpt-b").unwrap().info;
    assert_eq!(
        (gpt.protocol, gpt.window),
        (Protocol::Responses, Some(400_000))
    );
    assert!(route(&providers, "gpt-b").path.ends_with("/v1"));
    assert_eq!(
        route(&providers, "gpt-b").headers[0],
        ("authorization".into(), "Bearer k".into())
    );
    assert_eq!(
        route(&providers, "claude-a").headers[0],
        ("x-api-key".into(), "k".into())
    );
    server.join().unwrap();
}

#[test]
fn built_in_providers_are_offered_once_a_key_is_saved_or_given() {
    let scratch = ScratchDir::new(
        std::env::temp_dir().join(format!("scramjet-providers-builtin-{}", std::process::id())),
    );
    let logins = Logins {
        auth: scratch.0.join("auth.json"),
        lists: scratch.0.join("logins"),
    };
    let none = json!({"providers": {}});
    let providers = Providers::given_logged_in(none.clone(), logins.clone());
    let nowhere = [
        ("anthropic".to_owned(), KeyFrom::Nowhere),
        ("google".to_owned(), KeyFrom::Nowhere),
        ("openai".to_owned(), KeyFrom::Nowhere),
        ("openrouter".to_owned(), KeyFrom::Nowhere),
    ];
    assert_eq!(providers.keyed(), nowhere);
    assert!(providers.models().is_empty() && providers.listings().is_empty());
    assert_eq!(providers.problems(), [] as [String; 0]);
    assert_eq!(
        providers.origins("anthropic"),
        ["https://api.anthropic.com:443"]
    );
    assert_eq!(
        providers.origins("openrouter"),
        ["https://openrouter.ai:443"]
    );
    // A file naming one replaces it.
    let file = json!({"providers": {"anthropic": {"baseUrl": "http://127.0.0.1:9",
        "api": "anthropic-messages", "models": [{"id": "own"}]}}});
    let replaced = Providers::given_logged_in(file, logins.clone());
    let keyed: Vec<&str> = replaced.keyed().iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(keyed, ["anthropic", "google", "openai", "openrouter"]);
    assert_eq!(replaced.origins("anthropic"), ["http://127.0.0.1:9"]);
    let references: Vec<String> = replaced.models().iter().map(Model::reference).collect();
    assert_eq!(references, ["anthropic/own"]);
    // Their servers' lists, as read before: nothing is asked of them here.
    let listed = |name: &str, url: &str, data: Value| {
        let list = json!({"url": url, "fetched": super::super::login::now_ms(), "data": data});
        std::fs::create_dir_all(scratch.0.join("models")).unwrap();
        let file = scratch.0.join("models").join(format!("{name}.json"));
        std::fs::write(file, list.to_string()).unwrap();
    };
    let claude = json!([{"id": "claude-a", "display_name": "Claude A",
        "max_input_tokens": 1_000_000}]);
    listed("anthropic", "https://api.anthropic.com/v1/models", claude);
    let routed = json!([{"id": "x/y", "supported_parameters": ["tools"]},
        {"id": "x/chat", "supported_parameters": ["temperature"]}]);
    listed("openrouter", "https://openrouter.ai/api/v1/models", routed);
    let anthropic = providers.origins("anthropic").to_vec();
    super::super::login::save_key(&logins.auth, "anthropic", "sk-ant", &anthropic).unwrap();
    let providers = Providers::given_logged_in(none.clone(), logins.clone());
    assert_eq!(providers.problems(), [] as [String; 0]);
    assert_eq!(
        providers.keyed()[0],
        ("anthropic".to_owned(), KeyFrom::Saved)
    );
    let claude = providers.find("anthropic/claude-a").unwrap();
    assert_eq!(
        (claude.name.as_deref(), claude.info.window),
        (Some("Claude A"), Some(1_000_000))
    );
    assert_eq!(claude.info.protocol, Protocol::Messages);
    let route = route(&providers, "anthropic/claude-a");
    assert_eq!(
        (route.host.as_str(), route.tls),
        ("api.anthropic.com", true)
    );
    assert_eq!(route.headers, [("x-api-key".into(), "sk-ant".into())]);
    assert_eq!(
        providers.source("anthropic/claude-a"),
        Some("Anthropic (/login)")
    );
    assert!(providers.find("openrouter/x/y").is_none());
    // --api-key offers one for the run.
    let mut given = Providers::given_logged_in(none.clone(), logins.clone());
    given.give_key("openrouter", "sk-or");
    assert_eq!(given.keyed()[3], ("openrouter".to_owned(), KeyFrom::Given));
    let routed = given.find("openrouter/x/y").unwrap();
    assert_eq!(routed.info.protocol, Protocol::Completions);
    assert!(given.find("openrouter/x/chat").is_none());
    // OpenAI's list names its models only, embedders among them: models.dev's catalog
    // describes them, and those it names that the catalog describes as taking tools are
    // offered, newest first.
    let named = json!([{"id": "gpt-old", "object": "model", "owned_by": "system"},
        {"id": "text-embedding-9"}, {"id": "gpt-new"}, {"id": "gpt-undescribed"},
        {"id": "gpt-retired"}]);
    listed("openai", "https://api.openai.com/v1/models", named);
    let catalog = json!({
        "other": {"npm": "@ai-sdk/openai-compatible", "api": "http://127.0.0.1:9",
            "models": {"gpt-old": {"tool_call": true}}},
        "openai": {"npm": "@ai-sdk/openai", "env": ["OPENAI_API_KEY"], "models": {
            "gpt-old": {"id": "gpt-old", "tool_call": true, "release_date": "2026-01-01",
                "limit": {"context": 400_000, "output": 128_000}},
            "gpt-new": {"id": "gpt-new", "name": "GPT New", "tool_call": true,
                "reasoning": true, "release_date": "2026-11-01",
                "limit": {"context": 1_050_000, "input": 922_000, "output": 128_000},
                "reasoning_options": [{"type": "effort", "values": ["low", "high"]}],
                "cost": {"input": 2.5, "output": 15}},
            "text-embedding-9": {"tool_call": false},
            "gpt-retired": {"tool_call": true, "status": "deprecated"},
            "gpt-unnamed": {"tool_call": true},
            "gpt-elsewhere": {"tool_call": true,
                "provider": {"npm": "@ai-sdk/openai", "api": "https://example.com/v1"}}}},
        "google": {"npm": "@ai-sdk/google", "env": ["GEMINI_API_KEY"], "models": {
            "gemini-new": {"id": "gemini-new", "name": "Gemini New", "tool_call": true,
                "reasoning": true, "release_date": "2026-11-18",
                "limit": {"context": 1_048_576, "output": 65_536},
                "reasoning_options": [{"type": "effort",
                    "values": ["minimal", "low", "medium", "high"]}]},
            "gemini-old": {"id": "gemini-old", "tool_call": true,
                "release_date": "2026-02-19"},
            "gemini-embedding-2": {"id": "gemini-embedding-2", "tool_call": false}}}});
    let models_dev = Catalog::new(MODELS_DEV, Some(&logins));
    models_dev.save(&catalog.to_string(), None).unwrap();
    let mut given = Providers::given_logged_in(none.clone(), logins.clone());
    given.give_key("openai", "sk-oa");
    assert_eq!(given.problems(), [] as [String; 0]);
    let openai: Vec<String> = (given.models().iter())
        .filter(|model| model.provider == "openai")
        .map(Model::reference)
        .collect();
    assert_eq!(openai, ["openai/gpt-new", "openai/gpt-old"]);
    let new = given.find("openai/gpt-new").unwrap();
    assert_eq!(
        (new.name.as_deref(), new.info.protocol, new.info.window),
        (Some("GPT New"), Protocol::Responses, Some(1_050_000))
    );
    let to = super::tests::route(&given, "openai/gpt-new");
    assert_eq!((to.host.as_str(), to.tls), ("api.openai.com", true));
    assert!(to.path.ends_with("/v1"), "{}", to.path);
    assert_eq!(
        to.headers,
        [("authorization".into(), "Bearer sk-oa".into())]
    );
    let listing = (given.listings().iter())
        .find(|listing| listing.provider() == "openai")
        .unwrap();
    let kept: Vec<Value> = listing.models().iter().map(|m| m["id"].clone()).collect();
    assert_eq!(kept, ["gpt-new", "gpt-old"]);
    // Gemini's list, at its OpenAI-compatible route, names its models as `models/{id}`;
    // models.dev describes them under a protocol not spoken here, so the route's is taken.
    let named = json!([{"id": "models/gemini-old", "object": "model", "owned_by": "google"},
        {"id": "models/gemini-embedding-2"}, {"id": "models/gemini-new"},
        {"id": "models/imagen-9"}]);
    let url = "https://generativelanguage.googleapis.com/v1beta/openai/models";
    listed("google", url, named);
    let mut gemini = Providers::given_logged_in(none.clone(), logins.clone());
    gemini.give_key("google", "AIza-g");
    assert_eq!(gemini.problems(), [] as [String; 0]);
    let google: Vec<String> = (gemini.models().iter())
        .filter(|model| model.provider == "google")
        .map(Model::reference)
        .collect();
    assert_eq!(google, ["google/gemini-new", "google/gemini-old"]);
    let new = gemini.find("google/gemini-new").unwrap();
    assert_eq!(
        (new.name.as_deref(), new.info.protocol, new.info.window),
        (Some("Gemini New"), Protocol::Completions, Some(1_048_576))
    );
    let to = super::tests::route(&gemini, "google/gemini-new");
    assert_eq!(to.host, "generativelanguage.googleapis.com");
    assert!(to.path.ends_with("/v1beta/openai"), "{}", to.path);
    assert_eq!(
        to.headers,
        [("authorization".into(), "Bearer AIza-g".into())]
    );
    // Without the catalog's copy, nothing is offered, and why is said.
    models_dev.forget();
    assert!(listing.models().is_empty());
    let problem = listing.offers(&[json!({"id": "gpt-new"})]).unwrap_err();
    assert_eq!(
        problem,
        "the model catalog at https://models.dev/api.json, which describes them, is not read"
    );
    // A key saved reads the list again, though a built-in without one had no listing.
    assert!(logins.provided("openai").exists());
    Providers::given_logged_in(none.clone(), logins.clone()).forget_list("openai");
    assert!(!logins.provided("openai").exists());
    // A key saved for another server is not sent to the provider's.
    let local = ["http://127.0.0.1:9".to_owned()];
    super::super::login::save_key(&logins.auth, "anthropic", "sk-local", &local).unwrap();
    let moved = Providers::given_logged_in(none, logins);
    assert!(moved.models().is_empty());
    let problems = moved.problems().join("\n");
    assert!(
        problems.contains("is for http://127.0.0.1:9, not https://api.anthropic.com:443"),
        "{problems}"
    );
}

#[test]
fn a_provider_that_lists_no_models_offers_those_its_server_lists() {
    let scratch = ScratchDir::new(
        std::env::temp_dir().join(format!("scramjet-providers-listed-{}", std::process::id())),
    );
    let logins = Logins {
        auth: scratch.0.join("auth.json"),
        lists: scratch.0.join("logins"),
    };
    let page = |ids: &[&str], more: bool| {
        let models = ids.iter().map(
            |id| json!({"id": id, "display_name": id.to_uppercase(), "max_input_tokens": 200_000}),
        );
        json!({"data": models.collect::<Vec<_>>(), "has_more": more, "last_id": ids.last()})
    };
    let (base, server) = serve_json(3, move |head, _| {
        match head.split(' ').nth(1).unwrap_or_default() {
            "/v1/models" => json!({"object": "list", "data": [
                {"id": "gpt-6", "object": "model", "owned_by": "openai"},
                {"id": "embedder", "supported_parameters": ["dimensions"]},
            ]}),
            "/anthropic/v1/models?limit=1000" => page(&["claude-a"], true),
            "/anthropic/v1/models?limit=1000&after_id=claude-a" => page(&["claude-b"], false),
            _ => json!({}),
        }
    });
    let document = |openai: &str| {
        json!({"providers": {
            "openai": {"baseUrl": openai, "api": "openai-responses", "apiKey": "sk-test",
                "modelOverrides": {"gpt-6": {"reasoning": true, "contextWindow": 400_000}}},
            "anthropic": {"baseUrl": format!("{base}/anthropic"), "api": "anthropic-messages",
                "apiKey": "ant-test"},
        }})
    };
    let listed = document(&format!("{base}/v1"));
    let providers = Providers::given_logged_in(listed.clone(), logins.clone());
    assert_eq!(providers.problems(), [] as [String; 0]);
    let references = |providers: &Providers| -> Vec<String> {
        providers.models().iter().map(Model::reference).collect()
    };
    // The test's document has its keys sorted.
    let offered = ["anthropic/claude-a", "anthropic/claude-b", "openai/gpt-6"];
    assert_eq!(references(&providers), offered);
    let gpt = &providers.find("openai/gpt-6").unwrap().info;
    assert_eq!((gpt.reasoning, gpt.window), (true, Some(400_000)));
    let headers = &route(&providers, "gpt-6").headers;
    assert_eq!(
        headers[0],
        ("authorization".into(), "Bearer sk-test".into())
    );
    let claude = providers.find("claude-a").unwrap();
    assert_eq!(
        (claude.name.as_deref(), claude.info.window),
        (Some("CLAUDE-A"), Some(200_000))
    );
    assert_eq!(claude.info.protocol, Protocol::Messages);
    let counts: Vec<_> = providers.listings().iter().map(Listing::offered).collect();
    assert_eq!(counts, [Ok(2), Ok(1)]);
    // Each with its requests' key; Anthropic's in pages.
    let requests = server.join().unwrap();
    let heads: Vec<String> = requests
        .iter()
        .map(|(head, _)| head.to_lowercase())
        .collect();
    assert!(heads[1].contains("after_id=claude-a"));
    assert!(heads[1].contains("x-api-key: ant-test\r\n"));
    assert!(heads[1].contains("anthropic-version: 2023-06-01\r\n"));
    assert!(
        heads[2].starts_with("get /v1/models http/1.1\r\n"),
        "{}",
        heads[2]
    );
    assert!(heads[2].contains("authorization: bearer sk-test\r\n"));
    assert!(heads[2].contains("accept: application/json\r\n"));
    // Saved, the lists are not asked for again, though the server is gone.
    assert!(logins.provided("openai").exists());
    let again = Providers::given_logged_in(listed, logins.clone());
    assert_eq!(
        (references(&again), again.problems()),
        (offered.map(str::to_owned).to_vec(), &[] as &[String])
    );
    // A list read from another URL is not its: it is asked for, and what failed is said, but
    // not asked again until it is forgotten.
    let (other, server) = serve_json(2, |_, _| json!({"error": "no"}));
    let mut moved = Providers::given_logged_in(document(&other), logins.clone());
    let failed = "models: provider openai: lists no models, and asking its server for them \
                      failed: openai's model list has no data";
    assert_eq!(moved.problems(), [failed]);
    moved.reload();
    assert_eq!(moved.problems(), [failed]);
    moved.forget_list("openai");
    moved.reload();
    assert_eq!(moved.problems(), [failed]);
    assert_eq!(server.join().unwrap().len(), 2);
    // A key saved, or logged out of, has what its provider lists asked for again.
    let saved = logins.provided("anthropic");
    assert!(saved.exists());
    let origins = moved.origins("anthropic");
    super::super::login::save_key(&logins.auth, "anthropic", "k", origins).unwrap();
    super::super::login::logout(&logins, "anthropic").unwrap();
    assert!(!saved.exists());
}

#[test]
fn a_catalog_adds_its_providers_and_its_copy_saved_stays_while_its_server_is_down() {
    use std::io::{BufRead, BufReader, Write};
    let scratch = ScratchDir::new(
        std::env::temp_dir().join(format!("scramjet-providers-catalog-{}", std::process::id())),
    );
    let logins = Logins {
        auth: scratch.0.join("auth.json"),
        lists: scratch.0.join("logins"),
    };
    let file = scratch.0.join("models.json");
    let named = json!({"providers": {"named": {"baseUrl": "http://127.0.0.1:9",
        "api": "openai-completions", "models": [{"id": "own"}]}}});
    std::fs::write(&file, named.to_string()).unwrap();
    // In its order, not the keys' sorted one.
    let catalog = r#"{"proxy": {"npm": "@ai-sdk/openai", "api": "http://127.0.0.1:9/v1",
            "models": {"z": {"id": "z", "tool_call": true, "limit": {"context": 400000}},
                "a": {"id": "a", "tool_call": true}}},
            "named": {"npm": "@ai-sdk/openai", "api": "http://127.0.0.1:9/v1",
                "models": {"m": {"id": "m", "tool_call": true}}}}"#;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!(
        "http://{}/api/model-catalog",
        listener.local_addr().unwrap()
    );
    let server = std::thread::spawn(move || {
        let mut heads = Vec::new();
        for answer in [
            format!(
                "HTTP/1.1 200 OK\r\netag: \"v1\"\r\nconnection: close\r\n\
                     content-length: {}\r\n\r\n{catalog}",
                catalog.len()
            ),
            "HTTP/1.1 304 Not Modified\r\netag: \"v1\"\r\nconnection: close\r\n\r\n".to_owned(),
        ] {
            let (connection, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(connection);
            let mut head = String::new();
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
                head.push_str(&line.to_lowercase());
            }
            reader.get_mut().write_all(answer.as_bytes()).unwrap();
            heads.push(head);
        }
        heads
    });
    let sources = || Sources {
        files: vec![file.clone()],
        catalogs: vec![url.clone()],
    };
    let references = |providers: &Providers| -> Vec<String> {
        providers.models().iter().map(Model::reference).collect()
    };
    let providers = Providers::read(sources(), Some(logins.clone()));
    let offered = ["named/own", "proxy/z", "proxy/a"];
    assert_eq!(references(&providers), offered);
    assert_eq!(
        providers.find("proxy/z").unwrap().info.window,
        Some(400_000)
    );
    assert_eq!(providers.problems(), [] as [String; 0]);
    let catalogs = providers.catalogs();
    assert_eq!(catalogs[0].shadowed(), ["named"]);
    assert_eq!(catalogs[0].offered(), Ok(2));
    // Read again by its ETag: unchanged, the copy saved stays.
    catalogs[0].relist().unwrap();
    let heads = server.join().unwrap();
    assert!(heads[0].starts_with("get /api/model-catalog http/1.1\r\n"));
    assert!(!heads[0].contains("if-none-match"));
    assert!(
        heads[1].contains("if-none-match: \"v1\"\r\n"),
        "{}",
        heads[1]
    );
    assert!(catalogs[0].age().unwrap() < Duration::from_secs(60));
    // Its server gone, its models stay offered.
    let again = Providers::read(sources(), Some(logins.clone()));
    assert_eq!(references(&again), offered);
    assert_eq!(again.catalogs()[0].offered(), Ok(2));
    // One never read is not offered, and why is said once. The freed port may be another
    // test's by now, so what failed is checked on the closed port 9.
    catalogs[0].forget();
    let mut gone = Providers::read(sources(), Some(logins.clone()));
    assert_eq!(references(&gone), ["named/own"]);
    let problems = gone.problems().to_vec();
    assert!(
        problems[0].starts_with(&format!("model catalog {url}: ")),
        "{problems:?}"
    );
    assert!(!problems[0].contains("(provider"), "{problems:?}");
    gone.reload();
    assert_eq!(gone.problems().len(), 1);
    assert!(gone.catalogs()[0].offered().is_err());
    let closed = "http://127.0.0.1:9/api/model-catalog";
    let refused = Providers::read(
        Sources {
            files: Vec::new(),
            catalogs: vec![closed.into()],
        },
        Some(logins),
    );
    assert_eq!(refused.problems().len(), 1, "{:?}", refused.problems());
    assert!(
        refused.problems()[0].starts_with(&format!(
            "model catalog {closed}: cannot connect to 127.0.0.1:9"
        )),
        "{:?}",
        refused.problems()
    );
    let bad = Providers::read(
        Sources {
            files: Vec::new(),
            catalogs: vec!["ftp://x".into()],
        },
        None,
    );
    assert_eq!(bad.problems().len(), 1);
}

#[test]
fn a_key_login_saved_is_sent_in_place_of_the_entrys() {
    let scratch = ScratchDir::new(
        std::env::temp_dir().join(format!("scramjet-providers-keys-{}", std::process::id())),
    );
    let logins = Logins {
        auth: scratch.0.join("auth.json"),
        lists: scratch.0.join("logins"),
    };
    // SAFETY: no other test reads this variable.
    unsafe { std::env::set_var("SCRAMJET_RS_PROVIDERS_KEYED_TEST", "from-variable") };
    let entry = |key: Option<&str>, api: &str| {
        let mut entry = json!({"baseUrl": "http://127.0.0.1:9", "api": api,
            "models": [{"id": format!("m-{api}")}]});
        if let Some(key) = key {
            entry["apiKey"] = key.into();
        }
        entry
    };
    let document = json!({"providers": {
        "openrouter": entry(None, "openai-completions"),
        "anthropic": entry(Some("literal"), "anthropic-messages"),
        "named": entry(Some("SCRAMJET_RS_PROVIDERS_KEYED_TEST"), "openai-responses"),
        "github-copilot": entry(None, "openai-responses"),
    }});
    let headers = |providers: &Providers, model: &str| route(providers, model).headers;
    let pair = |name: &str, value: &str| (name.to_owned(), value.to_owned());
    let providers = Providers::given_logged_in(document.clone(), logins.clone());
    assert_eq!(
        providers.keyed(),
        [
            ("anthropic".to_owned(), KeyFrom::Entry),
            (
                "named".to_owned(),
                KeyFrom::Variable("SCRAMJET_RS_PROVIDERS_KEYED_TEST".to_owned())
            ),
            ("openrouter".to_owned(), KeyFrom::Nowhere),
            ("google".to_owned(), KeyFrom::Nowhere),
            ("openai".to_owned(), KeyFrom::Nowhere),
        ]
    );
    assert!(headers(&providers, "openrouter/m-openai-completions").is_empty());
    assert_eq!(
        headers(&providers, "anthropic/m-anthropic-messages"),
        [pair("x-api-key", "literal")]
    );
    assert_eq!(providers.origins("openrouter"), ["http://127.0.0.1:9"]);
    let login = |name: &str, key: &str| {
        let origins = providers.origins(name);
        super::super::login::save_key(&logins.auth, name, key, origins).unwrap()
    };
    login("openrouter", "sk-or");
    login("anthropic", "sk-ant");
    // A saved key that names a variable is read from it, as the entry's is.
    login("named", "SCRAMJET_RS_PROVIDERS_KEYED_TEST");
    let providers = Providers::given_logged_in(document.clone(), logins.clone());
    let saved: Vec<KeyFrom> = providers
        .keyed()
        .iter()
        .map(|(_, from)| from.clone())
        .collect();
    let nowhere = KeyFrom::Nowhere;
    assert_eq!(
        saved,
        [
            KeyFrom::Saved,
            KeyFrom::Saved,
            KeyFrom::Saved,
            nowhere.clone(),
            nowhere
        ]
    );
    assert_eq!(
        headers(&providers, "openrouter/m-openai-completions"),
        [pair("authorization", "Bearer sk-or")]
    );
    assert_eq!(
        headers(&providers, "anthropic/m-anthropic-messages"),
        [pair("x-api-key", "sk-ant")]
    );
    assert_eq!(
        headers(&providers, "named/m-openai-responses"),
        [pair("authorization", "Bearer from-variable")]
    );
    // A provider `/login` logs in to keeps its login: this machine may take its token.
    let copilot = route(&providers, "github-copilot/m-openai-responses");
    assert!(copilot.headers.is_empty() && copilot.login.is_some());
    assert_eq!(providers.problems(), [] as [String; 0]);
    // `--api-key`'s goes, as it is, to its provider alone, and stays when read again.
    let mut given = providers.clone();
    given.give_key("named", "SCRAMJET_RS_PROVIDERS_KEYED_TEST");
    let mut again = Providers::given_logged_in(document.clone(), logins.clone());
    again.keep_given_key(&given);
    for providers in [&given, &again] {
        assert_eq!(
            headers(providers, "named/m-openai-responses"),
            [pair(
                "authorization",
                "Bearer SCRAMJET_RS_PROVIDERS_KEYED_TEST"
            )]
        );
        assert_eq!(
            headers(providers, "anthropic/m-anthropic-messages"),
            [pair("x-api-key", "sk-ant")]
        );
        let from = providers.keyed().iter().map(|(_, from)| from.clone());
        let from: Vec<KeyFrom> = from.collect();
        let nowhere = KeyFrom::Nowhere;
        assert_eq!(
            from,
            [
                KeyFrom::Saved,
                KeyFrom::Given,
                KeyFrom::Saved,
                nowhere.clone(),
                nowhere
            ]
        );
    }
    // A saved key goes only to the servers it was saved for; one saved before keys named
    // them goes nowhere until saved again.
    let mut moved = document.clone();
    moved["providers"]["openrouter"]["baseUrl"] = "http://127.0.0.1:10".into();
    moved["providers"]["openrouter"]["models"][0]["baseUrl"] = "http://127.0.0.1:9/v2".into();
    let models = moved["providers"]["openrouter"]["models"]
        .as_array_mut()
        .unwrap();
    models.push(json!({"id": "elsewhere"}));
    let old = json!({"type": "api_key", "key": "sk-ant"});
    super::super::login::save(&logins.auth, "anthropic", old).unwrap();
    let providers = Providers::given_logged_in(moved, logins.clone());
    assert_eq!(
        headers(&providers, "openrouter/m-openai-completions"),
        [pair("authorization", "Bearer sk-or")]
    );
    assert!(providers.find("openrouter/elsewhere").is_none());
    let problems = providers.problems();
    assert_eq!(
        [&problems[0], &problems[1]],
        [
            "models: provider anthropic: model m-anthropic-messages: the API key /login saved \
                 for anthropic names no server, as keys saved before 0.98.0 do; /login again to \
                 send it to http://127.0.0.1:9",
            "models: provider openrouter: model elsewhere: the API key /login saved for \
                 openrouter is for http://127.0.0.1:9, not http://127.0.0.1:10; /login again to \
                 send it to http://127.0.0.1:10"
        ]
    );
    assert_eq!(problems.len(), 2);
    // A later file's entry of the same name cannot take the key elsewhere, and /login
    // would not change that; an entry's modelOverrides name its servers too.
    let (first, later) = (scratch.0.join("first.json"), scratch.0.join("later.json"));
    std::fs::write(&first, document.to_string()).unwrap();
    let other = json!({"providers": {"openrouter": {"baseUrl": "http://127.0.0.1:11",
        "api": "openai-completions", "models": [{"id": "other"}]}}});
    std::fs::write(&later, other.to_string()).unwrap();
    let providers = Providers::read(vec![first, later], Some(logins.clone()));
    assert!(providers.find("openrouter/m-openai-completions").is_some());
    assert!(providers.find("openrouter/other").is_none());
    assert_eq!(providers.origins("openrouter"), ["http://127.0.0.1:9"]);
    assert!(
        (providers.problems().iter()).any(|problem| problem.ends_with(
            "model other: the API key /login saved for openrouter is for http://127.0.0.1:9, \
                 not http://127.0.0.1:11; /login saves it only for the servers the first entry \
                 naming openrouter gives, and http://127.0.0.1:11 is not one"
        )),
        "{:?}",
        providers.problems()
    );
    let overridden = json!({"baseUrl": "https://a.example",
        "modelOverrides": {"m": {"baseUrl": "https://b.example:8443/v1"}}});
    assert_eq!(
        origins(&overridden),
        ["https://a.example:443", "https://b.example:8443"]
    );
}

#[test]
#[cfg_attr(windows, ignore = "runs `sh` scripts as programs")]
fn credential_files_come_from_files_and_stay_while_one_has_problems() {
    let scratch = ScratchDir::new(std::env::temp_dir().join(format!(
        "scramjet-rs-providers-credentials-{}",
        std::process::id()
    )));
    let file = scratch.0.join("models.json");
    let write = |text: &str| std::fs::write(&file, text).unwrap();
    let program = scratch.0.join("list");
    let listed = r#"{"version": 1, "credentialFiles": ["/from/program"]}"#;
    crate::agent::tests::script(&program, &format!("echo '{listed}'"));
    write(
        r#"{"credentialFiles": ["~/.config/x", "~", " keys ", "/abs/token"],
                "providersCommand": ["./list"]}"#,
    );
    let mut providers = Providers::read(vec![file.clone()], None);
    let home = std::env::home_dir().unwrap();
    let mut named = vec![
        home.join(".config/x"),
        home.clone(),
        scratch.0.join("keys"),
        PathBuf::from("/abs/token"),
    ];
    named.sort();
    assert_eq!(providers.problems(), [] as [String; 0]);
    assert_eq!(providers.credential_files(), named);

    // A file that cannot be read, or names them wrongly, may name them again once fixed.
    write("{");
    providers.reload();
    assert_eq!(providers.problems().len(), 1);
    assert_eq!(providers.credential_files(), named);
    for wrong in [r#""keys""#, r#"["keys", 1]"#, r#"[" "]"#] {
        write(&format!(r#"{{"credentialFiles": {wrong}}}"#));
        providers.reload();
        let problem = format!(
            "{}: credentialFiles must be a list of files and directories",
            file.display()
        );
        assert_eq!(providers.problems(), [problem]);
        assert_eq!(providers.credential_files(), named);
    }
    write(r#"{"credentialFiles": ["keys"]}"#);
    providers.reload();
    assert_eq!(providers.credential_files(), [scratch.0.join("keys")]);
}

#[test]
fn providers_keep_the_order_written() {
    let scratch = ScratchDir::new(std::env::temp_dir().join(format!(
        "scramjet-rs-providers-order-{}",
        std::process::id()
    )));
    let file = scratch.0.join("models.json");
    let provider = |id: &str| {
        format!(
            r#"{{"baseUrl": "http://h", "api": "openai-responses", "models": [{{"id": "{id}"}}]}}"#
        )
    };
    let text = format!(
        r#"{{"providers": {{"zeta": {}, "alpha": {}}}}}"#,
        provider("z"),
        provider("a")
    );
    std::fs::write(&file, text).unwrap();
    let providers = Providers::read(vec![file], None);
    let ids: Vec<&str> = providers.models().iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["z", "a"]);
}

#[test]
fn only_http_and_https_urls_with_a_host_are_taken() {
    let parsed =
        |url: &str| base_url(url).map(|url| (url.tls, url.host, url.port, url.authority, url.path));
    assert_eq!(
        parsed("HTTP://h:8/a/b/"),
        Ok((false, "h".into(), 8, "h:8".into(), "/a/b".into()))
    );
    assert_eq!(
        parsed("https://api.example.com/v1"),
        Ok((
            true,
            "api.example.com".into(),
            443,
            "api.example.com".into(),
            "/v1".into()
        ))
    );
    assert_eq!(
        parsed("HTTPS://[::1]:8443"),
        Ok((true, "::1".into(), 8443, "[::1]:8443".into(), "".into()))
    );
    for url in [
        "http://",
        "http://:80",
        "http://u:p@h",
        "http://h?q",
        "http://h:x",
        "https://",
        "https://u@h/v1",
        "ftp://h",
        "h:80",
    ] {
        assert!(parsed(url).is_err(), "{url}");
    }
}

#[test]
fn files_declare_logins_that_every_files_providers_take() {
    let scratch = ScratchDir::new(
        std::env::temp_dir().join(format!("scramjet-rs-declared-{}", std::process::id())),
    );
    let package = scratch.0.join("package");
    std::fs::create_dir_all(&package).unwrap();
    let logins = Logins {
        auth: scratch.0.join("auth.json"),
        lists: scratch.0.join("logins"),
    };
    let write = |path: &Path, document: Value| std::fs::write(path, document.to_string());
    let own = scratch.0.join("models.json");
    // The user's file names the provider before the package declares its login.
    let fixed = json!({"baseUrl": "http://127.0.0.1:9/v1", "api": "openai-responses",
        "models": [{"id": "fixed"}]});
    write(&own, json!({"providers": {"acme": fixed}})).unwrap();
    let declared = package.join("models.json");
    write(
        &declared,
        json!({"logins": {
            "acme": {"command": ["bin/login", "--direct"]},
            "github-copilot": {"command": ["bin/login"]},
            "nameless": {"name": 3, "command": ["bin/login"]},
            "bare": {},
            "wordy": {"command": ["bin/login", 2]},
            "other": {"name": "Other Co", "command": ["other-login"]},
        }}),
    )
    .unwrap();
    let again = scratch.0.join("again.json");
    write(
        &again,
        json!({"logins": {"acme": {"command": ["elsewhere"]}}}),
    )
    .unwrap();
    super::super::login::save(&logins.auth, "other", json!({"type": "oauth"})).unwrap();
    let listed = scratch.0.join("listed.json");
    write(&listed, json!({"logins": [{"acme": {}}]})).unwrap();
    let files = vec![own, declared.clone(), again.clone(), listed.clone()];
    let providers = Providers::read(files, Some(logins.clone()));
    let programs = providers.login_programs();
    let shown: Vec<(&str, &str)> = (programs.iter())
        .map(|program| (program.provider.as_str(), program.name.as_str()))
        .collect();
    assert_eq!(shown, [("acme", "acme"), ("other", "Other Co")]);
    let (declared, again, listed) = (declared.display(), again.display(), listed.display());
    assert_eq!(
        providers.problems(),
        // In the order written, which json! sorts.
        [
            format!(
                "{declared}: login bare: command must be a program and its arguments, as a \
                     list of strings"
            ),
            format!("{declared}: login github-copilot: is logged in to already; not offered here"),
            format!("{declared}: login nameless: name must be a text"),
            format!(
                "{declared}: login wordy: command must be a program and its arguments, as a \
                     list of strings"
            ),
            format!("{again}: login acme: is logged in to already; not offered here"),
            format!("{listed}: logins must be an object"),
            "other (/login): no models were read for the login yet; they are asked for \
                 again in the full screen, or /login again"
                .to_owned(),
        ]
    );
    let fixed = route(&providers, "acme/fixed");
    let login = fixed.login.unwrap();
    assert_eq!(
        (login.provider.as_str(), &login.file),
        ("acme", &logins.auth)
    );
    assert_eq!(login.program.as_ref(), Some(&programs[0]));
    // A login, it takes no key.
    assert!(!providers.keyed().iter().any(|(name, _)| name == "acme"));
}
