use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

/// The binary under test: `SCRAMJET_RS_BINARY` where the build's own path does not run, as
/// on Windows from a build made in Linux (`scripts/test-windows.sh`).
fn binary() -> std::path::PathBuf {
    std::env::var_os("SCRAMJET_RS_BINARY")
        .map_or_else(|| env!("CARGO_BIN_EXE_scramjet").into(), Into::into)
}

/// `binary` to run with the user's directories in a scratch one of the tests', so that no test
/// reads or moves the user's own; a test's own `env` replaces them.
fn program(binary: &std::path::Path) -> Command {
    static HOME: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    let home = HOME.get_or_init(|| {
        let home = std::env::temp_dir().join("scramjet-cli-tests-home");
        std::fs::create_dir_all(home.join("runtime")).unwrap();
        home
    });
    let mut command = Command::new(binary);
    for (variable, directory) in [
        ("XDG_CONFIG_HOME", "config"),
        ("XDG_STATE_HOME", "state"),
        ("XDG_DATA_HOME", "data"),
        ("XDG_RUNTIME_DIR", "runtime"),
        ("CLAUDE_CONFIG_DIR", "claude"),
    ] {
        command.env(variable, home.join(directory));
    }
    command
}

/// This repository: the `CARGO_MANIFEST_DIR` the tests run with, else the build's.
fn repository() -> std::path::PathBuf {
    std::env::var_os("CARGO_MANIFEST_DIR")
        .map_or_else(|| env!("CARGO_MANIFEST_DIR").into(), Into::into)
}

#[test]
fn a_closed_stdout_ends_the_output_quietly() {
    let binary = &binary();
    for arguments in [&["--help"][..], &["--version"], &["lint", "--help"]] {
        let mut child = program(binary)
            .args(arguments)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        drop(child.stdout.take());
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{arguments:?}: {output:?}");
        assert!(output.stderr.is_empty(), "{arguments:?}: {output:?}");
    }
}

#[test]
fn help_shows_the_agents_usage_and_other_words_are_refused() {
    let binary = &binary();
    let help = |arguments: &[&str]| {
        let output = program(binary).args(arguments).output().unwrap();
        assert!(output.status.success(), "{arguments:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    for short in ["--help", "-h"] {
        let text = help(&[short]);
        assert!(text.starts_with("Usage: scramjet [OPTIONS]"), "{text}");
        assert!(text.contains("\n  --help-all "), "{text}");
        assert!(text.lines().count() < 100, "{text}");
    }
    let text = help(&["--help-all"]);
    assert!(
        text.starts_with("Usage: scramjet [--project DIR]"),
        "{text}"
    );
    assert!(text.contains("\n/compact [focus] "), "{text}");
    for (arguments, usage) in [
        (
            &["install", "--help"][..],
            "Usage: scramjet install DIR|REPO|ARCHIVE",
        ),
        (
            &["update", "-h"],
            "Usage: scramjet install DIR|REPO|ARCHIVE",
        ),
        (&["catalog", "--help"], "Usage: scramjet catalog add URL"),
    ] {
        let text = help(arguments);
        assert!(text.starts_with(usage), "{arguments:?}: {text}");
    }
    for word in ["--bogus", "-x"] {
        let output = program(binary).arg(word).output().unwrap();
        assert!(!output.status.success());
        let text = String::from_utf8(output.stderr).unwrap();
        assert!(
            text.starts_with(&format!("scramjet: unknown argument \"{word}\"")),
            "{text}"
        );
        assert!(text.contains("Usage: scramjet [OPTIONS]"), "{text}");
        assert!(text.lines().count() < 10, "{text}");
    }
    let refused = |arguments: &[&str]| {
        let output = program(binary).args(arguments).output().unwrap();
        assert!(!output.status.success());
        String::from_utf8(output.stderr).unwrap()
    };
    assert!(refused(&["-p"]).starts_with("scramjet: -p needs a message or an @FILE\n"));
    for arguments in [
        &["--mcp-config", "{}", "mcp", "login", "x"][..],
        &["-p", "--offline", "update"],
        &["--model", "m", "list"],
    ] {
        let text = refused(arguments);
        let command = arguments
            .iter()
            .find(|a| ["mcp", "update", "list"].contains(a));
        let expected = format!(
            "scramjet: {} is a command, which takes no options before it",
            command.unwrap()
        );
        assert!(text.starts_with(&expected), "{arguments:?}: {text}");
    }
    assert!(refused(&["-"]).starts_with("scramjet: the message - (read from stdin) needs -p\n"));
    assert!(refused(&["--max-turns", "3", "hi"]).starts_with("scramjet: --max-turns needs -p\n"));
    let json = refused(&["--output-format", "json", "hi"]);
    assert!(
        json.starts_with("scramjet: --output-format needs -p\n"),
        "{json}"
    );
    let other = refused(&["--output-format", "xml", "-p", "hi"]);
    assert!(
        other.starts_with("scramjet: invalid --output-format \"xml\""),
        "{other}"
    );
    let budget = refused(&["--max-budget-usd", "1", "hi"]);
    assert!(
        budget.starts_with("scramjet: --max-budget-usd needs -p\n"),
        "{budget}"
    );
    for most in ["0", "-1", "many", "inf", "NaN"] {
        let refusal = refused(&["--max-budget-usd", most, "-p", "hi"]);
        assert!(
            refusal.starts_with("scramjet: invalid --max-budget-usd"),
            "{refusal}"
        );
    }
    for most in ["0", "-1", "many"] {
        let refusal = refused(&["--max-turns", most, "-p", "hi"]);
        assert!(
            refusal.starts_with("scramjet: invalid --max-turns"),
            "{refusal}"
        );
    }
    // Before a session is started.
    let missing = refused(&["-p", "@/nonexistent/notes.md"]);
    let absolute = std::path::absolute("/nonexistent/notes.md").unwrap();
    assert_eq!(
        missing,
        format!("scramjet: file not found: {}\n", absolute.display())
    );
    for option in ["--thinking", "--effort"] {
        let output = program(binary).args([option, "hgih"]).output().unwrap();
        assert!(!output.status.success());
        assert_eq!(
            String::from_utf8(output.stderr).unwrap(),
            format!(
                "scramjet: invalid {option} \"hgih\": valid levels are off, minimal, low, \
medium, high, xhigh, max\n"
            )
        );
    }
    for version in ["--version", "-v"] {
        let output = program(binary).arg(version).output().unwrap();
        assert!(output.status.success());
        let text = String::from_utf8(output.stdout).unwrap();
        assert_eq!(text, format!("{}\n", env!("CARGO_PKG_VERSION")));
    }
}

#[test]
fn list_models_lists_the_providers_models_and_what_is_wrong_in_their_files() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-models-{}", std::process::id())));
    let list = || {
        let output = program(&binary())
            .arg("--list-models")
            .env("XDG_CONFIG_HOME", scratch.0.join("config"))
            .output()
            .unwrap();
        assert!(output.status.success());
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (text(output.stdout), text(output.stderr))
    };
    let none = ("No provider offers any model\n".to_owned(), String::new());
    assert_eq!(list(), none);
    let output = program(&binary())
        .args(["-p", "hello"])
        .env("XDG_CONFIG_HOME", scratch.0.join("config"))
        .env("XDG_STATE_HOME", scratch.0.join("state"))
        .env("SCRAMJET_OFFLINE", "1")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        format!(
            "scramjet: no provider offers any model: start scramjet and /login (a subscription, \
an API key for Anthropic, Google Gemini, OpenAI or OpenRouter, or local models), or add providers to {} (see --help)\n",
            (scratch
                .0
                .join("config")
                .join("scramjet")
                .join("models.json"))
            .display()
        )
    );
    assert!(output.stdout.is_empty());
    assert!(
        !scratch
            .0
            .join("state")
            .join("scramjet")
            .join("sessions")
            .exists()
    );
    provide(&scratch.0.join("config"), "127.0.0.1:9");
    let file = scratch
        .0
        .join("config")
        .join("scramjet")
        .join("models.json");
    let mut models: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    models["providers"]["remote"] = serde_json::json!({"baseUrl": "https://example.com/v1",
        "api": "openai-responses", "models": [{"id": "far"}]});
    models["providers"]["odd"] = serde_json::json!({"baseUrl": "ftp://example.com/v1",
        "api": "openai-responses", "models": [{"id": "elsewhere"}]});
    std::fs::write(&file, models.to_string()).unwrap();
    let (listed, warnings) = list();
    for offered in ["test", "gpt-6-luna", "remote", "far"] {
        assert!(listed.contains(offered), "{listed}");
    }
    assert!(!listed.contains("elsewhere"), "{listed}");
    let problem = format!(
        "Warning: {}: provider odd: model elsewhere: baseUrl ftp://example.com/v1: not an http:// \
or https:// URL\n",
        file.display()
    );
    assert_eq!(warnings, problem);
}

#[test]
fn model_reads_a_catalog_again_once_its_copy_is_a_minute_old() {
    use std::io::{BufRead, BufReader, Write};
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-model-catalog-{}", std::process::id())),
    );
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/api.json", listener.local_addr().unwrap());
    let catalog = |ids: &[&str]| {
        let models: serde_json::Map<String, serde_json::Value> = (ids.iter())
            .map(|id| {
                (
                    id.to_string(),
                    serde_json::json!({"id": id, "tool_call": true}),
                )
            })
            .collect();
        serde_json::json!({"proxy": {"npm": "@ai-sdk/openai", "api": "http://127.0.0.1:9/v1",
            "models": models}})
        .to_string()
    };
    let answers = [catalog(&["alpha"]), catalog(&["alpha", "beta"])];
    let server = std::thread::spawn(move || {
        let mut heads = Vec::new();
        for body in answers {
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
            let answer = format!(
                "HTTP/1.1 200 OK\r\netag: \"v{}\"\r\ncontent-length: {}\r\n\r\n{body}",
                heads.len() + 1,
                body.len()
            );
            reader.get_mut().write_all(answer.as_bytes()).unwrap();
            heads.push(head);
        }
        heads
    });
    let run = |args: &[&str], input: &str| {
        let mut child = program(&binary())
            .args(args)
            .env("XDG_CONFIG_HOME", scratch.0.join("config"))
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stderr).unwrap()
    };
    run(&["catalog", "add", &url], "");
    // Its copy just read is offered as it is.
    let listed = run(&["--no-session"], "/model\n");
    assert!(listed.contains("* proxy/alpha\n"), "{listed}");
    assert!(!listed.contains("proxy/beta"), "{listed}");
    let saved = scratch.0.join("state").join("scramjet").join("catalogs");
    let saved = std::fs::read_dir(saved)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let age_copy = || {
        let mut copy: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&saved).unwrap()).unwrap();
        copy["fetched"] = serde_json::json!(copy["fetched"].as_f64().unwrap() - 61_000.0);
        std::fs::write(&saved, copy.to_string()).unwrap();
    };
    age_copy();
    let listed = run(&["--no-session"], "/model\n");
    assert!(listed.contains("  proxy/beta\n"), "{listed}");
    let heads = server.join().unwrap();
    assert!(
        heads[1].contains("if-none-match: \"v1\"\r\n"),
        "{}",
        heads[1]
    );
    // Its server gone, its copy is offered.
    age_copy();
    let listed = run(&["--no-session"], "/model\n");
    assert!(listed.contains("  proxy/beta\n"), "{listed}");
}

#[test]
fn scramjet_1s_provider_option_and_others_are_taken_or_refused_saying_why() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-v1-{}", std::process::id())));
    let config = scratch.0.join("config");
    std::fs::create_dir_all(config.join("scramjet")).unwrap();
    // Two providers offering gpt-6-luna, at closed ports that tell them apart.
    let models = r#"{"providers": {
        "test": {"baseUrl": "http://127.0.0.1:9/v1", "api": "openai-responses",
            "models": [{"id": "gpt-6-luna"}]},
        "remote": {"baseUrl": "http://127.0.0.1:7/v1", "api": "openai-responses",
            "models": [{"id": "gpt-6-luna"}, {"id": "far"}]}}}"#;
    std::fs::write(config.join("scramjet/models.json"), models).unwrap();
    let run = |arguments: &[&str]| {
        let output = program(&binary())
            .args(["-p", "--no-session", "--retries", "0"])
            .args(arguments)
            .arg("hi")
            .env("XDG_CONFIG_HOME", &config)
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("SCRAMJET_OFFLINE", "1")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        String::from_utf8(output.stderr).unwrap()
    };
    let reached = |said: &str, port: u16, provider: &str| {
        said.contains(&format!("provider: {provider}/"))
            && said.contains(&format!("cannot connect to 127.0.0.1:{port}:"))
    };
    let said = run(&["--model", "gpt-6-luna"]);
    assert!(reached(&said, 9, "test"), "{said}");
    for given in [
        &["--provider", "remote", "--model", "gpt-6-luna"][..],
        &["--provider", "REMOTE", "--model", "remote/fa"],
        &[
            "--model",
            "gpt-6-luna",
            "--provider",
            "remote",
            "--verbose",
            "-ne",
            "-np",
        ],
        &[
            "--model",
            "far",
            "--mode",
            "text",
            "--no-extensions",
            "--no-prompt-templates",
        ],
    ] {
        let said = run(given);
        assert!(reached(&said, 7, "remote"), "{given:?}: {said}");
    }
    let said = run(&["--provider", "test"]);
    assert!(
        said.starts_with("--provider test chooses no model without --model; ignored\n"),
        "{said}"
    );
    let refused = [
        (
            &["--provider", "nowhere", "--model", "far"][..],
            "--provider \"nowhere\" is none of the providers (--list-models lists them)",
        ),
        (
            &["--provider", "test", "--model", "far"],
            "--provider \"test\" --model \"far\" names none of its models (--list-models lists them)",
        ),
        (
            &["--mode", "rpc"],
            "--mode rpc: Scramjet's RPC mode is `scramjet acp`, the Agent Client Protocol on \
             stdin and stdout (`scramjet acp --help`)",
        ),
        (
            &["--mode", "xml"],
            "invalid --mode \"xml\": valid modes are text, json and rpc",
        ),
    ];
    for (given, error) in refused {
        assert_eq!(run(given), format!("scramjet: {error}\n"), "{given:?}");
    }
    for given in [
        &["-e", "x.ts"][..],
        &["--extension", "x.ts"],
        &["--prompt-template", "p"],
        &["--model-definition", "{}"],
        &["--model-definition-env", "ROUTE"],
    ] {
        let said = run(given);
        assert!(
            said.starts_with(&format!("scramjet: {}", given[0])),
            "{said}"
        );
        assert!(said.contains(" Scramjet"), "{said}");
        assert!(!said.contains("Usage"), "{said}");
    }
}

#[test]
fn api_key_is_sent_as_given_to_the_models_provider_for_the_run() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-api-key-{}", std::process::id())));
    let config = scratch.0.join("config");
    std::fs::create_dir_all(config.join("scramjet")).unwrap();
    let (port, requests) = serve_refusals();
    let models = serde_json::json!({"providers": {
        "test": {
            "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
            "apiKey": "from-the-entry", "models": [{"id": "claude-test"}],
        },
        "other": {
            "baseUrl": "http://127.0.0.1:9", "api": "anthropic-messages",
            "models": [{"id": "claude-other"}],
        },
    }});
    std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
    let run = |arguments: &[&str]| {
        let output = program(&binary())
            .args([
                "-p",
                "--no-session",
                "--retries",
                "0",
                "--model",
                "test/claude-test",
            ])
            .args(arguments)
            .arg("hi")
            .env("XDG_CONFIG_HOME", &config)
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("SCRAMJET_OFFLINE", "1")
            .env("SCRAMJET_TEST_KEY_VARIABLE", "from-the-variable")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        let (head, _) = requests.recv_timeout(Duration::from_secs(20)).unwrap();
        let key = (head.lines())
            .find_map(|line| line.strip_prefix("x-api-key: "))
            .map(str::to_owned);
        (key, stderr)
    };
    let (key, _) = run(&[]);
    assert_eq!(key.as_deref(), Some("from-the-entry"));
    // As it is: neither a variable's name nor a command.
    for given in ["sk-given", "SCRAMJET_TEST_KEY_VARIABLE", "!true"] {
        let (key, stderr) = run(&["--api-key", given]);
        assert_eq!(key.as_deref(), Some(given), "{stderr}");
        assert!(!stderr.contains(given), "{stderr}");
    }
    // A key for the built-in provider --model names goes to no other provider's model of that
    // id; asking Anthropic for its list goes to a closed port.
    let mut models = models;
    models["providers"]["test"]["models"] = serde_json::json!([{"id": "anthropic/claude-x"}]);
    std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
    let output = program(&binary())
        .args([
            "-p",
            "--no-session",
            "--retries",
            "0",
            "--api-key",
            "sk-ant-given",
        ])
        .args(["--model", "anthropic/claude-x", "hi"])
        .env("XDG_CONFIG_HOME", &config)
        .env("XDG_STATE_HOME", scratch.0.join("state"))
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("https_proxy", "http://127.0.0.1:9")
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "scramjet: --api-key: the key is for anthropic, which --model names, but \
test/anthropic/claude-x is test's; it is not sent there\n"
    );
    assert!(requests.try_recv().is_err());
    let output = program(&binary())
        .args(["-p", "--no-session", "--api-key", "two words", "hi"])
        .env("XDG_CONFIG_HOME", &config)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = String::from_utf8(output.stderr).unwrap();
    assert_eq!(
        said,
        "scramjet: --api-key: a key is letters, digits and punctuation, without spaces\n"
    );
}

#[test]
fn list_models_lists_a_built_in_providers_models_for_the_api_key_given() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-list-key-{}", std::process::id())));
    let state = scratch.0.join("state/scramjet");
    std::fs::create_dir_all(state.join("models")).unwrap();
    std::fs::create_dir_all(state.join("catalogs")).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    // Gemini's list, as its OpenAI-compatible route names its models, and models.dev's copy.
    let named = [
        "models/gemini-new",
        "models/gemini-embedding-2",
        "models/imagen-9",
    ];
    let named: Vec<_> = (named.iter())
        .map(|id| serde_json::json!({"id": id}))
        .collect();
    let list = serde_json::json!({"fetched": now, "data": named,
        "url": "https://generativelanguage.googleapis.com/v1beta/openai/models"});
    std::fs::write(state.join("models/google.json"), list.to_string()).unwrap();
    let catalog = serde_json::json!({"google": {"npm": "@ai-sdk/google", "models": {
        "gemini-new": {"id": "gemini-new", "tool_call": true, "reasoning": true,
            "limit": {"context": 1_048_576, "output": 65_536}},
        "gemini-embedding-2": {"id": "gemini-embedding-2", "tool_call": false}}}});
    let copy = serde_json::json!({"url": "https://models.dev/api.json", "fetched": now,
        "body": catalog.to_string()});
    let name = "https%3A%2F%2Fmodels%2Edev%2Fapi%2Ejson.json";
    std::fs::write(state.join("catalogs").join(name), copy.to_string()).unwrap();
    let list = |arguments: &[&str]| {
        let output = program(&binary())
            .arg("--list-models")
            .args(arguments)
            .env("XDG_CONFIG_HOME", scratch.0.join("config"))
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("HTTPS_PROXY", "http://127.0.0.1:9")
            .env("https_proxy", "http://127.0.0.1:9")
            .env_remove("NO_PROXY")
            .env_remove("no_proxy")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        String::from_utf8(output.stdout).unwrap()
    };
    let listed = list(&["--api-key", "AIza-t", "--model", "google/gemini-new"]);
    let rows: Vec<&str> = listed.lines().skip(1).collect();
    assert_eq!(rows.len(), 1, "{listed}");
    assert!(rows[0].starts_with("google    gemini-new "), "{listed}");
    assert_eq!(list(&[]), "No provider offers any model\n");
}

/// A server answering each request with an error that is not retried, sending on each body.
fn serve_refusals() -> (u16, std::sync::mpsc::Receiver<(String, serde_json::Value)>) {
    use std::io::{BufRead, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (sent, received) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
            let (mut length, mut head) = (0, String::new());
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                head.push_str(&line);
                let line = line.trim_end().to_ascii_lowercase();
                if line.is_empty() {
                    break;
                }
                if let Some(value) = line.strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let _ = sent.send((head, serde_json::from_slice(&body).unwrap()));
            let refusal =
                r#"{"type":"error","error":{"type":"invalid_request_error","message":"no"}}"#;
            let reply = format!(
                "HTTP/1.1 400 Bad Request\r\ncontent-type: application/json\r\n\
content-length: {}\r\nconnection: close\r\n\r\n{refusal}",
                refusal.len()
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    (port, received)
}

#[test]
fn cache_retention_marks_requests_as_scramjet_1s() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-retention-{}", std::process::id())),
    );
    let config = scratch.0.join("config");
    std::fs::create_dir_all(config.join("scramjet")).unwrap();
    let (port, bodies) = serve_refusals();
    let models = serde_json::json!({"providers": {"test": {
        "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
        "models": [{"id": "claude-test"}],
    }}});
    std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
    let run = |arguments: &[&str], variables: &[(&str, &str)]| {
        let output = program(&binary())
            .args(["-p", "--no-session", "--retries", "0"])
            .args(arguments)
            .arg("hi")
            .env("XDG_CONFIG_HOME", &config)
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("SCRAMJET_OFFLINE", "1")
            .env_remove("SCRAMJET_CACHE_RETENTION")
            .env_remove("PI_CACHE_RETENTION")
            .envs(variables.iter().copied())
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        let (_, body) = bodies.recv_timeout(Duration::from_secs(20)).unwrap();
        // The system prompt's marker and the last message's, whose last block is the prompt's.
        let last = body["messages"].as_array().unwrap().last().unwrap()["content"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()
            .clone();
        let marked = (
            body["system"][0].get("cache_control").cloned(),
            last.get("cache_control").cloned(),
        );
        (marked, stderr)
    };
    let long = serde_json::json!({"type": "ephemeral", "ttl": "1h"});
    let short = serde_json::json!({"type": "ephemeral"});
    let both = |control: &serde_json::Value| (Some(control.clone()), Some(control.clone()));
    for (arguments, variables, marked) in [
        (&[][..], &[][..], both(&long)),
        (&["--cache-retention", "short"], &[], both(&short)),
        (&[], &[("SCRAMJET_CACHE_RETENTION", "short")], both(&short)),
        (&[], &[("PI_CACHE_RETENTION", "none")], (None, None)),
        (
            &[],
            &[
                ("SCRAMJET_CACHE_RETENTION", "none"),
                ("PI_CACHE_RETENTION", "short"),
            ],
            (None, None),
        ),
        (
            &["--cache-retention", "long"],
            &[("SCRAMJET_CACHE_RETENTION", "none")],
            both(&long),
        ),
    ] {
        let (given, stderr) = run(arguments, variables);
        assert_eq!(given, marked, "{arguments:?} {variables:?}: {stderr}");
    }
    let (given, stderr) = run(&[], &[("SCRAMJET_CACHE_RETENTION", "forever")]);
    assert_eq!(given, both(&long));
    assert!(
        stderr.starts_with(
            "SCRAMJET_CACHE_RETENTION \"forever\" is not none, short or long; long is used\n"
        ),
        "{stderr}"
    );
    for refused in ["none", "medium"] {
        let output = program(&binary())
            .args(["--cache-retention", refused])
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8(output.stderr).unwrap(),
            format!(
                "scramjet: invalid --cache-retention \"{refused}\": valid values are short and long\n"
            )
        );
    }
}

#[test]
fn claude_codes_instructions_and_rules_are_read_but_rules_for_some_paths() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-rules-{}", std::process::id())));
    let (config, claude, project) = (
        scratch.0.join("config"),
        scratch.0.join("claude"),
        scratch.0.join("project"),
    );
    for directory in [
        config.join("scramjet"),
        claude.join("rules"),
        project.join(".claude/rules/web"),
    ] {
        std::fs::create_dir_all(directory).unwrap();
    }
    let (port, bodies) = serve_refusals();
    let models = serde_json::json!({"providers": {"test": {
        "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
        "models": [{"id": "claude-test"}],
    }}});
    std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
    let write = |path: std::path::PathBuf, text: &str| std::fs::write(path, text).unwrap();
    write(claude.join("CLAUDE.md"), "User instructions.");
    write(claude.join("rules/mine.md"), "User rule.");
    write(project.join("CLAUDE.md"), "Project instructions.");
    write(project.join(".claude/CLAUDE.md"), "Dot instructions.");
    write(
        project.join(".claude/rules/web/style.md"),
        "---\nx: 1\n---\nProject rule.",
    );
    write(
        project.join(".claude/rules/scoped.md"),
        "---\npaths:\n  - \"**/*.tsx\"\n---\nScoped rule.",
    );
    let system = |arguments: &[&str]| {
        let output = program(&binary())
            .args(["-p", "--no-session", "--retries", "0"])
            .args(arguments)
            .arg("hi")
            .current_dir(&project)
            .env("XDG_CONFIG_HOME", &config)
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("CLAUDE_CONFIG_DIR", &claude)
            .env("SCRAMJET_OFFLINE", "1")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        let (_, body) = bodies.recv_timeout(Duration::from_secs(20)).expect(&stderr);
        let parts = body["system"].as_array().unwrap().iter();
        parts
            .map(|part| part["text"].as_str().unwrap())
            .collect::<String>()
    };
    // Off by default: only the project's CLAUDE.md.
    let off = system(&[]);
    assert!(off.contains("Project instructions."), "{off}");
    let own = [
        "User instructions.",
        "User rule.",
        "Dot instructions.",
        "Project rule.",
    ];
    assert!(!own.iter().any(|text| off.contains(text)), "{off}");
    let settings = r#"{"claudeCode": {"instructions": true}}"#;
    std::fs::write(config.join("scramjet/settings.json"), settings).unwrap();
    let text = system(&[]);
    let at = |needle: &str| text.find(needle);
    let order = [
        "User instructions.",
        "User rule.",
        "Project instructions.",
        "Dot instructions.",
        "Project rule.",
    ]
    .map(at);
    assert!(order.iter().all(Option::is_some), "{text}");
    assert!(order.is_sorted(), "{order:?}: {text}");
    assert!(
        !text.contains("Scoped rule.") && !text.contains("x: 1"),
        "{text}"
    );
    // `--bare` leaves out the user's, `--no-context-files` all of them.
    let bare = system(&["--bare"]);
    assert!(
        !bare.contains("User instructions.")
            && !bare.contains("User rule.")
            && bare.contains("Project rule."),
        "{bare}"
    );
    let none = system(&["--no-context-files"]);
    let read = ["User rule.", "Project instructions.", "Project rule."];
    assert!(!read.iter().any(|text| none.contains(text)), "{none}");
}

#[test]
fn list_credential_stores_lists_the_common_ones_and_those_files_name() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-stores-{}", std::process::id())));
    let (home, config, package) = (
        scratch.0.join("home"),
        scratch.0.join("config"),
        scratch.0.join("package"),
    );
    for directory in [home.join(".ssh"), home.join(".fake"), package.clone()] {
        std::fs::create_dir_all(directory).unwrap();
    }
    std::fs::write(home.join(".netrc"), "").unwrap();
    std::fs::write(package.join("token"), "").unwrap();
    provide(&config, "127.0.0.1:9");
    // scramjet-rs's own logins, beside the settings.
    std::fs::write(config.join("scramjet/auth.json"), "{}").unwrap();
    let file = config.join("scramjet/models.json");
    let mut models: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    models["credentialFiles"] = serde_json::json!(["~/.fake", "~/.ssh/inside", "~/absent"]);
    std::fs::write(&file, models.to_string()).unwrap();
    let package_models = package.join("models.json");
    std::fs::write(&package_models, r#"{"credentialFiles": ["token"]}"#).unwrap();
    let settings = serde_json::json!({"commandSets": [package]});
    std::fs::write(config.join("scramjet/settings.json"), settings.to_string()).unwrap();
    let list = || {
        let output = program(&binary())
            .arg("--list-credential-stores")
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .env("XDG_CONFIG_HOME", &config)
            .env_remove("SCRAMJET_CODING_AGENT_DIR")
            .output()
            .unwrap();
        assert!(output.status.success());
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (text(output.stdout), text(output.stderr))
    };
    let real = |path: std::path::PathBuf| std::fs::canonicalize(path).unwrap();
    let listed: Vec<String> = [config.join("scramjet/auth.json"), home.join(".fake")]
        .into_iter()
        .chain([
            home.join(".netrc"),
            home.join(".ssh"),
            package.join("token"),
        ])
        .map(|path| format!("{}\n", real(path).display()))
        .collect();
    assert_eq!(list(), (listed.concat(), String::new()));
    std::fs::write(&package_models, r#"{"credentialFiles": "token"}"#).unwrap();
    let (_, warnings) = list();
    let problem = format!(
        "Warning: {}: credentialFiles must be a list of files and directories\n",
        package_models.display()
    );
    assert_eq!(warnings, problem);
}

struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Writes the `models.json` of the configuration directory `config`: a provider at `endpoint`
/// offering gpt-6-luna.
fn provide(config: &std::path::Path, endpoint: &str) {
    std::fs::create_dir_all(config.join("scramjet")).unwrap();
    let models = serde_json::json!({"providers": {"test": {
        "baseUrl": format!("http://{endpoint}/v1"), "api": "openai-responses",
        "models": [{"id": "gpt-6-luna", "reasoning": true, "input": ["text", "image"]}],
    }}});
    std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
}

#[test]
fn https_providers_are_reached_over_tls_and_untrusted_certificates_refused_once() {
    let binary = &binary();
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-https-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let tls = repository().join("tests").join("tls");
    let (port, connections, heads) = serve_tls(&tls);
    let config = scratch.0.join("config");
    std::fs::create_dir_all(config.join("scramjet")).unwrap();
    let models = serde_json::json!({"providers": {"test": {
        "baseUrl": format!("https://localhost:{port}"), "api": "anthropic-messages",
        "models": [{"id": "claude-test"}],
    }}});
    std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
    // As if the system trusted only the certificates in `trusted`.
    let run = |trusted: &str| {
        program(binary)
            .args(["--retries", "2", "--no-session", "-p", "hi"])
            .current_dir(&project)
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("XDG_CONFIG_HOME", &config)
            .env("SCRAMJET_CACHE", scratch.0.join("cache"))
            .env("SSL_CERT_FILE", tls.join(trusted))
            .env_remove("SSL_CERT_DIR")
            .stdin(Stdio::null())
            .output()
            .unwrap()
    };
    let output = run("ca.pem");
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    let (stdout, stderr) = (text(output.stdout), text(output.stderr));
    assert!(output.status.success(), "{stderr}");
    assert_eq!(stdout.trim_end(), "Reached over TLS.", "{stderr}");
    let head = heads.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(head.starts_with("post /v1/messages http/1.1\r\n"), "{head}");
    assert!(
        head.contains(&format!("\r\nhost: localhost:{port}\r\n")),
        "{head}"
    );
    assert_eq!(connections.load(Ordering::SeqCst), 1);

    // Trusting only the server's own certificate, which is no CA's: no retry would help.
    let output = run("localhost.pem");
    assert!(!output.status.success());
    let stderr = text(output.stderr);
    assert_eq!(
        stderr.lines().last().unwrap_or_default(),
        format!(
            "scramjet: provider: test/claude-test: TLS handshake with localhost:{port} failed: \
invalid peer certificate: UnknownIssuer; HTTPS trusts the system's certificates, or those \
SSL_CERT_FILE and SSL_CERT_DIR name"
        ),
        "{stderr}"
    );
    assert_eq!(connections.load(Ordering::SeqCst), 2);
}

/// A provider on a port of 127.0.0.1 speaking TLS with `tls`' certificate for localhost,
/// answering each request with the same short Messages reply: its port, the connections it
/// took, and the head (request line and headers, lowercased) of each request it answered.
fn serve_tls(tls: &std::path::Path) -> (u16, Arc<AtomicUsize>, std::sync::mpsc::Receiver<String>) {
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
    let chain = CertificateDer::pem_file_iter(tls.join("localhost.pem"))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let key = PrivateKeyDer::from_pem_file(tls.join("localhost.key")).unwrap();
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(chain, key)
        .unwrap();
    let config = Arc::new(config);
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let connections = Arc::new(AtomicUsize::new(0));
    let (heads, received) = std::sync::mpsc::channel();
    let counted = connections.clone();
    let events = [
        r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Reached over TLS."}}"#,
        r#"{"type":"content_block_stop","index":0}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}"#,
        r#"{"type":"message_stop"}"#,
    ];
    let body: String = (events.iter())
        .map(|event| {
            let kind: serde_json::Value = serde_json::from_str(event).unwrap();
            format!(
                "event: {}\ndata: {event}\n\n",
                kind["type"].as_str().unwrap()
            )
        })
        .collect();
    let reply = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\n\r\n{body}",
        body.len()
    );
    std::thread::spawn(move || {
        for socket in listener.incoming() {
            counted.fetch_add(1, Ordering::SeqCst);
            let connection = rustls::ServerConnection::new(config.clone()).unwrap();
            let mut stream = rustls::StreamOwned::new(connection, socket.unwrap());
            let mut reader = BufReader::new(&mut stream);
            let (mut head, mut length) = (String::new(), 0);
            // A client that does not trust the certificate ends the handshake here.
            while let Ok(read) = reader.read_line(&mut head) {
                let line = &head[head.len() - read..];
                if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                if read == 0 || line == "\r\n" {
                    break;
                }
            }
            if !head.ends_with("\r\n\r\n") {
                continue;
            }
            let mut body = vec![0; length];
            std::io::Read::read_exact(&mut reader, &mut body).unwrap();
            stream.write_all(reply.as_bytes()).unwrap();
            stream.conn.send_close_notify();
            let _ = stream.flush();
            let _ = heads.send(head.to_lowercase());
        }
    });
    (port, connections, received)
}

#[test]
fn session_and_fork_find_a_session_by_the_start_of_its_id() {
    let binary = &binary();
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-sessions-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    // As the program takes it from the working directory, and names its sessions' directory.
    let project = scramjet::os::canonicalize(&project).unwrap();
    let separators: &[char] = match cfg!(windows) {
        true => &['/', '\\', ':'],
        false => &['/'],
    };
    let sessions = scratch.0.join("state").join("scramjet").join("sessions");
    let slug = project
        .to_str()
        .unwrap()
        .trim_matches(separators)
        .replace(separators, "-");
    let (here, other) = (sessions.join(slug), sessions.join("work-other"));
    let source = other.join("1700000000000-7.jsonl");
    let theirs = "{\"role\":\"user\",\"content\":\"one\"}\n";
    let ours = here.join("1600000000000-3.jsonl");
    for (path, root, lines) in [
        (&source, "/work/other", theirs),
        (
            &ours,
            project.to_str().unwrap(),
            "{\"role\":\"user\",\"content\":\"here\"}\n",
        ),
    ] {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let header = format!("{{\"type\":\"session\",\"version\":1,\"root\":{root:?}}}\n");
        std::fs::write(path, header + lines).unwrap();
    }
    provide(&scratch.0.join("config"), "127.0.0.1:9");
    let run = |arguments: &[&str]| {
        let output = program(binary)
            .args(["--retries", "0"])
            .args(arguments)
            .current_dir(&project)
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("XDG_CONFIG_HOME", scratch.0.join("config"))
            .env("SCRAMJET_CACHE", scratch.0.join("cache"))
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        assert!(!output.status.success());
        let error = String::from_utf8(output.stderr).unwrap();
        error.lines().last().unwrap_or_default().to_owned()
    };
    let first_line = |arguments: &[&str]| {
        let output = program(binary).args(arguments).output().unwrap();
        let error = String::from_utf8(output.stderr).unwrap();
        error.lines().next().unwrap_or_default().to_owned()
    };
    assert_eq!(
        first_line(&["--fork", "x", "-c"]),
        "scramjet: --fork cannot be combined with --continue"
    );
    assert_eq!(
        first_line(&["-r", "--session", "a", "--fork", "b", "-c"]),
        "scramjet: --fork cannot be combined with --session, --continue, --resume"
    );
    for option in ["--session", "--fork"] {
        assert_eq!(
            run(&[option, "1999", "-p", "hi"]),
            "scramjet: no session found matching \"1999\""
        );
    }
    // Another project's is forked here only once the user agrees on a terminal.
    assert_eq!(
        run(&["--session", "1700", "-p", "hi"]),
        "scramjet: session \"1700\" belongs to another project, /work/other; --fork \"1700\" \
continues it in a new session of this one"
    );
    // Sessions, not Windows' `.lock` (`os::lock_directory`).
    let sessions = || {
        (std::fs::read_dir(&here).unwrap())
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|e| e == "jsonl"))
    };
    let listed = || sessions().count();
    assert_eq!(listed(), 1);

    // The requests fail (nothing listens), after the prompt is saved in the session.
    let refused = "scramjet: provider: test/gpt-6-luna: cannot connect to 127.0.0.1:9";
    let said = run(&["--session", "16", "-p", "again"]);
    assert!(said.starts_with(refused), "{said}");
    let saved = std::fs::read_to_string(&ours).unwrap();
    assert!(saved.contains("\"content\":\"again\""), "{saved}");
    assert!(run(&["--fork", "1700", "-p", "more"]).starts_with(refused));
    assert_eq!(listed(), 2);
    let forked = sessions().find(|path| *path != ours).unwrap();
    let text = std::fs::read_to_string(forked).unwrap();
    let (header, lines) = text.split_once('\n').unwrap();
    assert!(lines.starts_with(theirs), "{text}");
    assert!(lines.contains("\"content\":\"more\""), "{text}");
    let parent = format!("\"parentSession\":{:?}", source.to_str().unwrap());
    let root = format!("\"root\":{:?}", project.to_str().unwrap());
    assert!(
        header.contains(&parent) && header.contains(&root),
        "{header}"
    );
    assert!(!std::fs::read_to_string(&source).unwrap().contains("more"));

    // Claude Code's `--resume ID`.
    assert!(run(&["-p", "--resume", "16", "third"]).starts_with(refused));
    assert!(
        std::fs::read_to_string(&ours)
            .unwrap()
            .contains("\"content\":\"third\"")
    );
}

#[test]
fn a_chains_session_resumed_without_a_terminal_shows_the_earlier_ones_first() {
    let binary = &binary();
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-chain-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let project = project.canonicalize().unwrap();
    let slug = (project.to_str().unwrap().trim_matches('/')).replace('/', "-");
    let here = scratch.0.join("state/scramjet/sessions").join(slug);
    std::fs::create_dir_all(&here).unwrap();
    let report = |summary: &str| {
        let arguments = format!("{{\"status\":\"completed\",\"summary\":{summary:?}}}");
        format!(
            "{{\"type\":\"function_call\",\"call_id\":\"c1\",\"name\":\
\"report_scramjet_command_status\",\"arguments\":{arguments:?}}}\n"
        )
    };
    let mut parent: Option<std::path::PathBuf> = None;
    for (at, (prompt, summary)) in [
        ("/first", Some("Did the first.")),
        ("/second", None),
        ("third", None),
    ]
    .into_iter()
    .enumerate()
    {
        let path = here.join(format!("160000000{at}000-1.jsonl"));
        let link = (parent.as_ref())
            .map(|parent| format!(",\"parentSession\":{:?},\"nextStep\":true", parent))
            .unwrap_or_default();
        let mut text = format!(
            "{{\"type\":\"session\",\"version\":1,\"root\":{:?}{link}}}\n\
{{\"role\":\"user\",\"content\":{prompt:?}}}\n",
            project.to_str().unwrap()
        );
        text += &summary.map(report).unwrap_or_default();
        std::fs::write(&path, text).unwrap();
        parent = Some(path);
    }
    provide(&scratch.0.join("config"), "127.0.0.1:9");
    let output = program(binary)
        .arg("--session")
        .arg(parent.unwrap())
        .current_dir(&project)
        .env("XDG_STATE_HOME", scratch.0.join("state"))
        .env("XDG_CONFIG_HOME", scratch.0.join("config"))
        .env("SCRAMJET_CACHE", scratch.0.join("cache"))
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let error = String::from_utf8(output.stderr).unwrap();
    let at = |text: &str| {
        error
            .find(text)
            .unwrap_or_else(|| panic!("{text}: {error}"))
    };
    assert!(at("[session] /first") < at("Did the first."), "{error}");
    assert!(at("Did the first.") < at("[session] /second"), "{error}");
    assert!(at("[session] /second") < at("> third"), "{error}");
}

#[test]
fn session_dir_saves_and_finds_sessions_there_whatever_their_project() {
    let binary = &binary();
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-session-dir-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let config = scratch.0.join("config");
    provide(&config, "127.0.0.1:9");
    let run_all = |arguments: &[&str]| {
        let output = program(binary)
            .args(["--retries", "0"])
            .args(arguments)
            .current_dir(&project)
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("XDG_CONFIG_HOME", &config)
            .env("SCRAMJET_CACHE", scratch.0.join("cache"))
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        String::from_utf8(output.stderr).unwrap()
    };
    let run = |arguments: &[&str]| {
        run_all(arguments)
            .lines()
            .last()
            .unwrap_or_default()
            .to_owned()
    };
    let sessions = |directory: &std::path::Path| -> Vec<std::path::PathBuf> {
        let listed = std::fs::read_dir(directory).into_iter().flatten().flatten();
        (listed.map(|entry| entry.path()))
            .filter(|path| path.extension().is_some_and(|e| e == "jsonl"))
            .collect()
    };
    let read = |path: &std::path::Path| std::fs::read_to_string(path).unwrap();
    let refused = "scramjet: provider: test/gpt-6-luna: cannot connect to 127.0.0.1:9";
    let projects = scratch.0.join("state/scramjet/sessions");

    // Relative to the current directory, as Scramjet's.
    let custom = project.join("custom");
    assert!(run(&["--session-dir", "custom", "-p", "first"]).starts_with(refused));
    let [saved] = sessions(&custom).try_into().unwrap();
    assert!(read(&saved).contains("\"content\":\"first\""));
    assert!(!projects.exists());
    assert!(run(&["--session-dir", "custom", "-c", "-p", "again"]).starts_with(refused));
    assert_eq!(sessions(&custom), std::slice::from_ref(&saved));
    assert!(read(&saved).contains("\"content\":\"again\""));

    // Another project's session there is this one's to resume, not to fork.
    let theirs = custom.join("1700000000000-7.jsonl");
    std::fs::write(
        &theirs,
        "{\"type\":\"session\",\"version\":1,\"root\":\"/work/other\"}\n\
{\"role\":\"user\",\"content\":\"one\"}\n",
    )
    .unwrap();
    assert!(
        run(&["--session-dir", "custom", "--session", "1700", "-p", "more"]).starts_with(refused)
    );
    assert!(read(&theirs).contains("\"content\":\"more\""));
    assert_eq!(sessions(&custom).len(), 2);

    // The settings' sessionDir, which the option replaces.
    let settings = config.join("scramjet/settings.json");
    let elsewhere = scratch.0.join("elsewhere");
    let setting = serde_json::json!({"sessionDir": elsewhere});
    std::fs::write(&settings, setting.to_string()).unwrap();
    assert!(run(&["-p", "set"]).starts_with(refused));
    let [set] = sessions(&elsewhere).try_into().unwrap();
    assert!(read(&set).contains("\"content\":\"set\""));
    assert!(run(&["--session-dir", "custom", "-p", "option"]).starts_with(refused));
    assert_eq!(sessions(&elsewhere).len(), 1);
    assert_eq!(sessions(&custom).len(), 3);
    // Found elsewhere, in the projects' directories, a session is another project's.
    let other = projects.join("work-other").join("1800000000000-7.jsonl");
    std::fs::create_dir_all(other.parent().unwrap()).unwrap();
    std::fs::copy(&theirs, &other).unwrap();
    assert_eq!(
        run(&["--session", "1800", "-p", "hi"]),
        "scramjet: session \"1800\" belongs to another project, /work/other; --fork \"1800\" \
continues it in a new session of this one"
    );
    std::fs::write(&settings, r#"{"sessionDir": 7}"#).unwrap();
    let output = run_all(&["-p", "wrong"]);
    assert!(
        output.contains("sessionDir must be a directory; ignored"),
        "{output}"
    );
    assert_eq!(sessions(&elsewhere).len(), 1);
}

#[test]
fn no_session_saves_none_and_its_directory_goes_at_exit() {
    let binary = &binary();
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-unsaved-{}", std::process::id())));
    let (project, temporary) = (scratch.0.join("project"), scratch.0.join("tmp"));
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&temporary).unwrap();
    let command = |endpoint: &str| {
        provide(&scratch.0.join("config"), endpoint);
        let mut command = program(binary);
        command
            .args(["--retries", "0"])
            .args(["--no-session", "-p", "hi"])
            .current_dir(&project)
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("XDG_CONFIG_HOME", scratch.0.join("config"))
            .env("SCRAMJET_CACHE", scratch.0.join("cache"))
            // Where the run keeps its sessions, so that this test finds its own.
            .env("TMPDIR", &temporary)
            .stdin(std::process::Stdio::null());
        command
    };
    let output = command("127.0.0.1:9").output().unwrap();
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("cannot connect to 127.0.0.1:9"), "{error}");
    assert_eq!(std::fs::read_dir(&temporary).unwrap().count(), 0);
    assert!(!scratch.0.join("state/scramjet/sessions").exists());

    // Accepts connections into its backlog and never answers, so the request waits.
    #[cfg(unix)]
    {
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let hanging = silent.local_addr().unwrap().to_string();
        for signal in [libc::SIGTERM, libc::SIGHUP] {
            let mut child = command(&hanging)
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap();
            let started = std::time::Instant::now();
            let directory = loop {
                let found = (std::fs::read_dir(&temporary).unwrap().flatten())
                    .find(|entry| entry.path().is_dir());
                let files = found
                    .as_ref()
                    .and_then(|entry| std::fs::read_dir(entry.path()).ok());
                let texts = (files.into_iter().flatten().flatten())
                    .filter_map(|file| std::fs::read_to_string(file.path()).ok());
                if texts
                    .into_iter()
                    .any(|text| text.contains("\"content\":\"hi\""))
                {
                    break found.unwrap().path();
                }
                assert!(
                    started.elapsed().as_secs() < 20,
                    "no session holds the prompt"
                );
                std::thread::sleep(std::time::Duration::from_millis(20));
            };
            // SAFETY: a plain kill(2) of the child.
            assert_eq!(unsafe { libc::kill(child.id() as i32, signal) }, 0);
            // As a shell reports a process the signal killed, and as Scramjet's print mode exits.
            assert_eq!(child.wait().unwrap().code(), Some(128 + signal));
            assert!(!directory.exists(), "{}", directory.display());
            // Nor its lock beside it, which a later run would look for.
            assert_eq!(std::fs::read_dir(&temporary).unwrap().count(), 0);
        }
        drop(silent);
    }
}

/// Each `tests/compatibility/VERSION` holds files as that version wrote them or a user had them:
/// `config` (the settings' directory), `project` (with a command set) and `session.jsonl`. A
/// later version reads them all as they were, with no warning: the compatibility promise
/// (`docs/guide/compatibility.md`). `PORT` in a file is the scripted provider's.
#[test]
fn the_files_of_earlier_versions_are_read_as_they_were() {
    let fixtures = repository().join("tests").join("compatibility");
    let mut versions: Vec<_> = (std::fs::read_dir(&fixtures).unwrap())
        .map(|entry| entry.unwrap().path())
        .collect();
    versions.sort();
    assert!(!versions.is_empty());
    for version in versions {
        let name = version.file_name().unwrap().to_string_lossy().into_owned();
        let scratch = Scratch(std::env::temp_dir().join(format!(
            "scramjet-cli-compatibility-{name}-{}",
            std::process::id()
        )));
        let (sent, requests) = std::sync::mpsc::channel();
        let port = serve_raw_seeing(
            vec![responses_text("Still here."), completions_text("Packaged.")],
            |_| Duration::ZERO,
            move |head, body| {
                let _ = sent.send((head, body));
            },
        );
        copy_tree(&version, &scratch.0, &port.to_string());
        let config = scratch.0.join("config");
        let project = scratch.0.join("project");
        let session = scratch.0.join("session.jsonl");
        let output = program(&binary())
            .args(["-p", "--session"])
            .arg(&session)
            .arg("Go on.")
            .current_dir(&project)
            .env("XDG_CONFIG_HOME", &config)
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("SCRAMJET_OFFLINE", "1")
            .output()
            .unwrap();
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        assert!(output.status.success(), "{name}: {output:?}");
        // What the fixture's settings ask to be told, and the run's usage; no warning.
        let said = text(&output.stderr);
        let unexpected: Vec<&str> = (said.lines())
            .filter(|line| !line.is_empty() && !line.starts_with("[1 request · "))
            .filter(|line| !line.starts_with("Commands run off the network: "))
            .collect();
        assert!(unexpected.is_empty(), "{name}: {said}");
        // 20,000 uncached input tokens at $1.25 per million, 80,000 cached at $0.125, 10,000
        // output tokens at $10.
        assert!(said.contains(" · $0.1350 · "), "{name}: {said}");
        assert_eq!(text(&output.stdout).trim_end(), "Still here.", "{name}");
        let (head, body) = requests.recv_timeout(Duration::from_secs(10)).unwrap();
        let head = head.to_ascii_lowercase();
        assert!(
            head.contains("authorization: bearer sk-saved-by-login\r\n"),
            "{name}: {head}"
        );
        assert!(
            head.contains("x-fixture: compatibility\r\n"),
            "{name}: {head}"
        );
        let body: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body["model"], "fixture-model", "{name}");
        // The set's commands are offered to the model, its helpers (from 2.447) not.
        let offered = body.to_string();
        assert!(offered.contains("/ship:commit"), "{name}: {offered}");
        assert!(!offered.contains("/ship:message"), "{name}: {offered}");
        assert_eq!(body["reasoning"]["effort"], "high", "{name}");
        let input = body["input"].to_string();
        for earlier in [
            "Keep the fixture.",
            "The README names the fixture.",
            "Go on.",
        ] {
            assert!(input.contains(earlier), "{name}: {earlier}: {input}");
        }
        let listed = program(&binary())
            .arg("--list-models")
            .env("XDG_CONFIG_HOME", &config)
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("SCRAMJET_OFFLINE", "1")
            .output()
            .unwrap();
        let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(
            words(&text(&listed.stdout)),
            "provider model context max-out thinking images \
packaged packaged-model 128K 16K no no \
screens fixture-model 200K 32K yes yes",
            "{name}: {listed:?}"
        );
        // The package's provider, with its own key, and its skills offered.
        let output = program(&binary())
            .args([
                "-p",
                "--no-session",
                "--model",
                "packaged/packaged-model",
                "Hello.",
            ])
            .current_dir(&project)
            .env("XDG_CONFIG_HOME", &config)
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("SCRAMJET_OFFLINE", "1")
            .output()
            .unwrap();
        assert!(output.status.success(), "{name}: {output:?}");
        assert_eq!(text(&output.stdout).trim_end(), "Packaged.", "{name}");
        let (head, body) = requests.recv_timeout(Duration::from_secs(10)).unwrap();
        let head = head.to_ascii_lowercase();
        assert!(
            head.contains("authorization: bearer sk-from-the-package\r\n"),
            "{name}: {head}"
        );
        let body: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body["model"], "packaged-model", "{name}");
        let system = body["messages"][0]["content"].to_string();
        for skill in ["fixture-notes", "changelog"] {
            assert!(system.contains(skill), "{name}: {skill}: {system}");
        }
        let kit = scratch.0.join("packages").join("kit");
        for set in [project.join(".scramjet").join("ship"), kit.join("release")] {
            let lint = program(&binary())
                .args(["lint", "--strict"])
                .arg(&set)
                .output()
                .unwrap();
            assert!(lint.status.success(), "{name}: {lint:?}");
            assert!(
                text(&lint.stdout).contains("0 errors, 0 warnings"),
                "{name}: {lint:?}"
            );
        }
    }
}

/// Copies the directory `from` to `to`, with `PORT` in each file replaced by `port`.
fn copy_tree(from: &std::path::Path, to: &std::path::Path, port: &str) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        match path.is_dir() {
            true => copy_tree(&path, &target, port),
            false => {
                let text = std::fs::read_to_string(&path).unwrap();
                std::fs::write(&target, text.replace("PORT", port)).unwrap();
            }
        }
    }
}

/// An HTTP response streaming a Chat Completions reply of `text` alone.
fn completions_text(text: &str) -> String {
    let chunk = |delta: serde_json::Value, finish: serde_json::Value| {
        serde_json::json!({"id": "chat", "object": "chat.completion.chunk",
            "choices": [{"index": 0, "delta": delta, "finish_reason": finish}]})
    };
    let mut done = chunk(serde_json::json!({}), "stop".into());
    done["usage"] = serde_json::json!({"prompt_tokens": 10, "completion_tokens": 2});
    let body = format!(
        "data: {}\n\ndata: {done}\n\ndata: [DONE]\n\n",
        chunk(
            serde_json::json!({"role": "assistant", "content": text}),
            serde_json::Value::Null
        )
    );
    format!(
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\n\
connection: close\r\n\r\n{body}",
        body.len()
    )
}

/// An HTTP response streaming a Responses reply of `text` alone, of 100,000 input tokens (80,000
/// of them cached) and 10,000 output tokens.
fn responses_text(text: &str) -> String {
    let message = |content: serde_json::Value, status: &str| {
        serde_json::json!({"type": "message", "id": "msg_1", "role": "assistant",
            "status": status, "content": content})
    };
    let part = serde_json::json!({"type": "output_text", "text": text, "annotations": []});
    let done = message(serde_json::json!([part]), "completed");
    let at = serde_json::json!({"output_index": 0, "item_id": "msg_1", "content_index": 0});
    let with = |mut event: serde_json::Value, more: serde_json::Value| {
        (event.as_object_mut().unwrap()).extend(more.as_object().unwrap().clone());
        event
    };
    let usage = serde_json::json!({"input_tokens": 100_000, "output_tokens": 10_000,
        "input_tokens_details": {"cached_tokens": 80_000}});
    let events = [
        serde_json::json!({"type": "response.created",
            "response": {"id": "resp", "status": "in_progress", "output": []}}),
        serde_json::json!({"type": "response.output_item.added", "output_index": 0,
            "item": message(serde_json::json!([]), "in_progress")}),
        with(
            at.clone(),
            serde_json::json!({"type": "response.content_part.added",
                "part": {"type": "output_text", "text": "", "annotations": []}}),
        ),
        with(
            at.clone(),
            serde_json::json!({"type": "response.output_text.delta", "delta": text}),
        ),
        with(
            at.clone(),
            serde_json::json!({"type": "response.output_text.done", "text": text}),
        ),
        with(
            at,
            serde_json::json!({"type": "response.content_part.done", "part": part}),
        ),
        serde_json::json!({"type": "response.output_item.done", "output_index": 0, "item": done}),
        serde_json::json!({"type": "response.completed", "response": {"id": "resp",
            "status": "completed", "output": [done], "usage": usage}}),
    ];
    let body: String = (events.iter())
        .map(|event| format!("data: {event}\n\n"))
        .collect();
    format!(
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\n\
connection: close\r\n\r\n{body}",
        body.len()
    )
}

#[cfg(target_os = "linux")]
#[test]
fn prompt_editor_and_running_turns_keep_input_and_restore_the_terminal() {
    // A guard against a hang: the journeys take about 240 seconds.
    let output = Command::new("timeout")
        .args([
            "480",
            "python3",
            "tests/agent_editor_pty.py",
            env!("CARGO_BIN_EXE_scramjet"),
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn a_copys_owner_serves_until_another_takes_the_selection() {
    let selection = format!("SCRAMJET_RS_TEST_{}_owner", std::process::id());
    let start = |text: &str| -> (Child, String) {
        let mut owner = program(&binary())
            .args(["__x11-selection-owner", &selection])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        owner
            .stdin
            .take()
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
        let mut said = String::new();
        let stdout = owner.stdout.take().unwrap();
        BufReader::new(stdout).read_line(&mut said).unwrap();
        (owner, said)
    };
    let (mut first, said) = start("first");
    if said != "ok\n" {
        eprintln!("no X server reached ({said:?}): the X11 owner is not tested");
        let _ = first.wait();
        return;
    }
    assert_eq!(first.try_wait().unwrap(), None);
    let (mut second, said) = start("second");
    assert_eq!(said, "ok\n");
    let deadline = Instant::now() + Duration::from_secs(5);
    let status = loop {
        match first.try_wait().unwrap() {
            Some(status) => break status,
            None if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            None => panic!("the first owner kept serving"),
        }
    };
    assert!(status.success());
    second.kill().unwrap();
    second.wait().unwrap();
}

#[test]
fn packages_from_git_are_cloned_listed_updated_and_removed() {
    if Command::new("git").arg("--version").output().is_err() {
        eprintln!("passed over: git is not here");
        return;
    }
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-packages-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&scratch.0);
    let (work, project) = (scratch.0.join("work"), scratch.0.join("project"));
    std::fs::create_dir_all(&project).unwrap();
    let git = |directory: &std::path::Path, arguments: &[&str]| {
        let output = Command::new("git")
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.com",
                "-C",
            ])
            .arg(directory)
            .args(arguments)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {arguments:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    };
    let file = |path: &str, text: &str| {
        let path = work.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let commit = |message: &str| {
        git(&work, &["add", "-A"]);
        git(&work, &["commit", "--quiet", "-m", message]);
    };
    std::fs::create_dir_all(&work).unwrap();
    git(&work, &["init", "--quiet"]);
    file("README.md", "A kit\n");
    file("packages/kit/mach12/set.yaml", "name: mach12\n");
    file("packages/kit/mach12/commands/hello.md", "Say hello\n");
    file("packages/kit/tests/fixture/commands/x.md", "Not a set\n");
    file(
        "providers/models.json",
        r#"{"providersCommand": ["bin/models", "--all"]}"#,
    );
    commit("First");
    let first = git(&work, &["rev-parse", "--short", "HEAD"]);
    let upstream = scratch.0.join("upstream.git");
    git(
        &scratch.0,
        &["clone", "--quiet", "--bare", "work", "upstream.git"],
    );
    git(
        &work,
        &["remote", "add", "origin", upstream.to_str().unwrap()],
    );
    let branch = git(&work, &["rev-parse", "--abbrev-ref", "HEAD"]);

    // A plain `update` updates the program too: a release list whose newest release is older.
    let listing = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let releases = format!("http://{}/releases", listing.local_addr().unwrap());
    std::thread::spawn(move || {
        use std::io::{BufRead, Write};
        for stream in listing.incoming() {
            let mut stream = stream.unwrap();
            let reader = std::io::BufReader::new(stream.try_clone().unwrap());
            for line in reader.lines() {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            let body = r#"[{"tag_name": "v0.0.0", "assets": []}]"#;
            let reply = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    let up_to_date = format!(
        "scramjet {} is up to date (newest release v0.0.0)\n",
        env!("CARGO_PKG_VERSION")
    );
    let run = |arguments: &[&str]| {
        let output = program(&binary())
            .args(arguments)
            .current_dir(&project)
            .env("SCRAMJET_RELEASES", &releases)
            .env("HOME", &scratch.0)
            .env("USERPROFILE", &scratch.0)
            .env("XDG_CONFIG_HOME", scratch.0.join("config"))
            .env("XDG_DATA_HOME", scratch.0.join("data"))
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env_remove("SCRAMJET_CACHE")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (
            output.status.success(),
            text(output.stdout),
            text(output.stderr),
        )
    };
    // Git for Windows takes file:///C:/path.
    let url = |path: &std::path::Path| {
        format!(
            "file://{}{}",
            if cfg!(windows) { "/" } else { "" },
            path.display().to_string().replace('\\', "/")
        )
    };
    let source = url(&upstream);
    let clones = scratch.0.join("data/scramjet/git");
    let within = scratch.0.display().to_string().replace(':', "");
    let clone = clones
        .join("localhost")
        .join(within.trim_start_matches(['/', '\\']))
        .join("upstream");
    // A path as the program shows it: with `\` on Windows.
    let native = |path: &str| match cfg!(windows) {
        true => path.replace('/', "\\"),
        false => path.to_owned(),
    };
    let shown_clone = native(&format!(
        "~/{}",
        clone.strip_prefix(&scratch.0).unwrap().display()
    ));
    let settings = scratch.0.join("config/scramjet/settings.json");
    let packages = || {
        let text = std::fs::read_to_string(&settings).unwrap();
        serde_json::from_str::<serde_json::Value>(&text).unwrap()["packages"].clone()
    };

    // A clone cut short (only its `.git`, as an older version's cancelled clone left it) and a
    // `.partial` one beside it are removed, and the clone made again; git's progress shows.
    std::fs::create_dir_all(&clone).unwrap();
    git(&clone, &["init", "--quiet"]);
    let partial = clone.with_file_name(".upstream.partial");
    std::fs::create_dir_all(partial.join(".git")).unwrap();
    let kit = native("packages/kit/mach12");
    let (ok, out, err) = run(&["install", &source]);
    assert!(ok, "{out}{err}");
    assert!(err.contains("Cloning into"), "{err}");
    assert!(!partial.exists());
    assert_eq!(
        out,
        format!(
            "Removed {shown_clone}, left by a clone cut short\nCloning {source} into {shown_clone}\nInstalled {source} from {shown_clone}:\n  \
mach12 ({kit}): 1 command, 0 agents\n  providers (providers): 0 commands, \
0 agents, and providers (models.json)\nIt runs at each start:\n  bin/models --all \
(providersCommand in {models}, run in its directory)\n",
            models = native("providers/models.json"),
        )
    );
    assert_eq!(packages(), serde_json::json!([source]));
    let (ok, out, _) = run(&["list"]);
    assert!(ok);
    assert!(
        out.contains(&format!(
            "mach12     {source}  {shown_clone}{}  1 command",
            native("/packages/kit/mach12")
        )),
        "{out}"
    );
    assert!(!out.contains("fixture"), "{out}");
    assert!(out.contains("(commandSets, packages)"), "{out}");

    let (ok, _, err) = run(&["install", &source]);
    assert!(!ok);
    assert_eq!(err, format!("scramjet: {source} is already installed\n"));
    let pinned = format!("{source}@{first}");
    let (ok, _, err) = run(&["install", &pinned]);
    assert!(!ok);
    assert_eq!(
        err,
        format!("scramjet: {pinned} is installed as {source}; remove it first\n")
    );
    let (ok, _, err) = run(&["remove", "mach12"]);
    assert!(!ok);
    assert!(
        err.contains(&format!(
            "mach12 came with {source}; `scramjet remove {source}`"
        )),
        "{err}"
    );

    // An update pulls what was pushed and keeps what was changed in the clone.
    file("packages/kit/mach12/commands/second.md", "Again\n");
    commit("Second");
    let second = git(&work, &["rev-parse", "--short", "HEAD"]);
    git(&work, &["push", "--quiet", "origin", &branch]);
    std::fs::write(clone.join("README.md"), "Changed here\n").unwrap();
    let (ok, out, err) = run(&["update"]);
    assert!(ok, "{out}{err}");
    assert_eq!(
        out,
        format!("Updated {source}: {first}..{second}\n{up_to_date}")
    );
    assert_eq!(
        std::fs::read_to_string(clone.join("README.md")).unwrap(),
        "Changed here\n"
    );
    let (ok, out, _) = run(&["update", "mach12"]);
    assert!(ok);
    assert_eq!(out, format!("{source}: up to date ({second})\n"));
    // Scramjet 1's options: the packages alone, one of them, or the program alone.
    let packages_only = format!("{source}: up to date ({second})\n");
    assert_eq!(run(&["update", "--extensions"]).1, packages_only);
    assert_eq!(run(&["update", "--extension", "mach12"]).1, packages_only);
    assert_eq!(run(&["update", "--self"]).1, up_to_date);
    let (ok, out, _) = run(&["update", "self", "--extensions"]);
    assert!(ok);
    assert_eq!(out, format!("{packages_only}{up_to_date}"));
    let (ok, _, err) = run(&["update", "mach12", "--extensions"]);
    assert!(!ok);
    assert!(
        err.starts_with("scramjet: Usage: scramjet install"),
        "{err}"
    );
    assert!(run(&["list"]).1.contains("2 commands"));

    // A clone gone is said at start and cloned again by an update.
    std::fs::remove_dir_all(&clone).unwrap();
    let (ok, _, err) = run(&["list"]);
    assert!(ok);
    assert!(
        err.contains(&format!(
            "{source}: not cloned into {shown_clone}; `scramjet update` clones it"
        )),
        "{err}"
    );
    let (ok, out, _) = run(&["update", &source]);
    assert!(ok);
    assert_eq!(out, format!("Cloned {source} into {shown_clone}\n"));

    // A session's start clones it too, as Scramjet's does, unless SCRAMJET_OFFLINE is set or
    // --offline given.
    let start = |offline: &str| {
        let output = program(&binary())
            .args(["-p", "--no-session", "--model", "nowhere/none", "hi"])
            .args((offline == "--offline").then_some("--offline"))
            .current_dir(&project)
            .env("HOME", &scratch.0)
            .env("USERPROFILE", &scratch.0)
            .env("XDG_CONFIG_HOME", scratch.0.join("config"))
            .env("XDG_DATA_HOME", scratch.0.join("data"))
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("SCRAMJET_OFFLINE", offline)
            .env_remove("PI_OFFLINE")
            .env_remove("SCRAMJET_CACHE")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        String::from_utf8(output.stderr).unwrap()
    };
    std::fs::remove_dir_all(&clone).unwrap();
    for offline in ["1", "--offline"] {
        let err = start(offline);
        assert!(!err.contains("Cloning"), "{err}");
        assert!(!err.contains("unknown argument"), "{err}");
        assert!(!clone.exists());
    }
    let err = start("");
    assert!(
        err.starts_with(&format!("Cloning {source} into {shown_clone}…\n")),
        "{err}"
    );
    assert!(!err.contains("not cloned"), "{err}");
    assert!(clone.join(".git").exists());

    let (ok, out, err) = run(&["remove", &source]);
    assert!(ok, "{err}");
    assert_eq!(
        out,
        format!("Removed {source} and its clone in {shown_clone}\n")
    );
    assert!(!clone.exists());
    assert_eq!(std::fs::read_dir(&clones).unwrap().count(), 0);
    assert_eq!(packages(), serde_json::json!([]));

    // A ref pins a package.
    let (ok, out, err) = run(&["install", &pinned]);
    assert!(ok, "{out}{err}");
    assert!(out.contains(&format!("mach12 ({kit}): 1 command")), "{out}");
    let (ok, out, _) = run(&["update"]);
    assert!(ok);
    assert_eq!(
        out,
        format!("{pinned}: pinned to {first}; left as it is\n{up_to_date}")
    );
    assert!(run(&["uninstall", &source]).0);

    // Clones do not nest, so that removing one does not delete another.
    git(
        &scratch.0,
        &["clone", "--quiet", "--bare", "work", "upstream/inner.git"],
    );
    let inner = url(&scratch.0.join("upstream/inner.git"));
    assert!(run(&["install", &source]).0);
    let (ok, _, err) = run(&["install", &inner]);
    assert!(!ok);
    assert_eq!(
        err,
        format!(
            "scramjet: {inner} would be cloned into {shown_clone}{}, which nests with the \
             clone of {source}; remove that first\n",
            native("/inner")
        )
    );
    assert!(!clone.join("inner").exists());
    std::fs::write(
        &settings,
        serde_json::json!({ "packages": [&source, &inner] }).to_string(),
    )
    .unwrap();
    assert!(run(&["update", &inner]).0);
    let (ok, _, err) = run(&["remove", &source]);
    assert!(!ok);
    assert_eq!(
        err,
        format!(
            "scramjet: {source}'s clone in {shown_clone} holds the clone of {inner}; remove \
             that first\n"
        )
    );
    assert!(clone.join("inner/.git").exists());
    assert!(run(&["remove", &inner]).0);
    assert!(run(&["remove", &source]).0);

    // A directory in a clone's place that is not one is neither used nor pulled.
    std::fs::create_dir_all(clone.join("notes")).unwrap();
    let (ok, _, err) = run(&["install", &source]);
    assert!(!ok);
    assert_eq!(
        err,
        format!("scramjet: {shown_clone} exists and is not a clone; left as it is\n")
    );
    std::fs::write(
        &settings,
        serde_json::json!({ "packages": [&source] }).to_string(),
    )
    .unwrap();
    let (ok, _, err) = run(&["update"]);
    assert!(!ok);
    assert!(
        err.contains(&format!(
            "{source}: {} is not a clone",
            native(&clone.display().to_string())
        )),
        "{err}"
    );
    std::fs::write(&settings, r#"{"packages": []}"#).unwrap();
    std::fs::remove_dir_all(clones.join("localhost")).unwrap();

    // A repository without a set, or one that cannot be cloned, leaves nothing.
    let plain = scratch.0.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    git(&plain, &["init", "--quiet"]);
    std::fs::write(plain.join("notes.md"), "Notes\n").unwrap();
    git(&plain, &["add", "-A"]);
    git(&plain, &["commit", "--quiet", "-m", "Notes"]);
    let plain = url(&plain);
    let (ok, _, err) = run(&["install", &plain]);
    assert!(!ok);
    assert!(err.ends_with(&format!("scramjet: {plain} holds no command set (no commands, agents or models.json at its top or in its top directories, and no set.yaml deeper) and no skills or themes directory\n")), "{err}");
    let missing = url(&scratch.0.join("missing.git"));
    let (ok, _, err) = run(&["install", &missing]);
    assert!(!ok);
    // Git's own message shows above the failure, which gives git's exit status and version.
    assert!(
        err.contains("does not appear to be a git repository"),
        "{err}"
    );
    let last = err.lines().last().unwrap();
    assert!(
        last.starts_with("scramjet: git clone failed (exit "),
        "{err}"
    );
    assert!(last.contains(": 128; git 2."), "{err}");
    assert!(last.ends_with(')') && !last.contains("old"), "{err}");
    assert_eq!(std::fs::read_dir(&clones).unwrap().count(), 0);
    assert_eq!(packages(), serde_json::json!([]));

    // A local directory holding sets is a package, as Pi takes a local path: its sets, skills
    // and themes, and sets installed from it before move into it.
    let command_sets = || {
        let text = std::fs::read_to_string(&settings).unwrap();
        serde_json::from_str::<serde_json::Value>(&text).unwrap()["commandSets"].clone()
    };
    file(
        "skills/greeting/SKILL.md",
        "---\nname: greeting\ndescription: Greets.\n---\nSay hi.\n",
    );
    let dark = repository().join("src/agent_cli/themes/scramjet-dark.json");
    file(
        "themes/scramjet-dark.json",
        &std::fs::read_to_string(dark).unwrap(),
    );
    let providers = work.join("providers");
    let (ok, _, err) = run(&["install", providers.to_str().unwrap()]);
    assert!(ok, "{err}");
    let (ok, out, err) = run(&["install", work.to_str().unwrap()]);
    assert!(ok, "{out}{err}");
    assert_eq!(
        out,
        native(
            "Installed the package in ~/work:\n  mach12 (packages/kit/mach12): 2 commands, 0 \
agents\n  providers (providers): 0 commands, 0 agents, and providers (models.json)\n  skills: 1 \
skill (greeting)\n  themes: 1 theme (scramjet-dark)\nIt now brings providers, taken out of \
commandSets.\n"
        )
    );
    assert_eq!(command_sets(), serde_json::json!([]));
    assert_eq!(packages(), serde_json::json!([native("~/work")]));
    let (ok, _, err) = run(&["install", work.to_str().unwrap()]);
    assert!(!ok);
    assert!(
        err.ends_with(&native("~/work is already installed\n")),
        "{err}"
    );
    // A set that appears later comes with it.
    file("tools/commands/x.md", "X\n");
    let (ok, out, err) = run(&["list"]);
    assert!(ok, "{err}");
    assert!(
        out.contains(&native("tools      ~/work    ~/work/tools")),
        "{out}"
    );
    assert!(
        out.contains(&native(
            "greeting                   ~/work/skills/greeting/SKILL.md"
        )),
        "{out}"
    );
    assert!(out.contains("\nscramjet   built in  "), "{out}");
    assert!(!out.contains("Warnings"), "{out}");
    // `update` names the local sets it leaves alone, and the install hint only without any.
    let (ok, out, err) = run(&["update", "--extensions"]);
    assert!(ok, "{err}");
    assert_eq!(
        out,
        "No packages from git. 3 command sets load from local directories, which `update` \
         leaves as they are.\n"
    );
    let (ok, _, err) = run(&["remove", "mach12"]);
    assert!(!ok);
    assert!(
        err.ends_with(&native(
            "mach12 came with ~/work; `scramjet remove ~/work` removes it with the package's \
other command sets\n"
        )),
        "{err}"
    );
    let (ok, out, err) = run(&["remove", work.to_str().unwrap()]);
    assert!(ok, "{out}{err}");
    assert_eq!(out, native("Removed the package in ~/work\n"));
    assert_eq!(packages(), serde_json::json!([]));
    let (ok, out, _) = run(&["update", "--extensions"]);
    assert!(ok);
    assert_eq!(
        out,
        "No packages. `scramjet install git:github.com/USER/REPO` installs one.\n"
    );
    // From git, a Scramjet 1 extension and a package needing a later Scramjet leave no clone.
    let old = scratch.0.join("old");
    std::fs::create_dir_all(&old).unwrap();
    git(&old, &["init", "--quiet"]);
    std::fs::write(
        old.join("package.json"),
        r#"{"pi": {"extensions": ["./x.ts"]}}"#,
    )
    .unwrap();
    git(&old, &["add", "-A"]);
    git(&old, &["commit", "--quiet", "-m", "v1"]);
    git(
        &scratch.0,
        &["clone", "--quiet", "--bare", "old", "old.git"],
    );
    let old_source = url(&scratch.0.join("old.git"));
    let (ok, _, err) = run(&["install", &old_source]);
    assert!(!ok);
    assert!(
        err.ends_with(&format!(
            "scramjet: {old_source} is a Scramjet 1 extension (its package.json has a \"pi\" \
manifest), which cannot run here; install the package's version for this Scramjet instead, if it \
has one\n"
        )),
        "{err}"
    );
    std::fs::write(
        old.join("models.json"),
        r#"{"engines": {"scramjet": ">=99.0.0"}, "providers": {}}"#,
    )
    .unwrap();
    git(&old, &["add", "-A"]);
    git(&old, &["commit", "--quiet", "-m", "v2"]);
    git(
        &old,
        &[
            "push",
            "--quiet",
            scratch.0.join("old.git").to_str().unwrap(),
            "HEAD",
        ],
    );
    let (ok, _, err) = run(&["install", &old_source]);
    assert!(!ok);
    assert!(
        err.ends_with(&format!(
            "scramjet: {old_source}: needs Scramjet 99.0.0 or later, and this is {}; \
`scramjet update self` updates it\n",
            env!("CARGO_PKG_VERSION")
        )),
        "{err}"
    );
    assert!(
        !clones
            .join("localhost")
            .join(within.trim_start_matches(['/', '\\']))
            .join("old")
            .exists()
    );
    assert_eq!(packages(), serde_json::json!([]));
    std::fs::remove_dir_all(work.join("skills")).unwrap();
    std::fs::remove_dir_all(work.join("themes")).unwrap();
    let notes = scratch.0.join("notes");
    std::fs::create_dir_all(&notes).unwrap();
    let (ok, _, err) = run(&["install", notes.to_str().unwrap()]);
    assert!(!ok);
    assert!(
        err.ends_with(&format!(
            "scramjet: {} is not a command set: it has no commands or agents directory, nor \
a models.json, and holds no set (none in its top directories, nor one with a set.yaml deeper) \
and no skills or themes directory\n",
            notes.display()
        )),
        "{err}"
    );
    std::fs::write(
        notes.join("package.json"),
        r#"{"name": "old", "pi": {"extensions": ["./src/index.ts"]}}"#,
    )
    .unwrap();
    let (ok, _, err) = run(&["install", notes.to_str().unwrap()]);
    assert!(!ok);
    assert!(
        err.ends_with(&native(
            "scramjet: ~/notes is a Scramjet 1 extension (its package.json has a \"pi\" \
manifest), which cannot run here; install the package's version for this Scramjet instead, if it \
has one\n"
        )),
        "{err}"
    );
    std::fs::write(
        notes.join("models.json"),
        r#"{"engines": {"scramjet": ">=99.0.0"}, "providers": {}}"#,
    )
    .unwrap();
    let (ok, _, err) = run(&["install", notes.to_str().unwrap()]);
    assert!(!ok);
    assert!(
        err.ends_with(&native(&format!(
            "scramjet: ~/notes: needs Scramjet 99.0.0 or later, and this is {}; `scramjet update \
self` updates it\n",
            env!("CARGO_PKG_VERSION")
        ))),
        "{err}"
    );
    assert_eq!(packages(), serde_json::json!([]));
}

/// The files under `directory`, none when it is not there.
fn files_under(directory: &std::path::Path) -> Vec<std::path::PathBuf> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    for entry in entries {
        let path = entry.unwrap().path();
        match path.is_dir() {
            true => files.extend(files_under(&path)),
            false => files.push(path),
        }
    }
    files
}

#[test]
fn site_packages_load_from_the_environment_and_the_users_own_or_disabled_packages_win() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-site-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&scratch.0);
    let file = |path: &str, text: &str| {
        let path = scratch.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    file("site/kit/tools/commands/x.md", "X\n");
    file(
        "site/kit/skills/greeting/SKILL.md",
        "---\nname: greeting\ndescription: Greets.\n---\nHi.\n",
    );
    file("site/empty/README.md", "nothing\n");
    file("mine/tools/commands/y.md", "Y\n");
    std::fs::create_dir_all(scratch.0.join("project")).unwrap();
    let site = std::env::join_paths(
        ["kit", "missing", "", "empty"].map(|name| scratch.0.join("site").join(name)),
    );
    let site = site.unwrap();
    let settings = scratch.0.join("config/scramjet/settings.json");
    let run = |arguments: &[&str]| {
        let output = program(&binary())
            .args(arguments)
            .current_dir(scratch.0.join("project"))
            .env("SCRAMJET_PACKAGES", &site)
            .env("SCRAMJET_OFFLINE", "1")
            .env("HOME", &scratch.0)
            .env("USERPROFILE", &scratch.0)
            .env("XDG_CONFIG_HOME", scratch.0.join("config"))
            .env("XDG_DATA_HOME", scratch.0.join("data"))
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (
            output.status.success(),
            text(output.stdout),
            text(output.stderr),
        )
    };
    let native = |path: &str| match cfg!(windows) {
        true => path.replace('/', "\\"),
        false => path.to_owned(),
    };

    // Read as installed packages, marked as the site's; what cannot be read is a warning.
    let (ok, out, err) = run(&["list"]);
    assert!(ok, "{err}");
    assert!(
        out.contains(&native("tools     ~/site/kit (site)  ~/site/kit/tools")),
        "{out}"
    );
    assert!(
        out.contains(&native(" ~/site/kit/skills/greeting/SKILL.md")),
        "{out}"
    );
    assert!(
        out.contains("Those marked (site) are packages the site offers (SCRAMJET_PACKAGES)"),
        "{out}"
    );
    assert!(
        err.contains(&native("settings: SCRAMJET_PACKAGES: ~/site/missing: ")),
        "{err}"
    );
    assert!(
        err.contains(&native(
            "settings: SCRAMJET_PACKAGES: ~/site/empty holds no command set, skills or themes\n"
        )),
        "{err}"
    );

    // `remove` and `update` leave them alone, saying so.
    for reference in ["tools", "kit"] {
        let (ok, _, err) = run(&["remove", reference]);
        assert!(!ok);
        assert!(
            err.ends_with(&native(
                "~/site/kit is a package the site offers (SCRAMJET_PACKAGES), which `scramjet \
remove` leaves alone; to turn it off, add \"kit\" to disabledPackages in the settings\n"
            )),
            "{err}"
        );
    }
    let (ok, _, err) = run(&["update", "tools"]);
    assert!(!ok);
    assert!(
        err.ends_with("which `scramjet update` leaves alone; the site updates it\n"),
        "{err}"
    );
    assert!(scratch.0.join("site/kit/tools/commands/x.md").is_file());

    // A set the user installs under the name of one the site's brings is not refused, and wins;
    // removed, the site's is back.
    let mine = scratch.0.join("mine/tools");
    let (ok, out, err) = run(&["install", mine.to_str().unwrap()]);
    assert!(ok, "{out}{err}");
    let (ok, out, err) = run(&["list"]);
    assert!(ok, "{err}");
    assert!(
        out.contains(&native("tools     installed  ~/mine/tools ")),
        "{out}"
    );
    assert!(
        !out.contains("(site)") && !out.contains("greeting"),
        "{out}"
    );
    let (ok, _, err) = run(&["remove", "tools"]);
    assert!(ok, "{err}");
    assert!(run(&["list"]).1.contains("(site)"));

    // `disabledPackages` turns one off by its name or a set's it brings.
    for name in ["kit", "tools"] {
        std::fs::write(&settings, format!(r#"{{"disabledPackages": ["{name}"]}}"#)).unwrap();
        let (ok, out, err) = run(&["list"]);
        assert!(ok, "{err}");
        assert!(!out.contains("tools") && !out.contains("greeting"), "{out}");
        assert!(!err.contains("disabledPackages"), "{err}");
    }
}

#[test]
fn a_site_package_in_a_directory_named_as_a_version_takes_its_parents_name() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-site-version-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&scratch.0);
    let package = scratch.0.join("site/prov/0.7.0");
    std::fs::create_dir_all(&package).unwrap();
    std::fs::write(package.join("models.json"), "{}\n").unwrap();
    std::fs::create_dir_all(scratch.0.join("project")).unwrap();
    let settings = scratch.0.join("config/scramjet/settings.json");
    let list = || {
        let output = program(&binary())
            .arg("list")
            .current_dir(scratch.0.join("project"))
            .env("SCRAMJET_PACKAGES", &package)
            .env("SCRAMJET_OFFLINE", "1")
            .env("HOME", &scratch.0)
            .env("USERPROFILE", &scratch.0)
            .env("XDG_CONFIG_HOME", scratch.0.join("config"))
            .env("XDG_DATA_HOME", scratch.0.join("data"))
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let out = list();
    assert!(out.starts_with("prov "), "{out}");
    assert!(!out.contains("\n0.7.0 "), "{out}");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    std::fs::write(&settings, r#"{"disabledPackages": ["prov"]}"#).unwrap();
    assert!(!list().contains("(site)"));
}

#[test]
fn package_archives_are_unpacked_replace_a_package_of_the_same_name_and_are_removed() {
    if Command::new("git").arg("--version").output().is_err() {
        eprintln!("passed over: git is not here");
        return;
    }
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-archives-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&scratch.0);
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let run = |arguments: &[&str]| {
        let output = program(&binary())
            .args(arguments)
            .current_dir(&project)
            .env("HOME", &scratch.0)
            .env("USERPROFILE", &scratch.0)
            .env("XDG_CONFIG_HOME", scratch.0.join("config"))
            .env("XDG_DATA_HOME", scratch.0.join("data"))
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("SCRAMJET_OFFLINE", "1")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (
            output.status.success(),
            text(output.stdout),
            text(output.stderr),
        )
    };
    let settings = scratch.0.join("config/scramjet/settings.json");
    let packages = || {
        let text = std::fs::read_to_string(&settings).unwrap();
        serde_json::from_str::<serde_json::Value>(&text).unwrap()["packages"].clone()
    };
    let unpacked = scratch.0.join("data/scramjet/archives");
    let kit = unpacked.join("kit");
    let recorded = serde_json::json!([std::path::Path::new("~/data/scramjet/archives/kit")
        .components()
        .collect::<std::path::PathBuf>()
        .display()
        .to_string()]);

    // A package from git whose set is named kit.
    let repository = scratch.0.join("kit");
    std::fs::create_dir_all(repository.join("commands")).unwrap();
    std::fs::write(repository.join("commands/hello.md"), "Say hello\n").unwrap();
    for arguments in [
        &["init", "--quiet"][..],
        &["add", "-A"],
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.com",
            "commit",
            "--quiet",
            "-m",
            "x",
        ],
    ] {
        let done = Command::new("git")
            .arg("-C")
            .arg(&repository)
            .args(arguments)
            .output();
        assert!(done.unwrap().status.success(), "git {arguments:?}");
    }
    let url = format!(
        "file://{}{}",
        if cfg!(windows) { "/" } else { "" },
        repository.display().to_string().replace('\\', "/")
    );
    let (ok, out, err) = run(&["install", &url]);
    assert!(ok, "{out}{err}");
    let clone = match &packages()[0] {
        serde_json::Value::String(written) => written.clone(),
        other => panic!("{other}"),
    };
    assert_eq!(clone, url);

    // Its archive replaces it, the clone going, its program kept executable.
    let tarball = scratch.0.join("kit-1.0.0-x86_64-linux.tar.gz");
    {
        let gzip = flate2::write::GzEncoder::new(
            std::fs::File::create(&tarball).unwrap(),
            flate2::Compression::fast(),
        );
        let mut tar = tar::Builder::new(gzip);
        for (path, text, mode) in [
            ("commands/hello.md", "Say hello\n", 0o644),
            ("commands/bye.md", "Say bye\n", 0o644),
            ("bin/tool", "#!/bin/sh\necho tool\n", 0o755),
        ] {
            let mut header = tar::Header::new_gnu();
            header.set_size(text.len() as u64);
            header.set_mode(mode);
            header.set_cksum();
            tar.append_data(&mut header, path, text.as_bytes()).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap();
    }
    let (ok, out, err) = run(&["install", tarball.to_str().unwrap()]);
    assert!(ok, "{out}{err}");
    assert!(
        out.contains(&format!("Replaced {url} and removed its clone in ")),
        "{out}"
    );
    assert!(out.contains("Installed the package kit from "), "{out}");
    assert!(out.contains("  kit: 2 commands, 0 agents"), "{out}");
    let (_, listed, _) = run(&["list"]);
    assert!(!listed.contains(&url), "{listed}");
    let clones = scratch.0.join("data/scramjet/git/localhost");
    let left = files_under(&clones);
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(packages(), recorded);
    assert!(kit.join("commands/bye.md").is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(kit.join("bin/tool"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o111, 0o111, "{mode:o}");
    }

    // A newer zip, its files in one top directory, replaces the archive's files.
    let zipped = scratch.0.join("kit-1.1.0.zip");
    {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&zipped).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.add_directory("kit-1.1.0/", options).unwrap();
        zip.start_file("kit-1.1.0/commands/new.md", options)
            .unwrap();
        std::io::Write::write_all(&mut zip, b"Something new\n").unwrap();
        zip.finish().unwrap();
    }
    let (ok, out, err) = run(&["install", zipped.to_str().unwrap()]);
    assert!(ok, "{out}{err}");
    assert!(
        out.starts_with("Replaced the package unpacked there before\n"),
        "{out}"
    );
    assert!(out.contains("  kit: 1 command, 0 agents"), "{out}");
    assert!(kit.join("commands/new.md").is_file());
    assert!(!kit.join("commands/bye.md").exists());
    assert_eq!(packages(), recorded);

    // `update` says how a package from a file is updated.
    let (ok, out, err) = run(&["update", "kit"]);
    assert!(ok, "{out}{err}");
    assert!(out.contains("kit: installed from "), "{out}");
    assert!(
        out.contains("`scramjet install` a newer archive to update it"),
        "{out}"
    );

    // `update` naming a package from git leaves the archives alone.
    let other = scratch.0.join("other");
    let cloned = Command::new("git")
        .args(["clone", "--quiet"])
        .arg(&repository)
        .arg(&other)
        .output();
    assert!(cloned.unwrap().status.success());
    let other_url = url.replace("/kit", "/other");
    let (ok, out, err) = run(&["install", &other_url]);
    assert!(ok, "{out}{err}");
    let (ok, out, err) = run(&["update", &other_url]);
    assert!(ok, "{out}{err}");
    assert!(!out.contains("kit: installed from "), "{out}");
    let (ok, out, err) = run(&["remove", &other_url]);
    assert!(ok, "{out}{err}");

    // An archive that cannot be installed leaves what it would replace installed.
    let twice = scratch.0.join("kit-1.2.0.zip");
    {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&twice).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        for set in ["one", "two"] {
            zip.start_file(format!("kit-1.2.0/{set}/set.yaml"), options)
                .unwrap();
            std::io::Write::write_all(&mut zip, b"name: kit\n").unwrap();
            zip.start_file(format!("kit-1.2.0/{set}/commands/x.md"), options)
                .unwrap();
            std::io::Write::write_all(&mut zip, b"X\n").unwrap();
        }
        zip.finish().unwrap();
    }
    let (ok, out, err) = run(&["install", twice.to_str().unwrap()]);
    assert!(!ok, "{out}{err}");
    assert!(err.contains("holds two command sets named kit"), "{err}");
    assert!(!out.contains("Replaced"), "{out}");
    assert!(kit.join("commands/new.md").is_file());
    assert_eq!(packages(), recorded);

    // An archive with a path leading out of its folder, a link or no archive at all is refused,
    // and nothing is left of it.
    let refused = |name: &str, entry: &dyn Fn(&mut tar::Builder<Vec<u8>>)| {
        let mut tar = tar::Builder::new(Vec::new());
        entry(&mut tar);
        let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut gzip, &tar.into_inner().unwrap()).unwrap();
        let path = scratch.0.join(name);
        std::fs::write(&path, gzip.finish().unwrap()).unwrap();
        let (ok, out, err) = run(&["install", path.to_str().unwrap()]);
        assert!(!ok, "{out}{err}");
        err
    };
    let err = refused("out-1.0.tar.gz", &|tar| {
        let mut header = tar::Header::new_old();
        header.as_old_mut().name[..9].copy_from_slice(b"../escape");
        header.set_size(1);
        header.set_cksum();
        tar.append(&header, &b"x"[..]).unwrap();
    });
    assert!(
        err.contains("../escape leads out of the archive's folder"),
        "{err}"
    );
    assert!(!scratch.0.join("data/scramjet/escape").exists());
    let err = refused("link-1.0.tar.gz", &|tar| {
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(tar::EntryType::Symlink);
        header.set_size(0);
        tar.append_link(&mut header, "commands", "/").unwrap();
    });
    assert!(
        err.contains("commands is a link or a special file"),
        "{err}"
    );
    let junk = scratch.0.join("junk.zip");
    std::fs::write(&junk, "junk").unwrap();
    let (ok, _, err) = run(&["install", junk.to_str().unwrap()]);
    assert!(!ok);
    assert!(
        err.contains("junk.zip: not a .tar.gz or .zip archive"),
        "{err}"
    );
    let left: Vec<_> = std::fs::read_dir(&unpacked)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(left, ["kit"]);

    // `remove` takes it out of the settings with its files.
    let (ok, out, err) = run(&["remove", "kit"]);
    assert!(ok, "{out}{err}");
    assert!(
        out.starts_with("Removed the package and its files in "),
        "{out}"
    );
    assert!(!kit.exists());
    assert_eq!(packages(), serde_json::json!([]));

    // Packages named like the folders an archive is unpacked and swapped in are installed again.
    for name in ["raw", "old"] {
        let path = scratch.0.join(format!("{name}.zip"));
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file(format!("{name}/commands/x.md"), options)
            .unwrap();
        std::io::Write::write_all(&mut zip, b"X\n").unwrap();
        zip.finish().unwrap();
        for _ in 0..2 {
            let (ok, out, err) = run(&["install", path.to_str().unwrap()]);
            assert!(ok, "{out}{err}");
        }
        let (ok, out, err) = run(&["remove", name]);
        assert!(ok, "{out}{err}");
    }
}

#[test]
#[cfg(unix)]
/// The agent's commands start through its `__setsid` helper, which `Command` starts with
/// `posix_spawn` rather than a fork of the agent: each is a session of its own, with no
/// terminal to ask on, its process group the one a cancellation kills.
fn the_agents_commands_run_in_sessions_of_their_own() {
    let binary = &binary();
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-setsid-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let config = scratch.0.join("config");
    std::fs::create_dir_all(config.join("scramjet")).unwrap();
    let (port, bodies) = serve_bash_call(
        "echo \"sid=$(python3 -c 'import os, sys; print(os.getsid(int(sys.argv[1])))' $$) \
pgid=$(ps -o pgid= -p $$ | tr -d ' ') \
pid=$$ parent=$(basename \"$(ps -o comm= -p $PPID)\")\"",
    );
    let models = serde_json::json!({"providers": {"test": {
        "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
        "models": [{"id": "claude-test"}],
    }}});
    std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
    let settings = serde_json::json!({"hideCredentials": "never"});
    std::fs::write(config.join("scramjet/settings.json"), settings.to_string()).unwrap();
    let output = program(binary)
        .args(["--retries", "0", "--no-session", "-p", "hi"])
        .current_dir(&project)
        .env("XDG_STATE_HOME", scratch.0.join("state"))
        .env("XDG_CONFIG_HOME", &config)
        .env("SCRAMJET_CACHE", scratch.0.join("cache"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let _first = bodies.recv_timeout(Duration::from_secs(20)).unwrap();
    let second = bodies.recv_timeout(Duration::from_secs(20)).unwrap();
    let second: serde_json::Value = serde_json::from_str(&second).unwrap();
    let result = second["messages"].as_array().unwrap().last().unwrap()["content"][0].clone();
    let text = result["content"].to_string();
    let field = |name: &str| {
        let start = text.find(&format!("{name}=")).unwrap() + name.len() + 1;
        text[start..]
            .split([' ', '\\', '"'])
            .next()
            .unwrap()
            .to_owned()
    };
    assert_eq!(field("sid"), field("pid"), "{text}");
    assert_eq!(field("pgid"), field("pid"), "{text}");
    assert_eq!(field("parent"), "scramjet", "{text}");
}

#[test]
#[cfg(unix)]
fn max_turns_stops_the_run_before_a_request_past_the_limit() {
    let binary = &binary();
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-max-turns-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let config = scratch.0.join("config");
    std::fs::create_dir_all(config.join("scramjet")).unwrap();
    // Each reply calls bash again, so only the limit ends the run.
    let call = call_events(
        "bash",
        serde_json::json!({"command": "echo ran >> ran.txt"}),
    );
    let (port, bodies) = serve_events(vec![call[0].clone()]);
    let models = serde_json::json!({"providers": {"test": {
        "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
        "models": [{"id": "claude-test"}],
    }}});
    std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
    let output = program(binary)
        .args([
            "--retries",
            "0",
            "--no-session",
            "--max-turns",
            "2",
            "-p",
            "hi",
            "again",
        ])
        .current_dir(&project)
        .env("XDG_STATE_HOME", scratch.0.join("state"))
        .env("XDG_CONFIG_HOME", &config)
        .env("SCRAMJET_CACHE", scratch.0.join("cache"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("reached max turns (2)"), "{stderr}");
    // The last reply's call ran; the second message was not sent.
    let ran = std::fs::read_to_string(project.join("ran.txt")).unwrap();
    assert_eq!(ran, "ran\nran\n");
    assert_eq!(bodies.try_iter().count(), 2);
}

#[test]
#[cfg(unix)]
fn max_budget_stops_the_run_before_a_request_once_it_is_spent() {
    let binary = &binary();
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-max-budget-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let config = scratch.0.join("config");
    std::fs::create_dir_all(config.join("scramjet")).unwrap();
    // Each reply calls bash again, so only the budget ends the run; each costs $1 (4 output
    // tokens at $250,000 a million) on the priced model, and is not known on the other.
    let call = call_events(
        "bash",
        serde_json::json!({"command": "echo ran >> ran.txt"}),
    );
    let (port, bodies) = serve_events(vec![call[0].clone()]);
    let models = serde_json::json!({"providers": {"test": {
        "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
        "models": [
            {"id": "claude-priced", "cost": {"input": 0, "output": 250000}},
            {"id": "claude-unpriced"},
        ],
    }}});
    std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
    let run = |model: &str, messages: &[&str]| {
        let _ = std::fs::remove_file(project.join("ran.txt"));
        let output = program(binary)
            .args(["--retries", "0", "--no-session", "--model", model])
            .args(["--max-budget-usd", "1.5", "--output-format", "json"])
            .arg("-p")
            .args(messages)
            .current_dir(&project)
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("XDG_CONFIG_HOME", &config)
            .env("SCRAMJET_CACHE", scratch.0.join("cache"))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stdout = String::from_utf8(output.stdout).unwrap();
        let result: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        let ran = std::fs::read_to_string(project.join("ran.txt")).unwrap_or_default();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        (
            output.status.code(),
            result,
            ran,
            bodies.try_iter().count(),
            stderr,
        )
    };
    // $1 spent is under the budget, $2 is past it: the second reply's call runs, then the run
    // stops before a third request and the second message.
    let (code, result, ran, requests, stderr) = run("claude-priced", &["hi", "again"]);
    assert_eq!(code, Some(1), "{stderr}");
    assert_eq!(result["subtype"], "error_max_budget_usd", "{result}");
    assert_eq!(result["is_error"], true);
    let error = "reached max budget ($1.5): --max-budget-usd allows no more";
    assert_eq!(result["errors"][0], error);
    assert_eq!(result["total_cost_usd"], 2.0);
    assert_eq!((ran.as_str(), requests), ("ran\nran\n", 2));
    assert!(!stderr.contains("not known"), "{stderr}");
    // Responses of unknown cost are not counted, and the notice says so once; --max-turns
    // ends this run.
    let (code, result, ran, requests, stderr) = run("claude-unpriced", &["--max-turns", "3", "hi"]);
    assert_eq!(code, Some(1), "{stderr}");
    assert_eq!(result["subtype"], "error_max_turns", "{result}");
    assert_eq!((ran.as_str(), requests), ("ran\nran\nran\n", 3));
    let notice =
        "--max-budget-usd: the cost of some responses of test/claude-unpriced is not known";
    assert_eq!(stderr.matches(notice).count(), 1, "{stderr}");
}

#[test]
#[cfg(unix)]
fn output_format_json_prints_the_runs_result_as_one_object() {
    let binary = &binary();
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-output-json-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let config = scratch.0.join("config");
    std::fs::create_dir_all(config.join("scramjet")).unwrap();
    // A call, then "Done.", in turn.
    let (port, _bodies) = serve_bash_call("echo ran >> ran.txt");
    let models = serde_json::json!({"providers": {"test": {
        "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
        "models": [{"id": "claude-test"}],
    }}});
    std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
    let run = |arguments: &[&str]| {
        let output = program(binary)
            .args([
                "--retries",
                "0",
                "--no-session",
                "--output-format",
                "json",
                "-p",
            ])
            .args(arguments)
            .current_dir(&project)
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("XDG_CONFIG_HOME", &config)
            .env("SCRAMJET_CACHE", scratch.0.join("cache"))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stdout = String::from_utf8(output.stdout).unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        assert_eq!(stdout.lines().count(), 1, "{stdout}\n{stderr}");
        let result: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        (output.status.code(), result, stderr)
    };
    let (code, result, stderr) = run(&["hi"]);
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(result["type"], "result");
    assert_eq!(result["subtype"], "success");
    assert_eq!(result["is_error"], false);
    assert_eq!(result["result"], "Done.");
    assert_eq!(result["num_turns"], 2);
    assert!(
        result["session_id"]
            .as_str()
            .is_some_and(|id| !id.is_empty())
    );
    assert!(result["duration_ms"].is_u64());
    assert!(result["total_cost_usd"].is_number());
    assert_eq!(result["usage"]["input_tokens"], 6);
    assert_eq!(result["usage"]["output_tokens"], 8);
    assert!(result.get("errors").is_none());
    // The reply shows on stderr, with the call.
    assert!(stderr.contains("Done."), "{stderr}");
    let (code, result, stderr) = run(&["--max-turns", "1", "again"]);
    assert_eq!(code, Some(1), "{stderr}");
    assert_eq!(result["subtype"], "error_max_turns");
    assert_eq!(result["is_error"], true);
    assert_eq!(result["num_turns"], 1);
    assert!(result.get("result").is_none());
    let error = result["errors"][0].as_str().unwrap();
    assert!(error.starts_with("reached max turns (1)"), "{error}");
    let ran = std::fs::read_to_string(project.join("ran.txt")).unwrap();
    assert_eq!(ran, "ran\nran\n");
}

#[test]
#[cfg(unix)]
fn output_format_stream_json_prints_a_line_per_message_then_the_result() {
    let binary = &binary();
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-stream-json-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let config = scratch.0.join("config");
    std::fs::create_dir_all(config.join("scramjet")).unwrap();
    let (port, _bodies) = serve_bash_call("echo ran");
    let models = serde_json::json!({"providers": {"test": {
        "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
        "models": [{"id": "claude-test"}],
    }}});
    std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
    let output = program(binary)
        .args(["--retries", "0", "--no-session"])
        .args(["--output-format", "stream-json", "--verbose", "-p", "hi"])
        .current_dir(&project)
        .env("XDG_STATE_HOME", scratch.0.join("state"))
        .env("XDG_CONFIG_HOME", &config)
        .env("SCRAMJET_CACHE", scratch.0.join("cache"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{stderr}");
    let lines: Vec<serde_json::Value> = (stdout.lines())
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let kinds: Vec<_> = lines
        .iter()
        .map(|line| line["type"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        ["system", "assistant", "user", "assistant", "result"],
        "{stdout}"
    );
    let (init, session) = (&lines[0], &lines[4]["session_id"]);
    assert_eq!(init["subtype"], "init");
    assert_eq!(init["model"], "test/claude-test");
    assert_eq!(&init["session_id"], session);
    assert!(
        init["tools"].as_array().unwrap().contains(&"bash".into()),
        "{init}"
    );
    let call = &lines[1]["message"]["content"][0];
    assert_eq!(call["type"], "tool_use");
    assert_eq!(call["name"], "bash");
    assert_eq!(call["input"]["command"], "echo ran");
    let result = &lines[2]["message"]["content"][0];
    assert_eq!(result["type"], "tool_result");
    assert_eq!(result["tool_use_id"], call["id"]);
    assert_eq!(result["is_error"], false);
    assert!(
        result["content"].as_str().unwrap().contains("ran"),
        "{result}"
    );
    let text = &lines[3]["message"]["content"][0];
    assert_eq!(*text, serde_json::json!({"type": "text", "text": "Done."}));
    assert!(
        lines[1..4]
            .iter()
            .all(|line| &line["session_id"] == session)
    );
    assert_eq!(lines[4]["subtype"], "success");
    assert_eq!(lines[4]["result"], "Done.");
}

#[test]
#[cfg(unix)]
fn shell_path_and_shell_command_prefix_run_the_agents_commands() {
    let binary = &binary();
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-shell-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let config = scratch.0.join("config");
    std::fs::create_dir_all(config.join("scramjet")).unwrap();
    let (port, bodies) = serve_bash_call("greet");
    let models = serde_json::json!({"providers": {"test": {
        "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
        "models": [{"id": "claude-test"}],
    }}});
    std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
    let marker = scratch.0.join("ran");
    let shell = scratch.0.join("shell");
    let script = format!(
        "#!/bin/sh\necho \"$@\" > '{}'\nexec bash \"$@\"\n",
        marker.display()
    );
    std::fs::write(&shell, script).unwrap();
    std::fs::set_permissions(&shell, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let run = |settings: serde_json::Value| {
        let file = config.join("scramjet/settings.json");
        std::fs::write(file, settings.to_string()).unwrap();
        let output = program(binary)
            .args(["--retries", "0", "--no-session", "-p", "hi"])
            .current_dir(&project)
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("XDG_CONFIG_HOME", &config)
            .env("SCRAMJET_CACHE", scratch.0.join("cache"))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(output.status.success(), "{stderr}");
        let _first = bodies.recv_timeout(Duration::from_secs(20)).unwrap();
        let second = bodies.recv_timeout(Duration::from_secs(20)).unwrap();
        let second: serde_json::Value = serde_json::from_str(&second).unwrap();
        let messages = second["messages"].as_array().unwrap();
        let result = &messages.last().unwrap()["content"][0];
        assert_eq!(result["type"], "tool_result", "{second}");
        (result["content"].to_string(), stderr)
    };
    let prefix = "shopt -s expand_aliases\nalias greet='echo hello from the prefix'";
    // In a turn nobody watches, the commands run with the credential stores hidden; without.
    for hide in ["unattended", "never"] {
        let _ = std::fs::remove_file(&marker);
        let (result, stderr) = run(serde_json::json!({
            "shellPath": shell, "shellCommandPrefix": prefix, "hideCredentials": hide,
        }));
        if hide == "unattended" && result.contains("bwrap") {
            eprintln!("passed over with the stores hidden: {result}");
            continue;
        }
        assert!(
            result.contains("hello from the prefix"),
            "{result} {stderr}"
        );
        let ran = std::fs::read_to_string(&marker).unwrap();
        assert!(ran.starts_with("-c "), "{ran}");
    }
    // In the sandbox, whose /tmp is its own, so that the scratch shell is not there.
    let (result, stderr) = run(serde_json::json!({
        "shellPath": "/bin/bash", "shellCommandPrefix": prefix, "sandbox": "workspace-write",
    }));
    if result.contains("bwrap") || stderr.contains("bwrap") {
        eprintln!("passed over in the sandbox: {result} {stderr}");
    } else {
        assert!(
            result.contains("hello from the prefix"),
            "{result} {stderr}"
        );
    }
    // A shellPath that is not there is said in the call's result.
    let (result, _) = run(serde_json::json!({
        "shellPath": scratch.0.join("missing"), "hideCredentials": "never",
    }));
    assert!(
        result.contains("shellPath") && result.contains("is not a file"),
        "{result}"
    );
    let (result, stderr) = run(serde_json::json!({"shellPath": 7, "hideCredentials": "never"}));
    assert!(result.contains("command not found"), "{result}");
    assert!(
        stderr.contains("shellPath must be a program; ignored"),
        "{stderr}"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn the_settings_launcher_starts_the_sandbox_in_bubblewraps_place() {
    use std::os::unix::fs::PermissionsExt;
    let binary = &binary();
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-launcher-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let config = scratch.0.join("config");
    std::fs::create_dir_all(config.join("scramjet")).unwrap();
    let log = scratch.0.join("launched");
    let wrapper = config.join("scramjet/wrap-bwrap");
    let script = format!(
        "#!/bin/sh\necho \"$@\" >> '{}'\nexec bwrap \"$@\"\n",
        log.display()
    );
    std::fs::write(&wrapper, script).unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let run = |launcher: &str| {
        let (port, bodies) = serve_call("bash", serde_json::json!({"command": "echo inside"}));
        let models = serde_json::json!({"providers": {"test": {
            "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
            "models": [{"id": "claude-test"}],
        }}});
        std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
        let settings = serde_json::json!({"sandbox": {"mode": "read-only", "launcher": launcher}});
        std::fs::write(config.join("scramjet/settings.json"), settings.to_string()).unwrap();
        let output = program(binary)
            .args(["--retries", "0", "--no-session", "-p", "hi"])
            .current_dir(&project)
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("XDG_CONFIG_HOME", &config)
            .env("SCRAMJET_CACHE", scratch.0.join("cache"))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        let second = (output.status.success())
            .then(|| bodies.recv_timeout(Duration::from_secs(20)).unwrap())
            .map(|_| bodies.recv_timeout(Duration::from_secs(20)).unwrap());
        (output.status.success(), second, stderr)
    };
    let (ok, missing, stderr) = run("no-such-launcher");
    assert!(!ok && missing.is_none(), "{stderr}");
    assert!(stderr.contains("cannot start no-such-launcher"), "{stderr}");
    // Relative to the settings file, as its other paths.
    let (ok, second, stderr) = run("./wrap-bwrap");
    if stderr.contains("bwrap failed") || stderr.contains("wrap-bwrap failed") {
        eprintln!("passed over without bubblewrap: {stderr}");
        return;
    }
    assert!(ok, "{stderr}");
    let second: serde_json::Value = serde_json::from_str(&second.unwrap()).unwrap();
    let messages = second["messages"].as_array().unwrap();
    let result = messages.last().unwrap()["content"][0]["content"].to_string();
    assert!(result.contains("inside"), "{result}");
    let launched = std::fs::read_to_string(&log).unwrap();
    // The check that the sandbox starts, then the command, in the project.
    let chdir = format!("--chdir {} --", project.display());
    assert_eq!(launched.lines().count(), 2, "{launched}");
    assert!(
        launched
            .lines()
            .all(|line| line.starts_with("--unshare-all")),
        "{launched}"
    );
    assert!(
        launched.lines().nth(1).unwrap().contains(&chdir),
        "{launched}"
    );
}

#[test]
fn the_settings_sandbox_hides_what_deny_read_names_but_allow_read_and_writes_where_allow_write_says()
 {
    let binary = &binary();
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-deny-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(project.join("private/shared")).unwrap();
    std::fs::write(project.join("private/plan.md"), "PRIVATE-plan\n").unwrap();
    std::fs::write(project.join("private/shared/ok.md"), "SHARED-ok\n").unwrap();
    std::fs::write(project.join("a.txt"), "plain\n").unwrap();
    let always = scratch.0.join("always");
    std::fs::create_dir_all(&always).unwrap();
    let config = scratch.0.join("config");
    std::fs::create_dir_all(config.join("scramjet")).unwrap();
    let run = |name: &str, input: serde_json::Value, sandbox: serde_json::Value| {
        let (port, bodies) = serve_call(name, input);
        let models = serde_json::json!({"providers": {"test": {
            "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
            "models": [{"id": "claude-test"}],
        }}});
        std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
        let settings = serde_json::json!({"hideCredentials": "unattended", "sandbox": sandbox});
        std::fs::write(config.join("scramjet/settings.json"), settings.to_string()).unwrap();
        let output = program(binary)
            .args(["--retries", "0", "--no-session", "-p", "hi"])
            .current_dir(&project)
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("XDG_CONFIG_HOME", &config)
            .env("SCRAMJET_CACHE", scratch.0.join("cache"))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(output.status.success(), "{stderr}");
        let _first = bodies.recv_timeout(Duration::from_secs(20)).unwrap();
        let second = bodies.recv_timeout(Duration::from_secs(20)).unwrap();
        let second: serde_json::Value = serde_json::from_str(&second).unwrap();
        let messages = second["messages"].as_array().unwrap();
        let result = &messages.last().unwrap()["content"][0];
        assert_eq!(result["type"], "tool_result", "{second}");
        (result["content"].to_string(), stderr)
    };
    let filesystem = serde_json::json!({"denyRead": [project.join("private")],
        "allowRead": [project.join("private/shared")]});
    let denied = serde_json::json!({"filesystem": filesystem});
    let (result, stderr) = run(
        "read",
        serde_json::json!({"path": "private/plan.md"}),
        denied.clone(),
    );
    assert!(
        result.contains("hidden by the user's settings (sandbox.filesystem.denyRead)"),
        "{result} {stderr}"
    );
    let (result, stderr) = run(
        "read",
        serde_json::json!({"path": "private/shared/ok.md"}),
        denied.clone(),
    );
    assert!(result.contains("SHARED-ok"), "{result} {stderr}");
    let (result, stderr) = run(
        "grep",
        serde_json::json!({"pattern": "SHARED|PRIVATE"}),
        denied.clone(),
    );
    assert!(result.contains("SHARED-ok"), "{result} {stderr}");
    assert!(!result.contains("PRIVATE"), "{result}");
    // Windows hides nothing from commands.
    if cfg!(windows) {
        return;
    }
    let script = "cat a.txt; ls -A private; cat private/plan.md private/shared/ok.md; echo done";
    let (result, stderr) = run("bash", serde_json::json!({"command": script}), denied);
    if result.contains("bwrap") {
        eprintln!("passed over with the stores hidden: {result}");
        return;
    }
    assert!(
        result.contains("plain") && result.contains("done"),
        "{result} {stderr}"
    );
    assert!(!result.contains("PRIVATE"), "{result}");
    assert!(result.contains("SHARED-ok"), "{result}");
    let write = format!(
        "echo kept > '{}/f' && echo kept > private/shared/g && echo wrote",
        always.display()
    );
    let mut filesystem = filesystem;
    filesystem["allowWrite"] = serde_json::json!([always]);
    let sandbox = serde_json::json!({"mode": "workspace-write", "filesystem": filesystem});
    let (result, stderr) = run("bash", serde_json::json!({"command": write}), sandbox);
    assert!(result.contains("wrote"), "{result} {stderr}");
    assert_eq!(std::fs::read_to_string(always.join("f")).unwrap(), "kept\n");
    let reopened = project.join("private/shared/g");
    assert_eq!(std::fs::read_to_string(reopened).unwrap(), "kept\n");
    // The project and a writable root in a denied directory stay readable, the rest hidden.
    std::fs::write(scratch.0.join("other.md"), "PRIVATE-other\n").unwrap();
    let around = serde_json::json!({"mode": "workspace-write",
        "filesystem": {"denyRead": [scratch.0], "allowWrite": [always]}});
    let script = "cat a.txt ../always/f; ls -A ..; cat ../other.md; echo done";
    let (result, stderr) = run(
        "bash",
        serde_json::json!({"command": script}),
        around.clone(),
    );
    // Seatbelt refuses to list a hidden directory at all.
    let listed = match cfg!(target_os = "macos") {
        true => "",
        false => r"always\nproject\n",
    };
    assert!(
        result.contains(&format!(r"plain\nkept\n{listed}")) && result.contains("done"),
        "{result} {stderr}"
    );
    assert!(!result.contains("PRIVATE"), "{result}");
    let (result, stderr) = run("read", serde_json::json!({"path": "a.txt"}), around.clone());
    assert!(result.contains("plain"), "{result} {stderr}");
    let (result, stderr) = run("read", serde_json::json!({"path": "../other.md"}), around);
    assert!(
        result.contains("sandbox.filesystem.denyRead"),
        "{result} {stderr}"
    );
}

#[test]
#[cfg(unix)]
fn subagents_take_the_main_agents_hidden_paths_and_their_own_network_from_the_settings() {
    let binary = &binary();
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-children-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(project.join("private")).unwrap();
    std::fs::write(project.join("private/plan.md"), "PRIVATE-plan\n").unwrap();
    let config = scratch.0.join("config");
    let agents = config.join("scramjet/agents");
    std::fs::create_dir_all(&agents).unwrap();
    let agent = "---\nname: helper\ndescription: Helps.\ntools: Read, Bash\n---\n\nHelp.\n";
    std::fs::write(agents.join("helper.md"), agent).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let target = listener.local_addr().unwrap().port();
    // What the child's command prints differs from its text, which its next request repeats.
    let script = format!(
        "cat private/plan.md; (exec 3<>/dev/tcp/127.0.0.1/{target}) 2>/dev/null \
         && echo NET-$((1+1)) || echo OFF-$((2+2))"
    );
    let run = |sandbox: serde_json::Value| {
        let task = serde_json::json!({"agent": "helper", "task": "look"});
        let mut replies = call_events("subagent", task);
        let child = call_events("bash", serde_json::json!({"command": script}));
        replies.splice(1..1, child);
        let (port, bodies) = serve_events(replies);
        let models = serde_json::json!({"providers": {"test": {
            "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
            "models": [{"id": "claude-test"}],
        }}});
        std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
        let settings = serde_json::json!({"sandbox": sandbox});
        std::fs::write(config.join("scramjet/settings.json"), settings.to_string()).unwrap();
        let output = program(binary)
            .args(["--retries", "0", "--no-session", "-p", "hi"])
            .current_dir(&project)
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("XDG_CONFIG_HOME", &config)
            .env("SCRAMJET_CACHE", scratch.0.join("cache"))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(output.status.success(), "{stderr}");
        let mut bodies = (0..4).map(|_| bodies.recv_timeout(Duration::from_secs(20)).unwrap());
        let child: Vec<String> = bodies.by_ref().skip(1).take(2).collect();
        (child[0].clone(), child[1].clone(), stderr)
    };
    let hidden = serde_json::json!([project.join("private")]);
    let (asked, answered, stderr) = run(serde_json::json!({"filesystem": {"denyRead": hidden},
        "subagents": {"network": true}}));
    assert!(
        asked.contains("read-only sandbox with network access"),
        "{asked}"
    );
    assert!(answered.contains("NET-2"), "{answered} {stderr}");
    assert!(!answered.contains("PRIVATE"), "{answered}");
    // Their own list replaces the main agent's; the network stays off by default, and an agent
    // listing no write or edit stays read-only where subagents may write.
    let (asked, answered, stderr) = run(serde_json::json!({"filesystem": {"denyRead": hidden},
        "subagents": {"filesystem": {"denyRead": []}, "mode": "workspace-write"}}));
    assert!(
        asked.contains("read-only sandbox without network"),
        "{asked}"
    );
    assert!(answered.contains("OFF-4"), "{answered} {stderr}");
    assert!(answered.contains("PRIVATE-plan"), "{answered}");
    assert!(!stderr.contains("sandbox.subagents"), "{stderr}");
}

#[test]
#[cfg(unix)]
fn subagents_reach_keeps_the_main_agents_writable_roots() {
    let binary = &binary();
    // Not under /tmp, which the sandbox replaces: under /home, which the reach hides.
    let scratch = Scratch(
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("scramjet-cli-child-reach-{}", std::process::id())),
    );
    let (project, home) = (scratch.0.join("project"), scratch.0.join("home"));
    let (extra, other) = (home.join("extra"), home.join("other"));
    for directory in [&project, &extra, &other] {
        std::fs::create_dir_all(directory).unwrap();
    }
    std::fs::write(extra.join("note.md"), "EXTRA-note\n").unwrap();
    std::fs::write(other.join("note.md"), "OTHER-note\n").unwrap();
    let config = scratch.0.join("config");
    let agents = config.join("scramjet/agents");
    std::fs::create_dir_all(&agents).unwrap();
    let agent = "---\nname: helper\ndescription: Helps.\ntools: Read, Bash\n---\n\nHelp.\n";
    std::fs::write(agents.join("helper.md"), agent).unwrap();
    let script = format!(
        "cat {} {} 2>&1; echo DONE-$((1+1))",
        extra.join("note.md").display(),
        other.join("note.md").display()
    );
    let task = serde_json::json!({"agent": "helper", "task": "look"});
    let mut replies = call_events("subagent", task);
    replies.splice(
        1..1,
        call_events("bash", serde_json::json!({"command": script})),
    );
    let (port, bodies) = serve_events(replies);
    let models = serde_json::json!({"providers": {"test": {
        "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
        "models": [{"id": "claude-test"}],
    }}});
    std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
    let settings = serde_json::json!({
        "blockReadsOutsideWorkingDirectories": true,
        "sandbox": {"mode": "workspace-write", "filesystem": {"allowWrite": [extra]}},
    });
    std::fs::write(config.join("scramjet/settings.json"), settings.to_string()).unwrap();
    let output = program(binary)
        .args(["--retries", "0", "--no-session", "-p", "hi"])
        .current_dir(&project)
        .env("HOME", &home)
        .env("XDG_STATE_HOME", scratch.0.join("state"))
        .env("XDG_CONFIG_HOME", &config)
        .env("SCRAMJET_CACHE", scratch.0.join("cache"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{stderr}");
    let mut bodies = (0..4).map(|_| bodies.recv_timeout(Duration::from_secs(20)).unwrap());
    let answered = bodies.nth(2).unwrap();
    assert!(answered.contains("DONE-2"), "{answered} {stderr}");
    assert!(answered.contains("EXTRA-note"), "{answered}");
    assert!(!answered.contains("OTHER-note"), "{answered}");
}

#[test]
fn the_file_tools_keep_to_the_reach_without_a_sandbox() {
    let binary = &binary();
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-file-reach-{}", std::process::id())),
    );
    let home = scratch.0.join("home");
    let (project, other) = (home.join("project"), home.join("other"));
    for directory in [&project, &other] {
        std::fs::create_dir_all(directory).unwrap();
    }
    std::fs::write(project.join("kept.md"), "MARK-kept\n").unwrap();
    std::fs::write(other.join("away.md"), "MARK-away\n").unwrap();
    let config = scratch.0.join("config");
    std::fs::create_dir_all(config.join("scramjet")).unwrap();
    let mut replies = call_events("grep", serde_json::json!({"pattern": "MARK", "path": home}));
    replies.splice(
        1..1,
        call_events(
            "find",
            serde_json::json!({"pattern": "*.md", "path": other}),
        ),
    );
    replies.remove(2);
    let (port, bodies) = serve_events(replies);
    let models = serde_json::json!({"providers": {"test": {
        "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
        "models": [{"id": "claude-test"}],
    }}});
    std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
    let settings = serde_json::json!({"blockReadsOutsideWorkingDirectories": true});
    std::fs::write(config.join("scramjet/settings.json"), settings.to_string()).unwrap();
    let output = program(binary)
        .args(["--retries", "0", "--no-session", "-p", "hi"])
        .current_dir(&project)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("XDG_STATE_HOME", scratch.0.join("state"))
        .env("XDG_CONFIG_HOME", &config)
        .env("SCRAMJET_CACHE", scratch.0.join("cache"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{stderr}");
    assert!(!stderr.contains("not hidden"), "{stderr}");
    let mut bodies = (0..3).map(|_| bodies.recv_timeout(Duration::from_secs(20)).unwrap());
    let refused = "outside the project, which the user's settings keep from the agent";
    let found = bodies.nth(1).unwrap();
    assert!(found.contains(refused), "{found}");
    assert!(!found.contains("MARK-away"), "{found}");
    let listed = bodies.next().unwrap();
    assert_eq!(listed.matches(refused).count(), 2, "{listed}");
    assert!(!listed.contains("away.md"), "{listed}");
}

/// Also in a linked worktree of a repository outside the project, with the state directory in
/// the hidden home directory, which holds the own tmux servers' sockets, and with the credential
/// variables, which hideCredentials (`never` by default) leaves.
#[test]
#[cfg(target_os = "linux")]
fn commands_keep_to_the_reach_without_a_sandbox_and_write_as_they_are() {
    let binary = &binary();
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-bash-reach-{}", std::process::id())),
    );
    let home = scratch.0.join("home");
    let (main, project, other) = (home.join("main"), home.join("project"), home.join("other"));
    for directory in [&main, &other] {
        std::fs::create_dir_all(directory).unwrap();
    }
    std::fs::write(other.join("away.md"), "MARK-away\n").unwrap();
    let git = |arguments: &[&str]| {
        let output = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t", "-C"])
            .arg(&main)
            .args(arguments)
            .env("HOME", &home)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    };
    git(&["init", "-q"]);
    git(&["commit", "-q", "--allow-empty", "-m", "first"]);
    git(&[
        "worktree",
        "add",
        "-q",
        "-b",
        "wt",
        project.to_str().unwrap(),
    ]);
    let config = scratch.0.join("config");
    std::fs::create_dir_all(config.join("scramjet")).unwrap();
    let script = "cat ../other/away.md; ls -A .. | wc -l; echo made > made.txt; \
        git status --short --branch | head -1; echo VAR-$SCRAMJET_TEST_TOKEN; \
        tmux -L scramjet-probe new-session -d 'sleep 5' && echo TMUX-OK; \
        tmux -L scramjet-probe kill-server; echo DONE-$((1+1))";
    let (port, bodies) = serve_call("bash", serde_json::json!({"command": script}));
    let models = serde_json::json!({"providers": {"test": {
        "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
        "models": [{"id": "claude-test"}],
    }}});
    std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
    let settings = serde_json::json!({"blockReadsOutsideWorkingDirectories": true});
    std::fs::write(config.join("scramjet/settings.json"), settings.to_string()).unwrap();
    let output = program(binary)
        .args(["--retries", "0", "--no-session", "-p", "hi"])
        .current_dir(&project)
        .env("HOME", &home)
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_CONFIG_HOME", &config)
        .env("SCRAMJET_CACHE", scratch.0.join("cache"))
        .env("SCRAMJET_TEST_TOKEN", "shown")
        .env_remove("TMUX_TMPDIR")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{stderr}");
    let answered = (0..2)
        .map(|_| bodies.recv_timeout(Duration::from_secs(20)).unwrap())
        .nth(1)
        .unwrap();
    assert!(answered.contains("DONE-2"), "{answered} {stderr}");
    assert!(!answered.contains("MARK-away"), "{answered}");
    // The home directory shows only the project, the worktree's repository and the state
    // directory.
    assert!(answered.contains("\\n3\\n## wt\\n"), "{answered}");
    assert!(answered.contains("VAR-shown"), "{answered}");
    let tmux = Command::new("tmux").arg("-V").output();
    if tmux.is_ok_and(|output| output.status.success()) {
        assert!(answered.contains("TMUX-OK"), "{answered}");
    }
    assert!(!answered.contains("hideCredentials"), "{answered}");
    assert_eq!(
        std::fs::read_to_string(project.join("made.txt")).unwrap(),
        "made\n"
    );
}

/// `sandbox.network` false keeps commands off the network with no sandbox too, said at start.
#[test]
#[cfg(target_os = "linux")]
fn commands_stay_off_the_network_without_a_sandbox_when_the_settings_say() {
    let binary = &binary();
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-offline-{}", std::process::id())));
    let (home, config) = (scratch.0.join("home"), scratch.0.join("config"));
    let project = home.join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(config.join("scramjet")).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let probe = listener.local_addr().unwrap().port();
    let script = format!(
        "(exec 3<>/dev/tcp/127.0.0.1/{probe}) 2>/dev/null && echo CONNECTED || echo OFFLINE; \
         echo made > made.txt"
    );
    let (port, bodies) = serve_call("bash", serde_json::json!({"command": script}));
    let models = serde_json::json!({"providers": {"test": {
        "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
        "models": [{"id": "claude-test"}],
    }}});
    std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
    let settings = serde_json::json!({"sandbox": {"mode": "off", "network": false}});
    std::fs::write(config.join("scramjet/settings.json"), settings.to_string()).unwrap();
    let output = program(binary)
        .args(["--retries", "0", "--no-session", "-p", "hi"])
        .current_dir(&project)
        .env("HOME", &home)
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_CONFIG_HOME", &config)
        .env("SCRAMJET_CACHE", scratch.0.join("cache"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{stderr}");
    assert!(
        stderr.contains("Commands run off the network: sandbox.network is false"),
        "{stderr}"
    );
    let answered = (0..2)
        .map(|_| bodies.recv_timeout(Duration::from_secs(20)).unwrap())
        .nth(1)
        .unwrap();
    assert!(answered.contains("OFFLINE"), "{answered} {stderr}");
    assert!(answered.contains("The commands you run have no network."));
    assert_eq!(
        std::fs::read_to_string(project.join("made.txt")).unwrap(),
        "made\n"
    );
}

/// allowWrite's directories and `--add-dir`'s, which the reach would hide, are re-opened.
#[test]
#[cfg(target_os = "linux")]
fn the_writable_directories_stay_writable_to_commands_without_a_sandbox() {
    let binary = &binary();
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-bash-written-{}", std::process::id())),
    );
    let home = scratch.0.join("home");
    let [project, cache, added, other] =
        ["project", "cache", "added", "other"].map(|name| home.join(name));
    for directory in [&project, &cache, &added, &other] {
        std::fs::create_dir_all(directory).unwrap();
    }
    let config = scratch.0.join("config");
    std::fs::create_dir_all(config.join("scramjet")).unwrap();
    let script = "echo c > ../cache/c.txt; echo a > ../added/a.txt; echo o > ../other/o.txt; \
        ls -A .. | sort | tr '\\n' ' '; echo DONE-$((1+1))";
    let (port, bodies) = serve_call("bash", serde_json::json!({"command": script}));
    let models = serde_json::json!({"providers": {"test": {
        "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
        "models": [{"id": "claude-test"}],
    }}});
    std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
    let settings = serde_json::json!({
        "blockReadsOutsideWorkingDirectories": true,
        "sandbox": {"filesystem": {"allowWrite": [cache]}},
    });
    std::fs::write(config.join("scramjet/settings.json"), settings.to_string()).unwrap();
    let output = program(binary)
        .args(["--retries", "0", "--no-session", "-p", "hi", "--add-dir"])
        .arg(&added)
        .current_dir(&project)
        .env("HOME", &home)
        .env("XDG_STATE_HOME", scratch.0.join("state"))
        .env("XDG_CONFIG_HOME", &config)
        .env("SCRAMJET_CACHE", scratch.0.join("cache"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{stderr}");
    assert!(!stderr.contains("--add-dir"), "{stderr}");
    let answered = (0..2)
        .map(|_| bodies.recv_timeout(Duration::from_secs(20)).unwrap())
        .nth(1)
        .unwrap();
    assert!(answered.contains("DONE-2"), "{answered} {stderr}");
    // The home directory shows the project and the two granted directories, not `other`.
    assert!(
        answered.contains("added cache project DONE-2"),
        "{answered}"
    );
    assert_eq!(std::fs::read_to_string(cache.join("c.txt")).unwrap(), "c\n");
    assert_eq!(std::fs::read_to_string(added.join("a.txt")).unwrap(), "a\n");
    assert!(!other.join("o.txt").exists());
    // With nothing hidden, an allowWrite directory missing is no cause for a warning.
    let settings = serde_json::json!({
        "sandbox": {"filesystem": {"allowWrite": [home.join("missing")]}},
    });
    std::fs::write(config.join("scramjet/settings.json"), settings.to_string()).unwrap();
    let (port, _bodies) = serve_call("bash", serde_json::json!({"command": "true"}));
    let models = serde_json::json!({"providers": {"test": {
        "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
        "models": [{"id": "claude-test"}],
    }}});
    std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
    let output = program(binary)
        .args(["--retries", "0", "--no-session", "-p", "hi"])
        .current_dir(&project)
        .env("HOME", &home)
        .env("XDG_STATE_HOME", scratch.0.join("state"))
        .env("XDG_CONFIG_HOME", &config)
        .env("SCRAMJET_CACHE", scratch.0.join("cache"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{stderr}");
    assert!(!stderr.contains("allowWrite"), "{stderr}");
}

#[test]
fn images_are_resized_sent_as_they_are_or_blocked_as_the_settings_say() {
    let binary = &binary();
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-images-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let config = scratch.0.join("config");
    std::fs::create_dir_all(config.join("scramjet")).unwrap();
    let wide = image::RgbImage::from_fn(2100, 10, |x, y| image::Rgb([x as u8, y as u8, 7]));
    let mut png = Vec::new();
    image::ImageEncoder::write_image(
        image::codecs::png::PngEncoder::new(&mut png),
        &wide,
        2100,
        10,
        image::ExtendedColorType::Rgb8,
    )
    .unwrap();
    std::fs::write(project.join("wide.png"), &png).unwrap();
    let (port, bodies) = serve_call("read", serde_json::json!({"path": "wide.png"}));
    let models = serde_json::json!({"providers": {"test": {
        "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
        "models": [{"id": "claude-test", "input": ["text", "image"]}],
    }}});
    std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
    // The read call's result, as the second request sends it.
    let run = |images: serde_json::Value| {
        let file = config.join("scramjet/settings.json");
        std::fs::write(file, serde_json::json!({"images": images}).to_string()).unwrap();
        let output = program(binary)
            .args(["--retries", "0", "--no-session", "-p", "hi"])
            .current_dir(&project)
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("XDG_CONFIG_HOME", &config)
            .env("SCRAMJET_CACHE", scratch.0.join("cache"))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(output.status.success(), "{stderr}");
        assert!(!stderr.contains("images"), "{stderr}");
        let _first = bodies.recv_timeout(Duration::from_secs(20)).unwrap();
        let second = bodies.recv_timeout(Duration::from_secs(20)).unwrap();
        let second: serde_json::Value = serde_json::from_str(&second).unwrap();
        let messages = second["messages"].as_array().unwrap();
        let result = messages.last().unwrap()["content"][0].clone();
        assert_eq!(result["type"], "tool_result", "{second}");
        match &result["content"] {
            serde_json::Value::String(text) => {
                vec![serde_json::json!({"type": "text", "text": text})]
            }
            content => content.as_array().unwrap().clone(),
        }
    };
    let image_data = |content: &[serde_json::Value]| {
        let image = content.iter().find(|part| part["type"] == "image").unwrap();
        image["source"]["data"].as_str().unwrap().to_owned()
    };
    let texts = |content: &[serde_json::Value]| {
        (content.iter())
            .filter_map(|part| part["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n")
    };
    let decoded = |data: &str| {
        let value = |c: u8| match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            _ => 63,
        };
        let digits: Vec<u8> = data.bytes().filter(|&c| c != b'=').map(value).collect();
        (digits.chunks(4))
            .flat_map(|chunk| {
                let bits = (chunk.iter().enumerate())
                    .fold(0u32, |bits, (i, &d)| bits | u32::from(d) << (18 - 6 * i));
                (0..chunk.len() - 1).map(move |i| (bits >> (16 - 8 * i)) as u8)
            })
            .collect::<Vec<u8>>()
    };
    // By default the image is scaled to 2000 pixels wide, and the model told so.
    let content = run(serde_json::json!({}));
    assert!(
        texts(&content).contains("original 2100x10, displayed at 2000x10"),
        "{content:?}"
    );
    assert_ne!(decoded(&image_data(&content)), png);
    // Without resizing it goes as read.
    let content = run(serde_json::json!({"autoResize": false}));
    assert_eq!(texts(&content), "Read image file [image/png]");
    assert_eq!(decoded(&image_data(&content)), png);
    // Blocked, no image goes, and the model is told why.
    let content = run(serde_json::json!({"blockImages": true}));
    assert!(
        content.iter().all(|part| part["type"] != "image"),
        "{content:?}"
    );
    assert_eq!(
        texts(&content),
        "Read image file [image/png]\n[Image: original 2100x10, displayed at 2000x10. Multiply \
coordinates by 1.05 to map to original image.]\nImage reading is disabled."
    );
}

/// A Messages provider on a port of 127.0.0.1 whose replies alternate between a bash call
/// running `command` and a short text: its port, and each request's body.
#[cfg(unix)]
fn serve_bash_call(command: &str) -> (u16, std::sync::mpsc::Receiver<String>) {
    serve_call("bash", serde_json::json!({"command": command}))
}

/// As `serve_bash_call`, with a call of the tool `name` with `input`.
fn serve_call(name: &str, input: serde_json::Value) -> (u16, std::sync::mpsc::Receiver<String>) {
    serve_events(call_events(name, input))
}

/// A Claude reply calling the tool `name` with `input`, then one with a short text.
fn call_events(name: &str, input: serde_json::Value) -> Vec<Vec<String>> {
    let input = input.to_string();
    let call = vec![
        r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#.to_owned(),
        serde_json::json!({"type": "content_block_start", "index": 0,
            "content_block": {"type": "tool_use", "id": "toolu_1", "name": name, "input": {}}}).to_string(),
        serde_json::json!({"type": "content_block_delta", "index": 0,
            "delta": {"type": "input_json_delta", "partial_json": input}}).to_string(),
        r#"{"type":"content_block_stop","index":0}"#.to_owned(),
        r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":4}}"#.to_owned(),
        r#"{"type":"message_stop"}"#.to_owned(),
    ];
    let text = [
        r#"{"type":"message_start","message":{"id":"msg_2","usage":{"input_tokens":3,"output_tokens":1}}}"#,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Done."}}"#,
        r#"{"type":"content_block_stop","index":0}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}"#,
        r#"{"type":"message_stop"}"#,
    ]
    .map(str::to_owned)
    .to_vec();
    vec![call, text]
}

/// A scripted Claude provider answering its requests with `replies`' events in turn, cycling:
/// its port, and each request's body.
fn serve_events(replies: Vec<Vec<String>>) -> (u16, std::sync::mpsc::Receiver<String>) {
    serve_events_after(replies, |_| Duration::ZERO)
}

/// `serve_events`, holding request `n`'s reply for `delay(n)`.
fn serve_events_after(
    replies: Vec<Vec<String>>,
    delay: impl Fn(usize) -> Duration + Send + 'static,
) -> (u16, std::sync::mpsc::Receiver<String>) {
    let replies: Vec<String> = replies.iter().map(|events| sse_reply(events)).collect();
    serve_raw_after(replies, delay)
}

/// An HTTP response streaming `events`, Claude's.
fn sse_reply(events: &[String]) -> String {
    let body: String = (events.iter())
        .map(|event| {
            let kind: serde_json::Value = serde_json::from_str(event).unwrap();
            let kind = kind["type"].as_str().unwrap().to_owned();
            format!("event: {kind}\ndata: {event}\n\n")
        })
        .collect();
    format!(
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\n\
connection: close\r\n\r\n{body}",
        body.len()
    )
}

/// A scripted provider answering its requests with `replies`, whole HTTP responses, in turn,
/// cycling, holding request `n`'s for `delay(n)`: its port, and each request's body.
fn serve_raw_after(
    replies: Vec<String>,
    delay: impl Fn(usize) -> Duration + Send + 'static,
) -> (u16, std::sync::mpsc::Receiver<String>) {
    let (sent, received) = std::sync::mpsc::channel();
    let port = serve_raw_seeing(replies, delay, move |_, body| {
        let _ = sent.send(body);
    });
    (port, received)
}

/// `serve_raw_after`, giving `seen` each request's head and body: its port.
fn serve_raw_seeing(
    replies: Vec<String>,
    delay: impl Fn(usize) -> Duration + Send + 'static,
    seen: impl Fn(String, String) + Send + 'static,
) -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for (n, socket) in listener.incoming().enumerate() {
            let mut stream = socket.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let (mut head, mut length) = (String::new(), 0);
            while let Ok(read) = reader.read_line(&mut head) {
                let line = &head[head.len() - read..];
                if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                if read == 0 || line == "\r\n" {
                    break;
                }
            }
            let mut body = vec![0; length];
            std::io::Read::read_exact(&mut reader, &mut body).unwrap();
            std::thread::sleep(delay(n));
            stream
                .write_all(replies[n % replies.len()].as_bytes())
                .unwrap();
            seen(head, String::from_utf8(body).unwrap());
        }
    });
    port
}

/// `scramjet acp` in `project` with the provider at `port`, its stdin, and its stdout's messages.
#[cfg(unix)]
fn acp(
    scratch: &std::path::Path,
    port: u16,
) -> (
    Child,
    std::process::ChildStdin,
    std::sync::mpsc::Receiver<serde_json::Value>,
) {
    acp_with(
        scratch,
        port,
        serde_json::json!({"hideCredentials": "never"}),
        &[],
    )
}

/// `acp` with `settings` for `settings.json` and the options `given`.
#[cfg(unix)]
fn acp_with(
    scratch: &std::path::Path,
    port: u16,
    settings: serde_json::Value,
    given: &[&str],
) -> (
    Child,
    std::process::ChildStdin,
    std::sync::mpsc::Receiver<serde_json::Value>,
) {
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 1000,
        "input": ["text", "image"]}]);
    let given = [&["--no-session"], given].concat();
    acp_models(scratch, port, models, settings, &given)
}

/// `acp_with`, the provider at `port` offering `models`, saving sessions unless `given` has
/// `--no-session`.
#[cfg(unix)]
fn acp_models(
    scratch: &std::path::Path,
    port: u16,
    models: serde_json::Value,
    settings: serde_json::Value,
    given: &[&str],
) -> (
    Child,
    std::process::ChildStdin,
    std::sync::mpsc::Receiver<serde_json::Value>,
) {
    let config = scratch.join("config");
    std::fs::create_dir_all(config.join("scramjet")).unwrap();
    let models = serde_json::json!({"providers": {"test": {
        "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
        "models": models,
    }}});
    std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
    std::fs::write(config.join("scramjet/settings.json"), settings.to_string()).unwrap();
    std::fs::create_dir_all(scratch.join("runtime")).unwrap();
    let mut child = program(&binary())
        .args(["acp", "--retries", "0"])
        .args(given)
        .env("XDG_CONFIG_HOME", &config)
        .env("XDG_STATE_HOME", scratch.join("state"))
        .env("XDG_RUNTIME_DIR", scratch.join("runtime"))
        .env("SCRAMJET_CACHE", scratch.join("cache"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let stdin = child.stdin.take().unwrap();
    let stdout = BufReader::new(child.stdout.take().unwrap());
    let (sent, messages) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in stdout.lines() {
            let line = line.unwrap();
            let message = serde_json::from_str(&line).unwrap_or_else(|_| panic!("{line}"));
            if sent.send(message).is_err() {
                return;
            }
        }
    });
    (child, stdin, messages)
}

/// The next message, within 20 s.
#[cfg(unix)]
fn next(messages: &std::sync::mpsc::Receiver<serde_json::Value>) -> serde_json::Value {
    messages.recv_timeout(Duration::from_secs(20)).unwrap()
}

/// Messages until the one `found` accepts, which is returned with those before it.
#[cfg(unix)]
fn until(
    messages: &std::sync::mpsc::Receiver<serde_json::Value>,
    found: impl Fn(&serde_json::Value) -> bool,
) -> (serde_json::Value, Vec<serde_json::Value>) {
    let mut before = Vec::new();
    loop {
        let message = next(messages);
        if found(&message) {
            return (message, before);
        }
        before.push(message);
    }
}

#[cfg(unix)]
fn send(stdin: &mut std::process::ChildStdin, message: serde_json::Value) {
    writeln!(stdin, "{message}").unwrap();
}

#[test]
#[cfg(unix)]
fn acp_runs_prompt_turns_with_their_updates_queues_prompts_and_cancels() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-acp-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(project.join(".claude/commands")).unwrap();
    let fix = "---\nargument-hint: \"[issue]\"\n---\nFix issue $ARGUMENTS";
    std::fs::write(project.join(".claude/commands/fix.md"), fix).unwrap();
    let (port, bodies) = serve_bash_call("sleep 2; echo from-acp");
    let settings =
        serde_json::json!({"hideCredentials": "never", "claudeCode": {"commands": true}});
    let (mut child, mut stdin, messages) = acp_with(&scratch.0, port, settings, &[]);
    // Framing: a line that is not JSON, a request before `initialize`.
    writeln!(stdin, "not json").unwrap();
    assert_eq!(next(&messages)["error"]["code"], -32700);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "session/new"}),
    );
    assert_eq!(next(&messages)["error"]["code"], -32600);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": {}}}),
    );
    let initialized = next(&messages);
    assert_eq!(initialized["result"]["protocolVersion"], 1, "{initialized}");
    assert_eq!(initialized["result"]["agentInfo"]["name"], "scramjet");
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "nothing"}),
    );
    assert_eq!(next(&messages)["error"]["code"], -32601);
    let new = serde_json::json!({"jsonrpc": "2.0", "id": 4, "method": "session/new",
        "params": {"cwd": project, "mcpServers": []}});
    send(&mut stdin, new);
    let created = next(&messages);
    let session = created["result"]["sessionId"].as_str().unwrap().to_owned();
    let commands = next(&messages);
    assert_eq!(
        commands["params"]["update"]["sessionUpdate"], "available_commands_update",
        "{commands}"
    );
    assert!(commands["params"]["_meta"].is_null(), "{commands}");
    // Claude Code's commands are listed with the others.
    let listed = commands["params"]["update"]["availableCommands"]
        .as_array()
        .unwrap();
    let claude = serde_json::json!({"name": "claude:fix", "description": "Fix issue $ARGUMENTS",
        "input": {"hint": "[issue]"}});
    assert!(listed.contains(&claude), "{commands}");
    // The window shows from the start, before any reply.
    let usage = next(&messages);
    let update = &usage["params"]["update"];
    assert_eq!(update["sessionUpdate"], "usage_update", "{usage}");
    assert_eq!(
        (&update["used"], &update["size"]),
        (&0.into(), &1000.into()),
        "{usage}"
    );
    let prompt = |id: u64, text: &str| {
        serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": text}]}})
    };
    // A built-in is refused, naming it.
    send(&mut stdin, prompt(5, "/model claude"));
    let refused = next(&messages);
    assert_eq!(refused["error"]["code"], -32602);
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("/model")
    );
    // A turn: the call, its progress and result, the reply; a prompt sent meanwhile steers
    // its next request, and both prompts end with the turn.
    send(&mut stdin, prompt(6, "hi"));
    let running =
        |message: &serde_json::Value| message["params"]["update"]["status"] == "in_progress";
    let (_, before) = until(&messages, running);
    let call = (before.iter())
        .find(|message| message["params"]["update"]["sessionUpdate"] == "tool_call")
        .unwrap();
    assert_eq!(call["params"]["update"]["name"], "bash", "{call}");
    assert_eq!(call["params"]["update"]["kind"], "execute", "{call}");
    send(&mut stdin, prompt(7, "and also this"));
    let (first, updates) = until(&messages, |message| message.get("id").is_some());
    let second = next(&messages);
    let mut ids = [first["id"].as_u64(), second["id"].as_u64()];
    ids.sort();
    assert_eq!(ids, [Some(6), Some(7)]);
    for answer in [&first, &second] {
        assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    }
    let result = (updates.iter())
        .find(|message| message["params"]["update"]["status"] == "completed")
        .unwrap();
    assert!(result.to_string().contains("from-acp"), "{result}");
    let reply: String = (updates.iter())
        .filter(|message| message["params"]["update"]["sessionUpdate"] == "agent_message_chunk")
        .map(|message| {
            message["params"]["update"]["content"]["text"]
                .as_str()
                .unwrap()
        })
        .collect();
    assert_eq!(reply, "Done.");
    let usage = (before.iter().chain(&updates))
        .find(|message| message["params"]["update"]["sessionUpdate"] == "usage_update")
        .unwrap();
    assert_eq!(usage["params"]["update"]["size"], 1000, "{usage}");
    let meta = &usage["params"]["update"]["_meta"]["io.github.leanandmean.scramjet"];
    assert!(meta["tokens"]["output"].is_u64(), "{usage}");
    // The scripted model has no price.
    assert_eq!(meta["unpriced"], true, "{usage}");
    // The first prompt titles the session, once.
    let titles: Vec<_> = (before.iter().chain(&updates))
        .filter(|message| message["params"]["update"]["sessionUpdate"] == "session_info_update")
        .collect();
    assert_eq!(titles.len(), 1, "{titles:?}");
    assert_eq!(titles[0]["params"]["update"]["title"], "hi", "{titles:?}");
    let _first = bodies.recv_timeout(Duration::from_secs(20)).unwrap();
    let steered = bodies.recv_timeout(Duration::from_secs(20)).unwrap();
    assert!(steered.contains("and also this"), "{steered}");
    // A cancelled turn ends `cancelled`, not with an error.
    send(&mut stdin, prompt(8, "again"));
    until(&messages, running);
    let cancel = serde_json::json!({"jsonrpc": "2.0", "method": "session/cancel",
        "params": {"sessionId": session}});
    send(&mut stdin, cancel);
    let (cancelled, _) = until(&messages, |message| message.get("id").is_some());
    assert_eq!(cancelled["id"], 8);
    assert_eq!(
        cancelled["result"]["stopReason"], "cancelled",
        "{cancelled}"
    );
    drop(stdin);
    let status = child.wait().unwrap();
    assert!(status.success());
}

#[test]
#[cfg(unix)]
fn acp_gives_back_a_prompt_cancelled_before_any_reply_to_a_client_that_knows_the_extension() {
    for scramjet in [true, false] {
        let scratch = Scratch(std::env::temp_dir().join(format!(
            "scramjet-cli-acp-take-back-{scramjet}-{}",
            std::process::id()
        )));
        let project = scratch.0.join("project");
        std::fs::create_dir_all(&project).unwrap();
        let text = vec![
            r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#,
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hello."}}"#,
            r#"{"type":"content_block_stop","index":0}"#,
            r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}"#,
            r#"{"type":"message_stop"}"#,
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        // The first reply is held, so that the cancel comes before it.
        let (port, bodies) = serve_events_after(vec![text], |n| match n {
            0 => Duration::from_secs(1),
            _ => Duration::ZERO,
        });
        let models = serde_json::json!([{"id": "claude-test", "contextWindow": 1000}]);
        let settings = serde_json::json!({"hideCredentials": "never"});
        let (mut child, mut stdin, messages) = acp_models(&scratch.0, port, models, settings, &[]);
        let capabilities = match scramjet {
            true => serde_json::json!({"_meta": {"io.github.leanandmean.scramjet": {}}}),
            false => serde_json::json!({}),
        };
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"protocolVersion": 1, "clientCapabilities": capabilities}}),
        );
        next(&messages);
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
                "params": {"cwd": project, "mcpServers": []}}),
        );
        let session =
            until(&messages, |message| message["id"] == 2).0["result"]["sessionId"].clone();
        let prompt = |id: u64, text: &str| {
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "session/prompt",
                "params": {"sessionId": session, "prompt": [{"type": "text", "text": text}]}})
        };
        send(&mut stdin, prompt(3, "take this back"));
        std::thread::sleep(Duration::from_millis(300));
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "method": "session/cancel",
                "params": {"sessionId": session}}),
        );
        let (cancelled, _) = until(&messages, |message| message.get("id").is_some());
        assert_eq!(cancelled["id"], 3, "{cancelled}");
        assert_eq!(
            cancelled["result"]["stopReason"], "cancelled",
            "{cancelled}"
        );
        let taken = &cancelled["result"]["_meta"]["io.github.leanandmean.scramjet"]["takenBack"];
        match scramjet {
            true => assert_eq!(taken, "take this back", "{cancelled}"),
            false => assert!(cancelled["result"]["_meta"].is_null(), "{cancelled}"),
        }
        send(&mut stdin, prompt(4, "what now"));
        let (answer, _) = until(&messages, |message| message.get("id").is_some());
        assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
        // Taken back, it is out of the conversation the next prompt sends, and the session's.
        let sent: Vec<String> =
            std::iter::from_fn(|| bodies.recv_timeout(Duration::from_secs(5)).ok())
                .take(2)
                .collect();
        let last = sent.last().unwrap();
        assert!(last.contains("what now"), "{last}");
        assert_eq!(last.contains("take this back"), !scramjet, "{last}");
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": 5, "method": "session/close",
                "params": {"sessionId": session}}),
        );
        until(&messages, |message| message["id"] == 5);
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": 6, "method": "session/load",
                "params": {"sessionId": session, "cwd": project, "mcpServers": []}}),
        );
        let (loaded, replayed) = until(&messages, |message| message["id"] == 6);
        assert!(loaded["result"].is_object(), "{loaded}");
        let replayed = serde_json::to_string(&replayed).unwrap();
        assert!(replayed.contains("what now"), "{replayed}");
        assert_eq!(replayed.contains("take this back"), !scramjet, "{replayed}");
        drop(stdin);
        assert!(child.wait().unwrap().success());
    }
}

#[test]
#[cfg(unix)]
fn acp_gives_the_system_prompt_by_part_as_slash_system_prompt_shows_it() {
    let scratch = Scratch(std::env::temp_dir().join(format!(
        "scramjet-cli-acp-system-prompt-{}",
        std::process::id()
    )));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("AGENTS.md"), "Run the tests first.").unwrap();
    let text = vec![
        r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hello."}}"#,
        r#"{"type":"content_block_stop","index":0}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}"#,
        r#"{"type":"message_stop"}"#,
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    let (port, bodies) = serve_events(vec![text]);
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 100000}]);
    let settings = serde_json::json!({"hideCredentials": "never"});
    let (mut child, mut stdin, messages) = acp_models(&scratch.0, port, models, settings, &[]);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": {}}}),
    );
    let offered = next(&messages)["result"]["_meta"]["io.github.leanandmean.scramjet"].clone();
    let method = "_io.github.leanandmean.scramjet/system_prompt";
    assert!(
        (offered["methods"].as_array().unwrap().iter()).any(|offered| offered == method),
        "{offered}"
    );
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = until(&messages, |message| message["id"] == 2).0["result"]["sessionId"].clone();
    let asked = |id: u64| {
        serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method,
            "params": {"sessionId": session}})
    };
    send(&mut stdin, asked(3));
    let before = until(&messages, |message| message["id"] == 3).0["result"].clone();
    assert_eq!(before["sent"], false, "{before}");
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 4, "method": "session/prompt",
            "params": {"sessionId": session,
                "prompt": [{"type": "text", "text": "/system-prompt"}]}}),
    );
    let refused = until(&messages, |message| message["id"] == 4).0;
    let refusal = refused["error"]["message"].as_str().unwrap();
    assert!(refusal.contains(method), "{refused}");
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 5, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": "hi"}]}}),
    );
    let answer = until(&messages, |message| message["id"] == 5).0;
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    let body: serde_json::Value =
        serde_json::from_str(&bodies.recv_timeout(Duration::from_secs(5)).unwrap()).unwrap();
    send(&mut stdin, asked(6));
    let after = until(&messages, |message| message["id"] == 6).0["result"].clone();
    assert_eq!(after["sent"], true, "{after}");
    let parts = after["parts"].as_array().unwrap();
    assert_eq!(parts[0]["section"], "opening", "{after}");
    let file = (parts.iter())
        .find(|part| part["section"] == "contextFile")
        .unwrap_or_else(|| panic!("{after}"));
    assert!(
        file["name"].as_str().unwrap().ends_with("AGENTS.md"),
        "{file}"
    );
    assert!(
        file["text"]
            .as_str()
            .unwrap()
            .contains("Run the tests first."),
        "{file}"
    );
    assert!(file["tokens"].as_u64().unwrap() > 0, "{file}");
    // The parts' texts, in order, are the instructions the request sent.
    let joined: String = (parts.iter())
        .map(|part| part["text"].as_str().unwrap())
        .collect();
    let system: String = match &body["system"] {
        serde_json::Value::String(text) => text.clone(),
        blocks => (blocks.as_array().unwrap().iter())
            .map(|block| block["text"].as_str().unwrap())
            .collect(),
    };
    assert_eq!(joined, system);
    let tools: Vec<&str> = (after["tools"].as_array().unwrap().iter())
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert!(tools.contains(&"read"), "{after}");
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 7, "method": method,
            "params": {"sessionId": "nonexistent"}}),
    );
    let unknown = until(&messages, |message| message["id"] == 7).0;
    assert!(unknown["error"].is_object(), "{unknown}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_tells_a_scramjet_client_when_its_queued_prompts_are_taken() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-queued-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let (port, bodies) = serve_bash_call("sleep 2; echo slept");
    let (mut child, mut stdin, messages) = acp(&scratch.0, port);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities":
                {"_meta": {"io.github.leanandmean.scramjet": {}}}}}),
    );
    next(&messages);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = until(&messages, |message| message["id"] == 2).0["result"]["sessionId"].clone();
    let prompt = |id: u64, text: &str, queue: Option<&str>| {
        let mut prompt = serde_json::json!({"jsonrpc": "2.0", "id": id,
            "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": text}]}});
        if let Some(queue) = queue {
            prompt["params"]["_meta"] =
                serde_json::json!({"io.github.leanandmean.scramjet": {"queue": queue}});
        }
        prompt
    };
    send(&mut stdin, prompt(3, "hi", None));
    until(&messages, |message| {
        message["params"]["update"]["status"] == "in_progress"
    });
    send(&mut stdin, prompt(4, "steer this", None));
    send(&mut stdin, prompt(5, "then this", Some("followUp")));
    let mut answered = Vec::new();
    let mut seen = Vec::new();
    while answered.len() < 3 {
        let message = next(&messages);
        let params = &message["params"];
        if message.get("method").is_none() {
            assert_eq!(message["result"]["stopReason"], "end_turn", "{message}");
            answered.push(message["id"].clone());
        } else if message["method"] == "_io.github.leanandmean.scramjet/queued" {
            assert_eq!(params["sessionId"], session, "{message}");
            seen.push(format!("queued {} {}", params["promptId"], params["queue"]));
        } else if params["update"]["sessionUpdate"] == "user_message_chunk" {
            let meta = &params["update"]["_meta"]["io.github.leanandmean.scramjet"];
            let text = &params["update"]["content"]["text"];
            seen.push(format!("taken {} {text}", meta["promptIds"]));
        } else if params["update"]["sessionUpdate"] == "tool_call" {
            seen.push("call".to_owned());
        }
    }
    assert_eq!(
        seen,
        [
            r#"queued 4 "steering""#,
            r#"queued 5 "followUp""#,
            r#"taken [4] "steer this""#,
            r#"taken [5] "then this""#,
            "call",
        ]
    );
    answered.sort_by_key(|id| id.as_u64());
    assert_eq!(answered, [3, 4, 5]);
    let sent: Vec<String> = (0..4)
        .map(|_| bodies.recv_timeout(Duration::from_secs(20)).unwrap())
        .collect();
    assert!(sent[1].contains("steer this") && !sent[1].contains("then this"));
    assert!(sent[2].contains("then this"));
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_asks_the_client_before_calls_under_ask() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-acp-ask-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let (port, _bodies) = serve_bash_call("echo ran-it");
    let settings = serde_json::json!({"hideCredentials": "never"});
    let (mut child, mut stdin, messages) = acp_with(&scratch.0, port, settings, &["--ask"]);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": {}}}),
    );
    next(&messages);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = next(&messages)["result"]["sessionId"].clone();
    let asked = |message: &serde_json::Value| message["method"] == "session/request_permission";
    let answered = |message: &serde_json::Value| {
        message.get("id").is_some() && message.get("method").is_none()
    };
    // Each turn's reply calls `echo ran-it`, then the next request gets `Done.`; the
    // provider's replies alternate so, so a turn cancelled after its call shifts them.
    let mut turn = |id: u64, answer: Option<serde_json::Value>| {
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "session/prompt",
                "params": {"sessionId": session, "prompt": [{"type": "text", "text": "go"}]}}),
        );
        let (request, before) = until(&messages, |message| asked(message) || answered(message));
        let call = (before.iter())
            .find(|message| message["params"]["update"]["sessionUpdate"] == "tool_call");
        let call_id = call.map(|call| call["params"]["update"]["toolCallId"].clone());
        if asked(&request) {
            let params = &request["params"];
            assert_eq!(params["sessionId"], session);
            assert_eq!(params["toolCall"]["toolCallId"], call_id.clone().unwrap());
            assert!(request.to_string().contains("Run in"), "{request}");
            let shown = &call.unwrap()["params"]["update"];
            for key in ["title", "kind", "rawInput"] {
                assert_eq!(params["toolCall"][key], shown[key], "{key}: {request}");
            }
            assert_eq!(params["toolCall"]["rawInput"]["command"], "echo ran-it");
            let kinds: Vec<_> = (params["options"].as_array().unwrap().iter())
                .map(|option| option["kind"].as_str().unwrap())
                .collect();
            assert_eq!(kinds, ["allow_once", "allow_always", "reject_once"]);
            match &answer {
                Some(outcome) => send(
                    &mut stdin,
                    serde_json::json!({"jsonrpc": "2.0", "id": request["id"],
                        "result": {"outcome": outcome}}),
                ),
                None => send(
                    &mut stdin,
                    serde_json::json!({"jsonrpc": "2.0", "method": "session/cancel",
                        "params": {"sessionId": session}}),
                ),
            }
            let (ended, after) = until(&messages, answered);
            return (Some(request), ended, after);
        }
        (None, request, before)
    };
    let selected =
        |option: &str| Some(serde_json::json!({"outcome": "selected", "optionId": option}));
    let output = |updates: &[serde_json::Value]| {
        (updates.iter())
            .find(|message| {
                ["completed", "failed"].contains(
                    &message["params"]["update"]["status"]
                        .as_str()
                        .unwrap_or_default(),
                )
            })
            .map(|message| message["params"]["update"]["content"].to_string())
    };
    let (asked_once, ended, after) = turn(3, selected("allow_once"));
    assert!(asked_once.is_some());
    assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
    assert!(output(&after).unwrap().contains("ran-it"));
    let (_, ended, after) = turn(4, selected("reject_once"));
    assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
    assert!(output(&after).unwrap().contains("denied"), "{after:?}");
    // An option not offered is a denial.
    let (_, _, after) = turn(5, selected("whatever"));
    assert!(output(&after).unwrap().contains("denied"), "{after:?}");
    // Cancelled while asking: the request is withdrawn and the turn ends cancelled.
    let (_, ended, after) = turn(6, None);
    assert_eq!(ended["result"]["stopReason"], "cancelled", "{ended}");
    assert!(
        after
            .iter()
            .any(|message| message["method"] == "$/cancel_request")
    );
    // The cancelled turn left the provider's `Done.` for the next one.
    let (asked_none, ended, _) = turn(7, None);
    assert!(asked_none.is_none());
    assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
    let (_, _, after) = turn(8, selected("allow_always"));
    assert!(output(&after).unwrap().contains("ran-it"));
    let (asked_again, ended, after) = turn(9, None);
    assert!(asked_again.is_none(), "{asked_again:?}");
    assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
    assert!(output(&after).unwrap().contains("ran-it"));
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_numbers_what_it_sends_and_gives_the_state_and_events_to_a_client_that_comes_back() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-events-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let (port, _bodies) = serve_bash_call("echo ran-it");
    let settings = serde_json::json!({"hideCredentials": "never"});
    let (mut child, mut stdin, messages) = acp_with(&scratch.0, port, settings, &["--ask"]);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities":
                {"_meta": {"io.github.leanandmean.scramjet": {}}}}}),
    );
    let methods =
        next(&messages)["result"]["_meta"]["io.github.leanandmean.scramjet"]["methods"].to_string();
    assert!(
        methods.contains("/state") && methods.contains("/events"),
        "{methods}"
    );
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = next(&messages)["result"]["sessionId"].clone();
    let seq = |message: &serde_json::Value| {
        message["params"]["_meta"]["io.github.leanandmean.scramjet"]["seq"].as_u64()
    };
    let commands = next(&messages);
    assert_eq!(seq(&commands), Some(1), "{commands}");
    assert_eq!(seq(&next(&messages)), Some(2));
    let call = |id: u64, method: &str, params: serde_json::Value| {
        let mut params = params;
        params["sessionId"] = session.clone();
        serde_json::json!({"jsonrpc": "2.0", "id": id,
            "method": format!("_io.github.leanandmean.scramjet/{method}"), "params": params})
    };
    send(&mut stdin, call(3, "state", serde_json::json!({})));
    let idle = next(&messages)["result"].clone();
    assert_eq!(idle["running"], false, "{idle}");
    assert_eq!(idle["seq"], 2, "{idle}");
    assert_eq!(idle["ask"], true, "{idle}");
    assert_eq!(idle["sandbox"], "danger-full-access", "{idle}");
    assert_eq!(idle["configOptions"][0]["id"], "model", "{idle}");
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 4, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": "go"}]}}),
    );
    let asked = |message: &serde_json::Value| message["method"] == "session/request_permission";
    let (request, before) = until(&messages, asked);
    // Every update and request is numbered on from the last, in the order written.
    let sent: Vec<serde_json::Value> = before.into_iter().chain([request.clone()]).collect();
    let numbers: Vec<Option<u64>> = sent.iter().map(seq).collect();
    let expected: Vec<Option<u64>> = (3..3 + sent.len() as u64).map(Some).collect();
    assert_eq!(numbers, expected, "{sent:?}");
    // Coming back during the turn: what is open, and what was sent since a number.
    send(&mut stdin, call(5, "state", serde_json::json!({})));
    let running = next(&messages)["result"].clone();
    assert_eq!(running["running"], true, "{running}");
    assert_eq!(running["request"], request, "{running}");
    assert_eq!(running["seq"], seq(&request).unwrap(), "{running}");
    assert!(running["question"].is_null(), "{running}");
    send(
        &mut stdin,
        call(6, "events", serde_json::json!({"since": 2})),
    );
    let events = next(&messages)["result"].clone();
    assert_eq!(events["complete"], true, "{events}");
    assert_eq!(events["events"], serde_json::json!(sent), "{events}");
    send(
        &mut stdin,
        call(7, "events", serde_json::json!({"since": 4})),
    );
    let later = next(&messages)["result"].clone();
    assert_eq!(later["events"], serde_json::json!(sent[2..]), "{later}");
    // What was sent before the turn began is no longer held.
    send(
        &mut stdin,
        call(8, "events", serde_json::json!({"since": 0})),
    );
    let missed = next(&messages)["result"].clone();
    assert_eq!(missed["complete"], false, "{missed}");
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": request["id"],
            "result": {"outcome": {"outcome": "selected", "optionId": "allow_once"}}}),
    );
    let (ended, after) = until(&messages, |message| message["id"] == 4);
    assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
    let last = after.iter().filter_map(seq).max().unwrap();
    send(&mut stdin, call(9, "state", serde_json::json!({})));
    let done = next(&messages)["result"].clone();
    assert_eq!(done["running"], false, "{done}");
    assert!(done["request"].is_null(), "{done}");
    assert_eq!(done["seq"], last, "{done}");
    assert_eq!(done["usage"]["size"], 1000, "{done}");
    send(
        &mut stdin,
        call(10, "events", serde_json::json!({"since": last})),
    );
    let none = next(&messages)["result"].clone();
    assert_eq!(none["events"], serde_json::json!([]), "{none}");
    assert_eq!(none["complete"], true, "{none}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

/// What a client offering `capabilities` sees of one turn whose reply calls `name` with
/// `input`, `answer` giving the result for the request it is sent, if any: that request, the
/// prompt's response, the messages between, and the request bodies after the first.
#[cfg(unix)]
fn acp_asked(
    name: &str,
    input: serde_json::Value,
    given: &[&str],
    capabilities: serde_json::Value,
    answer: impl Fn(&serde_json::Value) -> serde_json::Value,
) -> (
    Option<serde_json::Value>,
    serde_json::Value,
    Vec<serde_json::Value>,
    Vec<String>,
) {
    acp_asked_profiled(name, input, given, capabilities, None, answer)
}

/// `acp_asked` in a session opened with `profile`, if given.
#[cfg(unix)]
fn acp_asked_profiled(
    name: &str,
    input: serde_json::Value,
    given: &[&str],
    capabilities: serde_json::Value,
    profile: Option<serde_json::Value>,
    answer: impl Fn(&serde_json::Value) -> serde_json::Value,
) -> (
    Option<serde_json::Value>,
    serde_json::Value,
    Vec<serde_json::Value>,
    Vec<String>,
) {
    static RUNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let run = RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let scratch = Scratch(std::env::temp_dir().join(format!(
        "scramjet-cli-acp-asked-{}-{run}",
        std::process::id()
    )));
    acp_asked_in(
        &scratch.0,
        name,
        input,
        given,
        capabilities,
        profile,
        answer,
    )
}

/// `acp_asked_profiled` with its configuration and project in `scratch`.
#[cfg(unix)]
fn acp_asked_in(
    scratch: &std::path::Path,
    name: &str,
    input: serde_json::Value,
    given: &[&str],
    capabilities: serde_json::Value,
    profile: Option<serde_json::Value>,
    answer: impl Fn(&serde_json::Value) -> serde_json::Value,
) -> (
    Option<serde_json::Value>,
    serde_json::Value,
    Vec<serde_json::Value>,
    Vec<String>,
) {
    let project = scratch.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let (port, bodies) = serve_call(name, input);
    let settings = serde_json::json!({"hideCredentials": "never"});
    let (mut child, mut stdin, messages) = acp_with(scratch, port, settings, given);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": capabilities}}),
    );
    next(&messages);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": [], "_meta": profile.map(|profile|
                serde_json::json!({"io.github.leanandmean.scramjet": {"profile": profile}}))}}),
    );
    let opened = next(&messages);
    let session = opened["result"]["sessionId"].clone();
    assert!(!session.is_null(), "{opened}");
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": "go"}]}}),
    );
    let (mut request, mut seen) = (None, Vec::new());
    let ended = loop {
        let message = next(&messages);
        if message.get("method").is_some() && message.get("id").is_some() {
            assert!(request.is_none(), "asked twice: {message}");
            assert_eq!(message["params"]["sessionId"], session);
            let result = answer(&message);
            send(
                &mut stdin,
                serde_json::json!({"jsonrpc": "2.0", "id": message["id"], "result": result}),
            );
            request = Some(message);
        } else if message.get("id").is_some() {
            break message;
        } else {
            seen.push(message);
        }
    };
    drop(stdin);
    assert!(child.wait().unwrap().success());
    let bodies: Vec<String> = bodies.try_iter().skip(1).collect();
    (request, ended, seen, bodies)
}

#[test]
#[cfg(unix)]
fn acp_asks_questions_with_the_clients_forms_and_grants_with_permissions() {
    let forms = serde_json::json!({"elicitation": {"form": {}}});
    let select = serde_json::json!({"type": "select", "message": "Which one?",
        "options": [{"value": "a", "label": "A"},
            {"value": "b", "label": "B", "description": "bee"}],
        "recommended": 1});
    let accept = |answer: serde_json::Value| move |_: &serde_json::Value| serde_json::json!({"action": "accept", "content": {"answer": answer}});
    let result = |seen: &[serde_json::Value]| {
        (seen.iter())
            .find(|message| {
                let status = &message["params"]["update"]["status"];
                status == "completed" || status == "failed"
            })
            .map(|message| message["params"]["update"]["content"].to_string())
            .unwrap()
    };
    // A select: a string with an option per value, the recommended one the default.
    let (asked, ended, seen, bodies) = acp_asked(
        "get_scramjet_user_input",
        select.clone(),
        &[],
        forms.clone(),
        accept(serde_json::json!("b")),
    );
    let asked = asked.unwrap();
    assert_eq!(asked["method"], "elicitation/create");
    let params = &asked["params"];
    assert_eq!(params["mode"], "form");
    assert_eq!(params["message"], "Which one?");
    let call = (seen.iter())
        .find(|message| message["params"]["update"]["sessionUpdate"] == "tool_call")
        .unwrap();
    assert_eq!(params["toolCallId"], call["params"]["update"]["toolCallId"]);
    let schema = &params["requestedSchema"];
    // Either answers: an option, or the text field for an answer of the user's own.
    assert_eq!(schema["required"], serde_json::json!([]));
    assert_eq!(schema["properties"]["typed"]["type"], "string", "{schema}");
    assert_eq!(schema["properties"]["typed"]["title"], "Type something.");
    let property = &schema["properties"]["answer"];
    assert_eq!(property["type"], "string", "{property}");
    assert_eq!(property["default"], "b");
    assert_eq!(
        property["oneOf"],
        serde_json::json!([{"const": "a", "title": "A"},
            {"const": "b", "title": "B", "description": "bee"}])
    );
    assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
    assert!(
        bodies[0].contains(r#"{\"selected\":\"b\"}"#),
        "{}",
        bodies[0]
    );
    // A typed answer goes to the model in place of the option the form also gave.
    let (_, ended, _, bodies) = acp_asked(
        "get_scramjet_user_input",
        select.clone(),
        &[],
        forms.clone(),
        |_| serde_json::json!({"action": "accept", "content": {"answer": "b", "typed": " Gamma "}}),
    );
    assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
    assert!(
        bodies[0].contains(r#"{\"typed\":\"Gamma\"}"#),
        "{}",
        bodies[0]
    );
    // An answer not offered cancels the question, which ends the turn.
    let (_, ended, seen, bodies) = acp_asked(
        "get_scramjet_user_input",
        select.clone(),
        &[],
        forms.clone(),
        accept(serde_json::json!("c")),
    );
    assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
    assert!(result(&seen).contains("cancelled"), "{seen:?}");
    assert!(bodies.is_empty(), "{bodies:?}");
    // A confirm: a boolean, `true` for yes.
    let confirm = serde_json::json!({"type": "confirm", "message": "Go on?"});
    let (asked, _, _, bodies) = acp_asked(
        "get_scramjet_user_input",
        confirm.clone(),
        &[],
        forms.clone(),
        accept(serde_json::json!(true)),
    );
    let property = &asked.unwrap()["params"]["requestedSchema"]["properties"]["answer"];
    assert_eq!(property["type"], "boolean", "{property}");
    assert!(
        bodies[0].contains(r#"{\"confirmed\":true}"#),
        "{}",
        bodies[0]
    );
    // Declined: cancelled.
    let (_, _, seen, _) = acp_asked(
        "get_scramjet_user_input",
        confirm,
        &[],
        forms,
        |_| serde_json::json!({"action": "decline"}),
    );
    assert!(result(&seen).contains("cancelled"), "{seen:?}");
    // Without forms the question is a freetext one, its options listed for the next prompt.
    let (asked, ended, seen, bodies) = acp_asked(
        "get_scramjet_user_input",
        select,
        &[],
        serde_json::json!({}),
        |_| unreachable!(),
    );
    assert!(asked.is_none());
    assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
    let said: String = (seen.iter())
        .filter(|message| message["params"]["update"]["sessionUpdate"] == "agent_message_chunk")
        .filter_map(|message| message["params"]["update"]["content"]["text"].as_str())
        .collect();
    assert!(
        said.contains("Which one?\n\nReply with one of:\n- A\n- B — bee"),
        "{said}"
    );
    assert!(result(&seen).contains("parked"), "{seen:?}");
    assert!(bodies.is_empty(), "{bodies:?}");
    // A client that does not know Scramjet's extensions gets none of its notifications.
    assert!(
        (seen.iter()).all(|message| !message.to_string().contains("_io.github")),
        "{seen:?}"
    );
    // A write grant: a permission request whose last option denies.
    let grant = serde_json::json!({"write": ["/var/tmp"], "reason": "to build"});
    let (asked, _, seen, _) = acp_asked(
        "request_permissions",
        grant,
        &["--sandbox", "workspace-write"],
        serde_json::json!({}),
        |asked| {
            let options = asked["params"]["options"].as_array().unwrap();
            let last = &options[options.len() - 1];
            serde_json::json!({"outcome": {"outcome": "selected", "optionId": last["optionId"]}})
        },
    );
    let asked = asked.unwrap();
    assert_eq!(asked["method"], "session/request_permission");
    assert!(
        asked.to_string().contains("Allow writing there?"),
        "{asked}"
    );
    let kinds: Vec<_> = (asked["params"]["options"].as_array().unwrap().iter())
        .map(|option| option["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds.first(), Some(&"allow_once"));
    assert_eq!(kinds.last(), Some(&"reject_once"));
    let notes: Vec<_> = (asked["params"]["options"].as_array().unwrap().iter())
        .map(|option| &option["_meta"]["io.github.leanandmean.scramjet"]["description"])
        .collect();
    assert_eq!(
        notes.first().unwrap().as_str(),
        Some("/sandbox remove DIR takes it back")
    );
    assert_eq!(notes.last().unwrap().as_str(), Some("they stay read-only"));
    assert!(result(&seen).contains("stays read-only"), "{seen:?}");
}

#[test]
#[cfg(unix)]
fn acp_a_write_granted_always_is_kept_in_the_projects_sandbox() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-always-{}", std::process::id())),
    );
    let elsewhere = scratch.0.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let grant = serde_json::json!({"write": [elsewhere], "reason": "to build"});
    let always = |asked: &serde_json::Value| {
        let options = asked["params"]["options"].as_array().unwrap();
        let always = (options.iter())
            .find(|option| option["kind"] == "allow_always")
            .unwrap_or_else(|| panic!("{asked}"));
        serde_json::json!({"outcome": {"outcome": "selected", "optionId": always["optionId"]}})
    };
    let (asked, _, seen, _) = acp_asked_in(
        &scratch.0,
        "request_permissions",
        grant,
        &["--sandbox", "workspace-write"],
        serde_json::json!({}),
        None,
        always,
    );
    assert!(asked.is_some());
    assert!(
        seen.iter()
            .any(|message| message.to_string().contains("in this project from now on")),
        "{seen:?}"
    );
    let kept = scratch.0.join("config/scramjet/sandbox-projects.json");
    let kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(kept).unwrap()).unwrap();
    let project = std::fs::canonicalize(scratch.0.join("project")).unwrap();
    let elsewhere = std::fs::canonicalize(elsewhere).unwrap();
    assert_eq!(
        kept[project.display().to_string()]["allowWrite"]["add"],
        serde_json::json!([elsewhere]),
        "{kept}"
    );
    assert!(
        !scratch
            .0
            .join("config/scramjet/sandbox-grants.json")
            .exists()
    );
}

#[test]
#[cfg(unix)]
fn acp_profiled_sessions_keep_no_grant_for_later_and_a_fixed_reach_asks_for_none() {
    let result = |seen: &[serde_json::Value]| {
        (seen.iter())
            .find(|message| {
                let status = &message["params"]["update"]["status"];
                status == "completed" || status == "failed"
            })
            .map(|message| message["params"]["update"]["content"].to_string())
            .unwrap()
    };
    let grant = serde_json::json!({"write": ["/var/tmp"], "reason": "to build"});
    let allow = |asked: &serde_json::Value| {
        let first = &asked["params"]["options"][0]["optionId"];
        serde_json::json!({"outcome": {"outcome": "selected", "optionId": first}})
    };
    let (asked, _, seen, _) = acp_asked_profiled(
        "request_permissions",
        grant.clone(),
        &["--sandbox", "workspace-write"],
        serde_json::json!({}),
        Some(serde_json::json!({"appendSystemPrompt": "A task."})),
        allow,
    );
    let asked = asked.unwrap();
    let kinds: Vec<_> = (asked["params"]["options"].as_array().unwrap().iter())
        .map(|option| option["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["allow_once", "reject_once"], "{asked}");
    assert!(
        result(&seen).contains("for the rest of the session"),
        "{seen:?}"
    );
    let (asked, _, seen, _) = acp_asked_profiled(
        "request_permissions",
        grant,
        &[],
        serde_json::json!({}),
        Some(serde_json::json!({"writable": true})),
        allow,
    );
    assert!(asked.is_none(), "{asked:?}");
    assert!(result(&seen).contains("reach is fixed"), "{seen:?}");
}

#[test]
#[cfg(unix)]
fn acp_tells_a_client_that_knows_the_extension_the_status_and_a_question_left_open() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-status-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let question = serde_json::json!({"type": "freetext", "message": "Which branch?"});
    let busy = "HTTP/1.1 503 Service Unavailable\r\ncontent-type: application/json\r\n\
content-length: 2\r\nconnection: close\r\n\r\n{}";
    let mut replies = vec![busy.to_owned()];
    replies.extend(
        call_events("get_scramjet_user_input", question)
            .iter()
            .map(|e| sse_reply(e)),
    );
    let (port, _bodies) = serve_raw_after(replies, |_| Duration::ZERO);
    let settings = serde_json::json!({"hideCredentials": "never"});
    let (mut child, mut stdin, messages) =
        acp_with(&scratch.0, port, settings, &["--retries", "1"]);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities":
                {"_meta": {"io.github.leanandmean.scramjet": {}}}}}),
    );
    next(&messages);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = next(&messages)["result"]["sessionId"].clone();
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": "go"}]}}),
    );
    let (ended, seen) = until(&messages, |message| message["id"] == 3);
    assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
    let ours = |name: &str| format!("_io.github.leanandmean.scramjet/{name}");
    let statuses: Vec<&serde_json::Value> = (seen.iter())
        .filter(|message| message["method"] == ours("status"))
        .map(|message| &message["params"])
        .collect();
    let states: Vec<&str> = (statuses.iter())
        .map(|status| status["state"].as_str().unwrap())
        .collect();
    // Waiting, retrying after the 503, waiting again for the call, then for the reply after it
    // is not sent: the question ends the turn.
    // The call is written after the second wait.
    assert_eq!(
        states,
        ["waiting", "retrying", "waiting", "preparing"],
        "{statuses:?}"
    );
    assert_eq!(statuses[0]["sessionId"], session);
    assert_eq!(statuses[0]["text"], "Waiting for reply");
    let retrying = statuses[1];
    assert!(
        retrying["text"]
            .as_str()
            .unwrap()
            .starts_with("Retrying (1/1) in "),
        "{retrying}"
    );
    assert!(retrying["delayMs"].as_u64().unwrap() > 0, "{retrying}");
    assert_eq!(
        statuses[3]["text"], "Preparing get_scramjet_user_input",
        "{statuses:?}"
    );
    // The question goes just before the turn's response.
    let last = seen.last().unwrap();
    assert_eq!(last["method"], ours("question"), "{last}");
    assert_eq!(
        last["params"],
        serde_json::json!({"sessionId": session, "question": "Which branch?",
            "_meta": {"io.github.leanandmean.scramjet": {"seq": last["params"]["_meta"]
                ["io.github.leanandmean.scramjet"]["seq"]}}})
    );
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_names_the_entries_a_live_turn_saves_by_the_updates_that_showed_them() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-entries-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("a.txt"), "alpha\n").unwrap();
    let mut replies = call_events("read", serde_json::json!({"path": "a.txt"}));
    replies.extend(std::iter::repeat_n(replies[1].clone(), 4));
    let (port, _bodies) = serve_events(replies);
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 1000}]);
    let settings = serde_json::json!({"hideCredentials": "never",
        "compaction": {"reserveTokens": 100, "keepRecentTokens": 1}});
    let (mut child, mut stdin, messages) = acp_models(&scratch.0, port, models, settings, &[]);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities":
                {"_meta": {"io.github.leanandmean.scramjet": {}}}}}),
    );
    next(&messages);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = next(&messages)["result"]["sessionId"].clone();
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": "go"}]}}),
    );
    let (ended, seen) = until(&messages, |message| message["id"] == 3);
    assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
    let ours = |name: &str| format!("_io.github.leanandmean.scramjet/{name}");
    let entries: Vec<&serde_json::Value> = (seen.iter())
        .filter(|message| message["method"] == ours("entry"))
        .map(|message| &message["params"])
        .collect();
    let kinds: Vec<&str> = (entries.iter())
        .map(|entry| entry["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["prompt", "toolResult", "reply"], "{entries:?}");
    // The client's own prompt showed in no update; the others name theirs.
    assert!(entries[0].get("messageId").is_none(), "{entries:?}");
    let update = |kind: &str| {
        (seen.iter())
            .find(|message| message["params"]["update"]["sessionUpdate"] == kind)
            .map(|message| &message["params"]["update"])
            .unwrap()
    };
    assert_eq!(entries[1]["toolCallId"], update("tool_call")["toolCallId"]);
    assert_eq!(
        entries[2]["messageId"],
        update("agent_message_chunk")["messageId"]
    );
    // Without `session.compaction` a compaction is said in a message, which its entry names.
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 4, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": "again"}]}}),
    );
    until(&messages, |message| message["id"] == 4);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 5, "method": ours("compact"),
            "params": {"sessionId": session}}),
    );
    let (compacted, said) = until(&messages, |message| message["id"] == 5);
    assert_eq!(compacted["result"]["compacted"], true, "{compacted}");
    let compaction = (said.iter())
        .find(|message| message["method"] == ours("entry"))
        .map(|message| &message["params"])
        .unwrap();
    assert_eq!(compaction["kind"], "compaction", "{compaction}");
    let message = (said.iter())
        .find(|message| message["params"]["update"]["sessionUpdate"] == "agent_message_chunk")
        .unwrap();
    assert_eq!(
        compaction["messageId"],
        message["params"]["update"]["messageId"]
    );
    let mut entries = entries;
    entries.push(compaction);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 6, "method": ours("tree"),
            "params": {"sessionId": session}}),
    );
    let (tree, _) = until(&messages, |message| message["id"] == 6);
    let listed = tree["result"]["entries"].as_array().unwrap();
    for entry in &entries {
        let found = (listed.iter())
            .find(|listed| listed["entryId"] == entry["entryId"])
            .unwrap_or_else(|| panic!("{entry} not in {listed:?}"));
        assert_eq!(found["kind"], entry["kind"], "{found}");
        assert_eq!(entry["sessionId"], session);
    }
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_on_sigterm_cancels_turns_and_their_commands_then_exits() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-acp-term-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let marker = scratch.0.join("marker");
    let (port, _bodies) = serve_bash_call(&format!("sleep 3; touch '{}'", marker.display()));
    let (mut child, mut stdin, messages) = acp(&scratch.0, port);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": {}}}),
    );
    next(&messages);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = next(&messages)["result"]["sessionId"].clone();
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": "go"}]}}),
    );
    until(&messages, |message| {
        message["params"]["update"]["status"] == "in_progress"
    });
    unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
    let (answer, _) = until(&messages, |message| message.get("id").is_some());
    assert_eq!(answer["result"]["stopReason"], "cancelled", "{answer}");
    let started = std::time::Instant::now();
    let status = child.wait().unwrap();
    assert_eq!(status.code(), Some(143), "{status}");
    assert!(started.elapsed() < Duration::from_secs(3));
    std::thread::sleep(Duration::from_secs(4));
    assert!(!marker.exists(), "the command ran on after the exit");
}

#[test]
#[cfg(unix)]
fn acp_turns_stopped_at_the_output_limit_or_by_a_refusal_say_so() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-acp-stop-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let stopped = |reason: &str| {
        [
            r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#.to_owned(),
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#.to_owned(),
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Part"}}"#.to_owned(),
            r#"{"type":"content_block_stop","index":0}"#.to_owned(),
            serde_json::json!({"type": "message_delta", "delta": {"stop_reason": reason},
                "usage": {"output_tokens": 4}}).to_string(),
            r#"{"type":"message_stop"}"#.to_owned(),
        ]
        .to_vec()
    };
    let (port, _bodies) = serve_events(vec![stopped("max_tokens"), stopped("refusal")]);
    let (mut child, mut stdin, messages) = acp(&scratch.0, port);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1,
                "clientCapabilities": {"session": {"notices": {}}}}}),
    );
    next(&messages);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = next(&messages)["result"]["sessionId"].clone();
    for (id, reason) in [(3, "max_tokens"), (4, "refusal")] {
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "session/prompt",
                "params": {"sessionId": session, "prompt": [{"type": "text", "text": "go"}]}}),
        );
        let (answer, updates) = until(&messages, |message| message.get("id").is_some());
        assert_eq!(answer["id"], id);
        assert_eq!(answer["result"]["stopReason"], reason, "{answer}");
        let update = |kind: &str| {
            (updates.iter())
                .map(|message| &message["params"]["update"])
                .find(|update| update["sessionUpdate"] == kind)
                .unwrap_or_else(|| panic!("no {kind} in {updates:?}"))
                .clone()
        };
        assert_eq!(update("agent_message_chunk")["content"]["text"], "Part");
        let notice = update("notice");
        assert_eq!(notice["severity"], "warning", "{notice}");
        assert!(
            notice["title"].as_str().unwrap().contains(match reason {
                "max_tokens" => "output token limit",
                _ => "refusal",
            }),
            "{notice}"
        );
    }
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_sessions_leave_out_the_directives_when_the_client_or_the_settings_say() {
    let scratch = Scratch(std::env::temp_dir().join(format!(
        "scramjet-cli-acp-directives-{}",
        std::process::id()
    )));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let reply = [
        r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#.to_owned(),
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#.to_owned(),
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Done"}}"#.to_owned(),
        r#"{"type":"content_block_stop","index":0}"#.to_owned(),
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}"#.to_owned(),
        r#"{"type":"message_stop"}"#.to_owned(),
    ]
    .to_vec();
    let (port, bodies) = serve_events(vec![reply]);
    // Whether each session's request held the directives, for sessions opened with `metas`.
    let directed = |settings: serde_json::Value, metas: &[serde_json::Value]| {
        let (mut child, mut stdin, messages) = acp_with(&scratch.0, port, settings, &[]);
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"protocolVersion": 1}}),
        );
        next(&messages);
        let mut held = Vec::new();
        for (n, meta) in metas.iter().enumerate() {
            let id = 2 * n + 2;
            send(
                &mut stdin,
                serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "session/new",
                    "params": {"cwd": project, "mcpServers": [], "_meta": meta}}),
            );
            let (opened, _) = until(&messages, |message| message["id"] == id);
            let session = opened["result"]["sessionId"].clone();
            send(
                &mut stdin,
                serde_json::json!({"jsonrpc": "2.0", "id": id + 1, "method": "session/prompt",
                    "params": {"sessionId": session, "prompt": [{"type": "text", "text": "go"}]}}),
            );
            let (answer, _) = until(&messages, |message| message["id"] == id + 1);
            assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
            let body: serde_json::Value =
                serde_json::from_str(&bodies.recv_timeout(Duration::from_secs(20)).unwrap())
                    .unwrap();
            let system = body["system"].to_string();
            assert!(system.contains("Available tools:"), "{system}");
            assert!(system.contains("# Available commands"), "{system}");
            held.push(system.contains("# Scramjet\\n") && system.contains("# Doing tasks"));
        }
        drop(stdin);
        assert!(child.wait().unwrap().success());
        held
    };
    let ours = |fields| serde_json::json!({"io.github.leanandmean.scramjet": fields});
    let settings = serde_json::json!({"hideCredentials": "never"});
    let metas = [
        serde_json::json!({}),
        ours(serde_json::json!({"directives": false})),
        ours(serde_json::json!({"directives": true})),
    ];
    assert_eq!(directed(settings, &metas), [true, false, true]);
    let settings = serde_json::json!({"hideCredentials": "never", "directives": false});
    assert_eq!(directed(settings, &metas[2..]), [false]);
}

#[test]
#[cfg(target_os = "linux")]
fn acp_session_profiles_give_each_session_its_instructions_tools_and_reach() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-profile-{}", std::process::id())),
    );
    let (first, second) = (scratch.0.join("first"), scratch.0.join("second"));
    // Outside /tmp, which the sandbox gives a fresh one: the minimal reach hides /var.
    let outside = Scratch(std::path::PathBuf::from(format!(
        "/var/tmp/scramjet-cli-acp-profile-{}",
        std::process::id()
    )));
    let refs = outside.0.join("refs");
    if let Err(error) = std::fs::create_dir_all(&refs) {
        // As when the tests run in a sandbox.
        assert_eq!(
            error.kind(),
            std::io::ErrorKind::ReadOnlyFilesystem,
            "{error}"
        );
        return eprintln!("passed over: /var/tmp is read-only here");
    }
    for directory in [&first, &second] {
        std::fs::create_dir_all(directory).unwrap();
    }
    let note = refs.join("note");
    std::fs::write(&note, "from the refs\n").unwrap();
    let secret = outside.0.join("secret");
    std::fs::write(&secret, "the secret\n").unwrap();
    // Never accepted: a connection reaches it only on the network outside the sandbox.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    let command = format!(
        "cat {} 2>/dev/null || echo secret:hidden; \
cat {} 2>/dev/null || echo refs:hidden; \
touch made 2>/dev/null && echo wrote || echo read-only; \
(echo > /dev/tcp/127.0.0.1/{port}) 2>/dev/null && echo online || echo offline",
        secret.display(),
        note.display()
    );
    let (provider, bodies) = serve_call("bash", serde_json::json!({"command": command}));
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 100000}]);
    let settings = serde_json::json!({"hideCredentials": "never"});
    let (mut child, mut stdin, messages) = acp_models(&scratch.0, provider, models, settings, &[]);
    let mut id = 0;
    let mut ask = |method: &str, params: serde_json::Value| {
        id += 1;
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}),
        );
        until(&messages, |message| message["id"] == id)
    };
    ask("initialize", serde_json::json!({"protocolVersion": 1}));
    let ours =
        |profile| serde_json::json!({"io.github.leanandmean.scramjet": {"profile": profile}});
    let refused = ask(
        "session/new",
        serde_json::json!({"cwd": first, "mcpServers": [],
            "_meta": ours(serde_json::json!({"writeable": true}))}),
    )
    .0;
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
    assert_eq!(
        refused["error"]["message"], "profile.writeable is not a profile key",
        "{refused}"
    );
    // A path given as the instructions is their text, never the file's.
    let confined = serde_json::json!({
        "systemPrompt": note,
        "contextFiles": false,
        "tools": ["read", "bash"],
        "read": [refs],
        "writable": true,
    });
    let opened = ask(
        "session/new",
        serde_json::json!({"cwd": first, "mcpServers": [], "_meta": ours(confined.clone())}),
    )
    .0;
    let meta = &opened["result"]["_meta"]["io.github.leanandmean.scramjet"];
    let sandbox = &meta["sandbox"];
    assert_eq!(sandbox["mode"], "workspace-write", "{opened}");
    assert_eq!(sandbox["network"], false, "{opened}");
    assert_eq!(sandbox["reach"], "minimal", "{opened}");
    let path = meta["path"].as_str().unwrap().to_owned();
    let one = opened["result"]["sessionId"].clone();
    let other = serde_json::json!({"appendSystemPrompt": "Task two.", "tools": ["bash"]});
    let opened = ask(
        "session/new",
        serde_json::json!({"cwd": second, "mcpServers": [], "_meta": ours(other)}),
    )
    .0;
    let sandbox = &opened["result"]["_meta"]["io.github.leanandmean.scramjet"]["sandbox"];
    assert_eq!(sandbox["mode"], "danger-full-access", "{opened}");
    let two = opened["result"]["sessionId"].clone();

    let mut run = |session: &serde_json::Value| {
        let (answer, updates) = ask(
            "session/prompt",
            serde_json::json!({"sessionId": session,
                "prompt": [{"type": "text", "text": "go"}]}),
        );
        assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
        let body: serde_json::Value =
            serde_json::from_str(&bodies.recv_timeout(Duration::from_secs(20)).unwrap()).unwrap();
        bodies.recv_timeout(Duration::from_secs(20)).unwrap();
        let output = (updates.iter())
            .map(|message| &message["params"]["update"])
            .find(|update| update["status"] == "completed")
            .map(|update| update["rawOutput"].to_string() + &update["content"].to_string())
            .unwrap();
        (body, output)
    };
    let (body, output) = run(&one);
    let system = body["system"].to_string();
    assert!(system.contains(&note.display().to_string()), "{system}");
    assert!(!system.contains("from the refs"), "{system}");
    let tools: Vec<&str> = (body["tools"].as_array().unwrap().iter())
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    assert_eq!(tools, ["read", "bash"], "{body}");
    assert!(output.contains("secret:hidden"), "{output}");
    assert!(output.contains("from the refs"), "{output}");
    assert!(
        output.contains("wrote") && output.contains("offline"),
        "{output}"
    );
    assert!(first.join("made").exists());

    let (body, output) = run(&two);
    let system = body["system"].to_string();
    assert!(system.contains("Task two."), "{system}");
    assert!(!system.contains(&note.display().to_string()), "{system}");
    assert!(output.contains("the secret"), "{output}");
    assert!(
        output.contains("from the refs") && output.contains("online"),
        "{output}"
    );

    let method = "_io.github.leanandmean.scramjet/sandbox";
    let changed = ask(
        method,
        serde_json::json!({"sessionId": one, "network": true}),
    )
    .0;
    assert_eq!(changed["error"]["code"], -32602, "{changed}");
    let saved = std::fs::read_to_string(&path).unwrap();
    let line = (saved.lines())
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .find(|line| line["type"] == "profile")
        .unwrap();
    assert_eq!(line["profile"], confined, "{saved}");

    // A resumed session runs with its saved profile, and one given then replaces it.
    ask("session/close", serde_json::json!({"sessionId": one}));
    let resumed = ask(
        "session/resume",
        serde_json::json!({"sessionId": one, "cwd": first, "mcpServers": []}),
    )
    .0;
    let sandbox = &resumed["result"]["_meta"]["io.github.leanandmean.scramjet"]["sandbox"];
    assert_eq!(sandbox["mode"], "workspace-write", "{resumed}");
    ask("session/close", serde_json::json!({"sessionId": one}));
    let replaced = serde_json::json!({"network": true});
    let resumed = ask(
        "session/resume",
        serde_json::json!({"sessionId": one, "cwd": first, "mcpServers": [],
            "_meta": ours(replaced.clone())}),
    )
    .0;
    let sandbox = &resumed["result"]["_meta"]["io.github.leanandmean.scramjet"]["sandbox"];
    assert_eq!(sandbox["mode"], "read-only", "{resumed}");
    assert_eq!(sandbox["network"], true, "{resumed}");
    let again = ask(
        "session/resume",
        serde_json::json!({"sessionId": one, "cwd": first, "mcpServers": [],
            "_meta": ours(replaced.clone())}),
    )
    .0;
    assert_eq!(again["error"]["code"], -32602, "{again}");
    let saved = std::fs::read_to_string(&path).unwrap();
    let last = (saved.lines())
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .rfind(|line| line["type"] == "profile")
        .unwrap();
    assert_eq!(last["profile"], replaced, "{saved}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
    drop(closed);
}

#[test]
#[cfg(unix)]
fn acp_session_profiles_give_each_session_its_model_level_and_output_limit_saving_none() {
    let scratch = Scratch(std::env::temp_dir().join(format!(
        "scramjet-cli-acp-profile-model-{}",
        std::process::id()
    )));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let reply = [
        r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#.to_owned(),
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#.to_owned(),
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Done"}}"#.to_owned(),
        r#"{"type":"content_block_stop","index":0}"#.to_owned(),
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}"#.to_owned(),
        r#"{"type":"message_stop"}"#.to_owned(),
    ]
    .to_vec();
    let (port, bodies) = serve_events(vec![reply]);
    let models = serde_json::json!([
        {"id": "claude-test", "contextWindow": 100000, "maxTokens": 16000},
        {"id": "claude-other", "contextWindow": 100000, "reasoning": true, "maxTokens": 12000},
    ]);
    let settings = serde_json::json!({"hideCredentials": "never"});
    let (mut child, mut stdin, messages) =
        acp_models(&scratch.0, port, models, settings, &["--no-session"]);
    let mut id = 0;
    let mut ask = |method: &str, params: serde_json::Value| {
        id += 1;
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}),
        );
        until(&messages, |message| message["id"] == id).0
    };
    ask("initialize", serde_json::json!({"protocolVersion": 1}));
    let open = |ask: &mut dyn FnMut(&str, serde_json::Value) -> serde_json::Value,
                profile: Option<serde_json::Value>| {
        let meta = match profile {
            Some(profile) => {
                serde_json::json!({"io.github.leanandmean.scramjet": {"profile": profile}})
            }
            None => serde_json::json!({}),
        };
        ask(
            "session/new",
            serde_json::json!({"cwd": project, "mcpServers": [], "_meta": meta}),
        )
    };
    let current = |opened: &serde_json::Value, option: &str| {
        let options = opened["result"]["configOptions"].as_array().unwrap();
        let found = options.iter().find(|found| found["id"] == option).unwrap();
        found["currentValue"].clone()
    };
    let refused = open(
        &mut ask,
        Some(serde_json::json!({"model": "test/claude-none"})),
    );
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
    assert_eq!(
        refused["error"]["message"], "profile.model: no model test/claude-none is offered",
        "{refused}"
    );
    let profile = serde_json::json!({
        "model": "test/claude-other", "thinkingLevel": "high", "maxTokens": 64000,
    });
    let opened = open(&mut ask, Some(profile));
    assert_eq!(current(&opened, "model"), "test/claude-other", "{opened}");
    assert_eq!(current(&opened, "thought_level"), "high", "{opened}");
    let profiled = opened["result"]["sessionId"].clone();
    let opened = open(&mut ask, Some(serde_json::json!({"maxTokens": 4096})));
    assert_eq!(current(&opened, "model"), "test/claude-test", "{opened}");
    let limited = opened["result"]["sessionId"].clone();
    let plain = open(&mut ask, None)["result"]["sessionId"].clone();

    let sent = |ask: &mut dyn FnMut(&str, serde_json::Value) -> serde_json::Value,
                session: &serde_json::Value| {
        let answer = ask(
            "session/prompt",
            serde_json::json!({"sessionId": session,
                "prompt": [{"type": "text", "text": "go"}]}),
        );
        assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
        let body = bodies.recv_timeout(Duration::from_secs(20)).unwrap();
        serde_json::from_str::<serde_json::Value>(&body).unwrap()
    };
    // The model's own limit caps the profile's.
    let body = sent(&mut ask, &profiled);
    assert_eq!(body["model"], "claude-other", "{body}");
    assert_eq!(body["max_tokens"], 12000, "{body}");
    assert_eq!(body["thinking"]["type"], "enabled", "{body}");
    let budget = body["thinking"]["budget_tokens"].clone();
    let body = sent(&mut ask, &limited);
    assert_eq!(body["model"], "claude-test", "{body}");
    assert_eq!(body["max_tokens"], 4096, "{body}");
    let body = sent(&mut ask, &plain);
    assert_eq!(body["max_tokens"], 16000, "{body}");

    // Choices in a profiled session last for it alone.
    let config = scratch.0.join("config/scramjet/settings.json");
    let recall = scratch.0.join("state/scramjet/last-used-models.json");
    let set = |ask: &mut dyn FnMut(&str, serde_json::Value) -> serde_json::Value,
               session: &serde_json::Value,
               option: &str,
               value: &str| {
        let changed = ask(
            "session/set_config_option",
            serde_json::json!({"sessionId": session, "configId": option, "value": value}),
        );
        assert!(changed["result"].is_object(), "{changed}");
    };
    set(&mut ask, &profiled, "thought_level", "low");
    let body = sent(&mut ask, &profiled);
    assert_ne!(body["thinking"]["budget_tokens"], budget, "{body}");
    set(&mut ask, &profiled, "model", "test/claude-test");
    set(&mut ask, &limited, "model", "test/claude-other");
    assert_eq!(
        std::fs::read_to_string(&config).unwrap(),
        r#"{"hideCredentials":"never"}"#
    );
    assert!(!recall.exists());
    // A session without a profile still saves them, as the full screen does.
    set(&mut ask, &plain, "model", "test/claude-other");
    set(&mut ask, &plain, "thought_level", "minimal");
    let saved: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&config).unwrap()).unwrap();
    assert_eq!(saved["defaultModel"], "claude-other", "{saved}");
    assert_eq!(saved["effortLevel"], "minimal", "{saved}");
    assert!(recall.exists());
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_bare_and_ephemeral_sessions_read_none_of_the_users_directories_and_leave_nothing() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-acp-bare-{}", std::process::id())));
    let (home, config, state) = (
        scratch.0.join("home"),
        scratch.0.join("config"),
        scratch.0.join("state"),
    );
    let (project, temporary) = (home.join("project"), scratch.0.join("tmp"));
    for directory in [&project, &config.join("scramjet"), &temporary] {
        std::fs::create_dir_all(directory).unwrap();
    }
    std::fs::create_dir_all(state.join("scramjet")).unwrap();
    let skill = home.join(".agents/skills/home-skill/SKILL.md");
    std::fs::create_dir_all(skill.parent().unwrap()).unwrap();
    std::fs::write(&skill, "---\nname: home-skill\ndescription: d\n---\nb\n").unwrap();
    std::fs::write(home.join("AGENTS.md"), "Home context.").unwrap();
    std::fs::write(config.join("scramjet/AGENTS.md"), "Config context.").unwrap();
    std::fs::write(project.join("AGENTS.md"), "Project context.").unwrap();
    let reply = [
        r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#.to_owned(),
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#.to_owned(),
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Done"}}"#.to_owned(),
        r#"{"type":"content_block_stop","index":0}"#.to_owned(),
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}"#.to_owned(),
        r#"{"type":"message_stop"}"#.to_owned(),
    ]
    .to_vec();
    let (port, bodies) = serve_events(vec![reply]);
    let models = serde_json::json!({"providers": {"test": {
        "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
        "models": [{"id": "claude-test", "contextWindow": 1000},
            {"id": "claude-other", "contextWindow": 1000}],
    }}});
    std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
    let settings = r#"{"hideCredentials": "never"}"#;
    std::fs::write(config.join("scramjet/settings.json"), settings).unwrap();
    let rates = state.join("scramjet/output-rates.json");
    std::fs::write(&rates, "{}").unwrap();
    let mut child = program(&binary())
        .args(["acp", "--retries", "0", "--bare", "--ephemeral"])
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", &config)
        .env("XDG_STATE_HOME", &state)
        .env("TMPDIR", &temporary)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let stdout = BufReader::new(child.stdout.take().unwrap());
    let (sent, messages) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in stdout.lines().map_while(Result::ok) {
            let _ = sent.send(serde_json::from_str::<serde_json::Value>(&line).unwrap());
        }
    });
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1}}),
    );
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let (opened, _) = until(&messages, |message| message["id"] == 2);
    let session = opened["result"]["sessionId"].clone();
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": "go"}]}}),
    );
    let (answer, _) = until(&messages, |message| message["id"] == 3);
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 4, "method": "session/set_config_option",
            "params": {"sessionId": session, "configId": "model",
                "value": "test/claude-other"}}),
    );
    let (changed, _) = until(&messages, |message| message["id"] == 4);
    assert!(changed["result"].is_object(), "{changed}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
    let body: serde_json::Value =
        serde_json::from_str(&bodies.recv_timeout(Duration::from_secs(20)).unwrap()).unwrap();
    let system = body["system"].to_string();
    assert!(system.contains("Project context."), "{system}");
    for left_out in ["home-skill", "Home context.", "Config context."] {
        assert!(!system.contains(left_out), "{left_out}: {system}");
    }
    let saved = std::fs::read_to_string(config.join("scramjet/settings.json")).unwrap();
    assert_eq!(saved, settings);
    assert_eq!(std::fs::read_to_string(&rates).unwrap(), "{}");
    let kept: Vec<_> = std::fs::read_dir(state.join("scramjet"))
        .unwrap()
        .flatten()
        .collect();
    assert_eq!(kept.len(), 1, "{kept:?}");
    let left = std::fs::read_dir(&temporary).unwrap().count();
    assert_eq!(left, 0, "the temporary directory holds what the run kept");
}

#[test]
#[cfg(unix)]
fn acp_sessions_take_the_id_the_client_names_as_their_files_name() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-named-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let reply = [
        r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#.to_owned(),
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#.to_owned(),
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Done"}}"#.to_owned(),
        r#"{"type":"content_block_stop","index":0}"#.to_owned(),
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}"#.to_owned(),
        r#"{"type":"message_stop"}"#.to_owned(),
    ]
    .to_vec();
    let (port, _bodies) = serve_events(vec![reply]);
    let saved = scratch.0.join("saved");
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 1000}]);
    let settings = serde_json::json!({"hideCredentials": "never"});
    let start = || {
        let given = ["--session-dir", saved.to_str().unwrap()];
        let (child, mut stdin, messages) =
            acp_models(&scratch.0, port, models.clone(), settings.clone(), &given);
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"protocolVersion": 1}}),
        );
        next(&messages);
        (child, stdin, messages)
    };
    let named = |stdin: &mut std::process::ChildStdin, id: u64, name: serde_json::Value| {
        let meta = serde_json::json!({"io.github.leanandmean.scramjet": {"sessionId": name}});
        send(
            stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "session/new",
                "params": {"cwd": project, "mcpServers": [], "_meta": meta}}),
        );
    };
    let (mut child, mut stdin, messages) = start();
    named(&mut stdin, 2, serde_json::json!("task-42"));
    let (opened, _) = until(&messages, |message| message["id"] == 2);
    assert_eq!(opened["result"]["sessionId"], "task-42", "{opened}");
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "session/prompt",
            "params": {"sessionId": "task-42", "prompt": [{"type": "text", "text": "go"}]}}),
    );
    let (answer, _) = until(&messages, |message| message["id"] == 3);
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    // The same id again, one that is no file's name and one of the wrong type are refused.
    for (id, name, said) in [
        (4, serde_json::json!("task-42"), "open on this connection"),
        (5, serde_json::json!("../x"), "must be 1 to 128"),
        (6, serde_json::json!(7), "must be 1 to 128"),
    ] {
        named(&mut stdin, id, name);
        let (refused, _) = until(&messages, |message| message["id"] == id);
        assert_eq!(refused["error"]["code"], -32602, "{refused}");
        let message = refused["error"]["message"].as_str().unwrap();
        assert!(message.contains(said), "{message}");
    }
    drop(stdin);
    assert!(child.wait().unwrap().success());
    let file = saved.join("task-42.jsonl");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        text.lines().count() > 2 && text.contains("\"Done\""),
        "{text}"
    );
    // Another process refuses the saved session's id for a new session, and resumes it.
    let (mut child, mut stdin, messages) = start();
    named(&mut stdin, 2, serde_json::json!("task-42"));
    let (refused, _) = until(&messages, |message| message["id"] == 2);
    let message = refused["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("exists") && message.contains("resume"),
        "{message}"
    );
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "session/resume",
            "params": {"sessionId": "task-42", "cwd": project, "mcpServers": []}}),
    );
    let (resumed, _) = until(&messages, |message| message["id"] == 3);
    assert_eq!(resumed["result"]["sessionId"], "task-42", "{resumed}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
}

/// The `tool_call` update and the completed one of a prompt turn in `project` whose reply
/// calls `name` with `input`, for a client offering `capabilities`.
#[cfg(unix)]
fn acp_call(
    scratch: &std::path::Path,
    project: &std::path::Path,
    name: &str,
    input: &serde_json::Value,
    capabilities: serde_json::Value,
) -> (serde_json::Value, serde_json::Value) {
    let (port, _bodies) = serve_call(name, input.clone());
    let (mut child, mut stdin, messages) = acp(scratch, port);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": capabilities}}),
    );
    next(&messages);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = next(&messages)["result"]["sessionId"].clone();
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": "go"}]}}),
    );
    let (answer, updates) = until(&messages, |message| message.get("id").is_some());
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
    let update = |found: &dyn Fn(&serde_json::Value) -> bool| {
        (updates.iter())
            .map(|message| message["params"]["update"].clone())
            .find(|update| found(update))
            .unwrap()
    };
    (
        update(&|update| update["sessionUpdate"] == "tool_call"),
        update(&|update| update["status"] == "completed"),
    )
}

#[test]
#[cfg(unix)]
fn acp_shows_calls_running_together_as_they_run() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-together-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let project = std::fs::canonicalize(project).unwrap();
    let calls = [
        ("bash", serde_json::json!({"command": "sleep 1; echo slow"})),
        (
            "write",
            serde_json::json!({"path": "b.txt", "content": "new\n"}),
        ),
    ];
    let mut reply = vec![
        r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#.to_owned(),
    ];
    for (index, (name, input)) in calls.iter().enumerate() {
        reply.extend([
            serde_json::json!({"type": "content_block_start", "index": index, "content_block":
                {"type": "tool_use", "id": format!("toolu_{index}"), "name": name, "input": {}}})
            .to_string(),
            serde_json::json!({"type": "content_block_delta", "index": index,
                "delta": {"type": "input_json_delta", "partial_json": input.to_string()}})
            .to_string(),
            serde_json::json!({"type": "content_block_stop", "index": index}).to_string(),
        ]);
    }
    reply.extend([
        r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":4}}"#.to_owned(),
        r#"{"type":"message_stop"}"#.to_owned(),
    ]);
    let mut replies = call_events("read", serde_json::json!({}));
    replies[0] = reply;
    let (port, _bodies) = serve_events(replies);
    let (mut child, mut stdin, messages) = acp(&scratch.0, port);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": {}}}),
    );
    next(&messages);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = next(&messages)["result"]["sessionId"].clone();
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": "go"}]}}),
    );
    let (answer, updates) = until(&messages, |message| message.get("id").is_some());
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
    let updates: Vec<_> = (updates.iter())
        .map(|message| message["params"]["update"].clone())
        .filter(|update| update["toolCallId"].is_string())
        .collect();
    let announced = |id: &str| {
        (updates.iter()).position(|u| u["sessionUpdate"] == "tool_call" && u["toolCallId"] == id)
    };
    let completed = |id: &str| {
        (updates.iter()).position(|u| u["status"] == "completed" && u["toolCallId"] == id)
    };
    // The write is shown while the command it waits for runs, and as making its file.
    let (bash, write) = (announced("call-1").unwrap(), announced("call-2").unwrap());
    assert_eq!(updates[bash]["name"], "bash", "{updates:?}");
    assert_eq!(updates[write]["name"], "write", "{updates:?}");
    let bash_done = completed("call-1").unwrap();
    assert!(write < bash_done, "{updates:?}");
    let text = &updates[bash_done]["content"][0]["content"]["text"];
    assert!(text.as_str().unwrap().contains("slow"), "{text}");
    assert_eq!(
        updates[completed("call-2").unwrap()]["content"],
        serde_json::json!([{"type": "diff", "path": project.join("b.txt"), "oldText": null,
            "newText": "new\n"}])
    );
}

#[test]
#[cfg(unix)]
fn acp_prompts_carry_images() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-image-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let (port, bodies) = serve_bash_call("sleep 2; echo seen");
    let (mut child, mut stdin, messages) = acp(&scratch.0, port);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": {}}}),
    );
    let initialized = next(&messages);
    let capabilities = &initialized["result"]["agentCapabilities"]["promptCapabilities"];
    assert_eq!(capabilities["image"], true, "{initialized}");
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = next(&messages)["result"]["sessionId"].clone();
    next(&messages);
    next(&messages);
    let mut png = Vec::new();
    image::RgbImage::new(2, 2)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let encoded = |bytes: &[u8]| {
        const ALPHABET: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut text = String::new();
        for chunk in bytes.chunks(3) {
            let word = (chunk.iter().enumerate()).fold(0u32, |word, (at, byte)| {
                word | u32::from(*byte) << (16 - 8 * at)
            });
            for at in 0..4 {
                text.push(match at <= chunk.len() {
                    true => ALPHABET[(word >> (18 - 6 * at) & 63) as usize] as char,
                    false => '=',
                });
            }
        }
        text
    };
    let prompt_with = |id: u64, text: &str, data: &str| {
        serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "session/prompt",
        "params": {"sessionId": session, "prompt": [
            {"type": "text", "text": text},
            {"type": "image", "mimeType": "image/png", "data": data},
        ]}})
    };
    let prompt = |id: u64, data: &str| prompt_with(id, "/model what is this?", data);
    // Not an image: refused before the turn, which sends nothing.
    send(&mut stdin, prompt(3, &encoded(b"plain text")));
    let refused = next(&messages);
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
    // With an image, a `/` starts no command: the text and the image go to the model.
    // The client shows its own prompt: no `user_message_chunk` comes back for it.
    send(&mut stdin, prompt(4, &encoded(&png)));
    let (_, before) = until(&messages, |message| {
        message["params"]["update"]["status"] == "in_progress"
    });
    assert!(
        (before.iter()).all(|message| {
            message["params"]["update"]["sessionUpdate"] != "user_message_chunk"
        }),
        "{before:?}"
    );
    // During the turn, one that is not an image is refused; one that is goes as a file's path
    // before the text, as the full screen pastes it.
    send(&mut stdin, prompt_with(5, "and this", &encoded(b"plain")));
    let (refused, _) = until(&messages, |message| message.get("id").is_some());
    assert_eq!(refused["id"], 5);
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
    send(
        &mut stdin,
        prompt_with(6, "/model and this?", &encoded(&png)),
    );
    for _ in 0..2 {
        let (answer, _) = until(&messages, |message| message.get("id").is_some());
        assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    }
    let body = bodies.recv_timeout(Duration::from_secs(20)).unwrap();
    assert!(body.contains("/model what is this?"), "{body}");
    assert!(body.contains(&encoded(&png)), "{body}");
    let steered: serde_json::Value =
        serde_json::from_str(&bodies.recv_timeout(Duration::from_secs(20)).unwrap()).unwrap();
    let last = steered["messages"].as_array().unwrap().last().unwrap();
    let text = (last["content"].as_array().unwrap().last().unwrap())["text"]
        .as_str()
        .unwrap();
    let (path, rest) = text.split_once(' ').unwrap();
    assert_eq!(rest, "/model and this?", "{text}");
    assert_eq!(std::fs::read(path).unwrap(), png);
    std::fs::remove_file(path).unwrap();
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_tool_calls_carry_their_input_locations_and_diffs() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-acp-edit-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let project = std::fs::canonicalize(project).unwrap();
    let path = project.join("a.txt");
    std::fs::write(&path, "one\n").unwrap();
    let input =
        serde_json::json!({"path": "a.txt", "edits": [{"oldText": "one", "newText": "two"}]});
    let none = || serde_json::json!({});
    let (call, completed) = acp_call(&scratch.0, &project, "edit", &input, none());
    assert_eq!(call["kind"], "edit", "{call}");
    assert_eq!(call["rawInput"], input);
    assert_eq!(call["locations"], serde_json::json!([{"path": path}]));
    // Only ACP's diff, which such a client draws: the fenced one would show it twice.
    let diff =
        serde_json::json!({"type": "diff", "path": path, "oldText": "one", "newText": "two"});
    assert_eq!(
        completed["content"],
        serde_json::json!([diff]),
        "{completed}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "two\n");
    // A client knowing Scramjet's extensions gets the fenced diff first, with its context.
    let ours = serde_json::json!({"_meta": {"io.github.leanandmean.scramjet": {}}});
    let input =
        serde_json::json!({"path": "a.txt", "edits": [{"oldText": "two", "newText": "three"}]});
    let (_, completed) = acp_call(&scratch.0, &project, "edit", &input, ours);
    let text = completed["content"][0]["content"]["text"]
        .as_str()
        .unwrap_or_default();
    assert!(
        text.starts_with("```diff\n") && text.contains("+1 three"),
        "{completed}"
    );
    assert_eq!(completed["content"][1]["type"], "diff", "{completed}");
    // A write making its file: a diff from nothing; one replacing a file: its output only.
    let input = serde_json::json!({"path": "b.txt", "content": "new\n"});
    let (_, completed) = acp_call(&scratch.0, &project, "write", &input, none());
    let path = project.join("b.txt");
    assert_eq!(
        completed["content"],
        serde_json::json!([{"type": "diff", "path": path, "oldText": null, "newText": "new\n"}]),
        "{completed}"
    );
    let (_, completed) = acp_call(&scratch.0, &project, "write", &input, none());
    let content = completed["content"].as_array().unwrap();
    assert_eq!(content.len(), 1, "{completed}");
    assert_eq!(content[0]["type"], "content", "{completed}");
}

#[test]
#[cfg(unix)]
fn acp_shows_commands_as_terminals_to_a_client_that_takes_their_output() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-terminal-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let project = std::fs::canonicalize(project).unwrap();
    let (port, _bodies) = serve_bash_call("echo ran-it");
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 1000}]);
    let settings = serde_json::json!({"hideCredentials": "never"});
    let (mut child, mut stdin, messages) =
        acp_models(&scratch.0, port, models, settings, &["--ask"]);
    let mut ids = 0;
    let mut request = |stdin: &mut std::process::ChildStdin, method: &str, params| {
        ids += 1;
        send(
            stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": ids, "method": method, "params": params}),
        );
        ids
    };
    // Zed's capability.
    let capabilities = serde_json::json!({"_meta": {"terminal_output": true}});
    let id = request(
        &mut stdin,
        "initialize",
        serde_json::json!({"protocolVersion": 1, "clientCapabilities": capabilities}),
    );
    until(&messages, |message| message["id"] == id);
    let params = serde_json::json!({"cwd": project, "mcpServers": []});
    let id = request(&mut stdin, "session/new", params);
    let session = until(&messages, |message| message["id"] == id).0["result"]["sessionId"].clone();
    let prompt = serde_json::json!([{"type": "text", "text": "go"}]);
    let id = request(
        &mut stdin,
        "session/prompt",
        serde_json::json!({"sessionId": session, "prompt": prompt}),
    );
    let (asked, before) = until(&messages, |message| {
        message["method"] == "session/request_permission"
    });
    let updates = |messages: &[serde_json::Value]| -> Vec<serde_json::Value> {
        (messages.iter())
            .map(|message| message["params"]["update"].clone())
            .filter(|update| update["toolCallId"] == "call-1")
            .collect()
    };
    let terminal = serde_json::json!({"type": "terminal", "terminalId": "call-1"});
    let call = &updates(&before)[0];
    assert_eq!(call["sessionUpdate"], "tool_call", "{call}");
    assert_eq!(call["kind"], "execute");
    assert_eq!(call["content"], serde_json::json!([terminal]));
    assert_eq!(
        call["_meta"]["terminal_info"],
        serde_json::json!({"terminal_id": "call-1", "cwd": project})
    );
    // The request's content replaces the call's: it keeps the terminal.
    let content = &asked["params"]["toolCall"]["content"];
    assert_eq!(content[0], terminal, "{asked}");
    assert!(content[1].to_string().contains("Run in"), "{asked}");
    let outcome = serde_json::json!({"outcome": "selected", "optionId": "allow_once"});
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": asked["id"], "result": {"outcome": outcome}}),
    );
    let (ended, after) = until(&messages, |message| message["id"] == id);
    assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
    let ran = |updates: &[serde_json::Value]| {
        let done = (updates.iter())
            .find(|update| update["status"] == "completed")
            .unwrap()
            .clone();
        assert_eq!(done["sessionUpdate"], "tool_call_update", "{done}");
        assert!(done.get("content").is_none(), "{done}");
        let output = &done["_meta"]["terminal_output"];
        assert_eq!(output["terminal_id"], "call-1");
        assert_eq!(
            output["data"], "\u{1b}[H\u{1b}[2J\u{1b}[3Jran-it\n",
            "{done}"
        );
        assert_eq!(
            done["_meta"]["terminal_exit"],
            serde_json::json!({"terminal_id": "call-1", "exit_code": null, "signal": null})
        );
    };
    ran(&updates(&after));
    let id = request(
        &mut stdin,
        "session/close",
        serde_json::json!({"sessionId": session}),
    );
    until(&messages, |message| message["id"] == id);
    // Replayed, the call is not one `tool_call` with its result: Zed takes a terminal's
    // output only from the updates after it.
    let params = serde_json::json!({"sessionId": session, "cwd": project, "mcpServers": []});
    let id = request(&mut stdin, "session/load", params);
    let (loaded, replayed) = until(&messages, |message| message["id"] == id);
    assert!(loaded.get("error").is_none(), "{loaded}");
    let replayed = updates(&replayed);
    assert_eq!(replayed[0]["sessionUpdate"], "tool_call", "{replayed:?}");
    assert_eq!(replayed[0]["content"], serde_json::json!([terminal]));
    assert!(replayed[0]["_meta"]["terminal_output"].is_null());
    ran(&replayed);
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_gives_commands_output_as_raw_output_to_a_client_that_reads_it_there() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-acp-raw-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let project = std::fs::canonicalize(project).unwrap();
    let (port, _bodies) = serve_bash_call("echo ran-it");
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 1000}]);
    let settings = serde_json::json!({"hideCredentials": "never"});
    let (mut child, mut stdin, messages) =
        acp_models(&scratch.0, port, models, settings, &["--ask"]);
    let mut ids = 0;
    let mut request = |stdin: &mut std::process::ChildStdin, method: &str, params| {
        ids += 1;
        send(
            stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": ids, "method": method, "params": params}),
        );
        ids
    };
    // JetBrains' capability (PyCharm 2026.3).
    let capabilities =
        serde_json::json!({"terminal": false, "_meta": {"terminal_output_delta": true}});
    let id = request(
        &mut stdin,
        "initialize",
        serde_json::json!({"protocolVersion": 1, "clientCapabilities": capabilities}),
    );
    until(&messages, |message| message["id"] == id);
    let params = serde_json::json!({"cwd": project, "mcpServers": []});
    let id = request(&mut stdin, "session/new", params);
    let session = until(&messages, |message| message["id"] == id).0["result"]["sessionId"].clone();
    let prompt = serde_json::json!([{"type": "text", "text": "go"}]);
    let id = request(
        &mut stdin,
        "session/prompt",
        serde_json::json!({"sessionId": session, "prompt": prompt}),
    );
    let (asked, _) = until(&messages, |message| {
        message["method"] == "session/request_permission"
    });
    let outcome = serde_json::json!({"outcome": "selected", "optionId": "allow_once"});
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": asked["id"], "result": {"outcome": outcome}}),
    );
    let (ended, after) = until(&messages, |message| message["id"] == id);
    assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
    let done = |messages: &[serde_json::Value]| {
        (messages.iter())
            .map(|message| message["params"]["update"].clone())
            .find(|update| update["toolCallId"] == "call-1" && update["status"] == "completed")
            .unwrap()
    };
    // Text content would show as the call's summary, in place of the command.
    let ran = done(&after);
    assert_eq!(ran["sessionUpdate"], "tool_call_update", "{ran}");
    assert_eq!(ran["content"], serde_json::json!([]), "{ran}");
    assert_eq!(
        ran["rawOutput"],
        serde_json::json!({"formatted_output": "ran-it\n"})
    );
    assert!(ran.get("_meta").is_none(), "{ran}");
    let id = request(
        &mut stdin,
        "session/close",
        serde_json::json!({"sessionId": session}),
    );
    until(&messages, |message| message["id"] == id);
    let params = serde_json::json!({"sessionId": session, "cwd": project, "mcpServers": []});
    let id = request(&mut stdin, "session/load", params);
    let (loaded, replayed) = until(&messages, |message| message["id"] == id);
    assert!(loaded.get("error").is_none(), "{loaded}");
    let replayed = done(&replayed);
    assert_eq!(replayed["sessionUpdate"], "tool_call", "{replayed}");
    assert_eq!(replayed["title"], "echo ran-it", "{replayed}");
    assert_eq!(replayed["rawOutput"], ran["rawOutput"], "{replayed}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_subagent_calls_carry_their_children() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-child-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let agents = scratch.0.join("config/scramjet/agents");
    std::fs::create_dir_all(&agents).unwrap();
    let agent = "---\nname: helper\ndescription: Helps.\ntools: Read\n---\n\nHelp.\n";
    std::fs::write(agents.join("helper.md"), agent).unwrap();
    let start = |id: &str| {
        serde_json::json!({"type": "message_start", "message": {"id": id,
            "usage": {"input_tokens": 3, "output_tokens": 1}}})
        .to_string()
    };
    let end = |reason: &str| {
        [
            r#"{"type":"content_block_stop","index":0}"#.to_owned(),
            serde_json::json!({"type": "message_delta", "delta": {"stop_reason": reason},
                "usage": {"output_tokens": 4}})
            .to_string(),
            r#"{"type":"message_stop"}"#.to_owned(),
        ]
    };
    let text = |id: &str, text: &str| {
        let mut events = vec![
            start(id),
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#
                .to_owned(),
            serde_json::json!({"type": "content_block_delta", "index": 0,
                "delta": {"type": "text_delta", "text": text}})
            .to_string(),
        ];
        events.extend(end("end_turn"));
        events
    };
    let input = serde_json::json!({"agent": "helper", "task": "look around"}).to_string();
    let mut call = vec![
        start("msg_1"),
        serde_json::json!({"type": "content_block_start", "index": 0,
            "content_block": {"type": "tool_use", "id": "toolu_1", "name": "subagent",
                "input": {}}})
        .to_string(),
        serde_json::json!({"type": "content_block_delta", "index": 0,
            "delta": {"type": "input_json_delta", "partial_json": input}})
        .to_string(),
    ];
    call.extend(end("tool_use"));
    let (port, _bodies) = serve_events(vec![
        call,
        text("msg_2", "Found it."),
        text("msg_3", "Done."),
    ]);
    let (mut child, mut stdin, messages) = acp(&scratch.0, port);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": {}}}),
    );
    next(&messages);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = next(&messages)["result"]["sessionId"].clone();
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": "go"}]}}),
    );
    let (answer, updates) = until(&messages, |message| message.get("id").is_some());
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
    let calls: Vec<&serde_json::Value> = (updates.iter())
        .map(|message| &message["params"]["update"])
        .filter(|update| update["sessionUpdate"] == "tool_call_update")
        .collect();
    let children = |update: &serde_json::Value| {
        update["_meta"]["io.github.leanandmean.scramjet"]["children"].clone()
    };
    // While it runs: the child as it starts, then with its reply, and a line of each.
    let running = (calls.iter())
        .find(|update| children(update)["runs"][0]["state"] == "running")
        .unwrap_or_else(|| panic!("{calls:?}"));
    let run = &children(running)["runs"][0];
    assert_eq!(run["agent"], "helper", "{running}");
    assert_eq!(run["task"], "look around", "{running}");
    assert_eq!(children(running)["mode"], "single", "{running}");
    let line = running["content"][0]["content"]["text"].as_str().unwrap();
    assert!(line.contains("helper"), "{running}");
    let completed = (calls.iter())
        .find(|update| update["status"] == "completed")
        .unwrap_or_else(|| panic!("{calls:?}"));
    let run = &children(completed)["runs"][0];
    assert_eq!(run["state"], "done", "{completed}");
    assert_eq!(run["items"], serde_json::json!([{"text": "Found it."}]));
    assert!(completed.to_string().contains("Found it."), "{completed}");
}

#[test]
#[cfg(unix)]
fn acp_sessions_start_the_clients_mcp_servers() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-acp-mcp-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let log = scratch.0.join("mcp.log");
    let input = serde_json::json!({"server": "editor", "tool": "echo",
        "arguments": {"text": "from-client"}});
    let (port, bodies) = serve_call("mcp_call", input);
    let (mut child, mut stdin, messages) = acp(&scratch.0, port);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": {}}}),
    );
    let initialized = next(&messages);
    let capabilities = &initialized["result"]["agentCapabilities"]["mcpCapabilities"];
    assert_eq!(capabilities["http"], true, "{initialized}");
    let new = |id: u64, servers: serde_json::Value| {
        serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "session/new",
            "params": {"cwd": project, "mcpServers": servers}})
    };
    send(
        &mut stdin,
        new(
            2,
            serde_json::json!([{"type": "sse", "name": "old", "url": "http://127.0.0.1:1/",
            "headers": []}]),
        ),
    );
    let refused = next(&messages);
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
    let server = repository().join("tests/support/mcp_server.py");
    let mut web = Command::new("python3")
        .arg(repository().join("tests/support/mcp_http_server.py"))
        .env("MCP_TEST_TOKEN", "client-token")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut port = String::new();
    BufReader::new(web.stdout.take().unwrap())
        .read_line(&mut port)
        .unwrap();
    let url = format!("http://127.0.0.1:{}/mcp", port.trim());
    send(
        &mut stdin,
        new(
            3,
            serde_json::json!([
                {"name": "editor", "command": "python3", "args": [server],
                    "env": [{"name": "MCP_TEST_LOG", "value": log}]},
                {"type": "http", "name": "web", "url": url,
                    "headers": [{"name": "Authorization", "value": "Bearer client-token"}]},
            ]),
        ),
    );
    let session = next(&messages)["result"]["sessionId"].clone();
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 4, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": "go"}]}}),
    );
    let (answer, updates) = until(&messages, |message| message.get("id").is_some());
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    let completed = (updates.iter())
        .find(|message| message["params"]["update"]["status"] == "completed")
        .unwrap();
    assert!(
        completed.to_string().contains("echo: from-client"),
        "{completed}"
    );
    let first = bodies.recv_timeout(Duration::from_secs(20)).unwrap();
    assert!(first.contains("- editor: Tools for scramjet-rs's tests"));
    assert!(first.contains("- web: Remote tools for scramjet-rs's tests"));
    drop(stdin);
    assert!(child.wait().unwrap().success());
    web.kill().unwrap();
    web.wait().unwrap();
    assert!(
        std::fs::read_to_string(&log)
            .unwrap()
            .contains("tools/call")
    );
}

#[test]
#[cfg(unix)]
fn acp_lists_reconnects_enables_and_disables_mcp_servers_as_slash_mcp() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-mcp-list-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let server = repository().join("tests/support/mcp_server.py");
    let program = serde_json::json!({"command": "python3", "args": [server, "--key=secret-arg"]});
    let settings = serde_json::json!({"hideCredentials": "never",
        "mcpServers": {"editor": program, "kept": program, "mine": program,
            "broken": {"command": "python3", "args": [server],
                "env": {"MCP_TEST_MODE": "exit"}}},
        "disabledMcpServers": ["kept", "mine"]});
    let (mut child, mut stdin, messages) = acp_with(&scratch.0, 1, settings, &[]);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": {}}}),
    );
    let offered = next(&messages)["result"]["_meta"]["io.github.leanandmean.scramjet"].clone();
    assert!(
        (offered["methods"].as_array().unwrap().iter())
            .any(|method| method == "_io.github.leanandmean.scramjet/mcp"),
        "{offered}"
    );
    // The client's `mine` in place of the settings' disabled one.
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": [
                {"name": "mine", "command": "python3", "args": [server], "env": []}]}}),
    );
    let session = next(&messages)["result"]["sessionId"].clone();
    let mut id = 2;
    let mut mcp = |params: serde_json::Value| {
        id += 1;
        let mut params = params;
        if params.get("sessionId").is_none() {
            params["sessionId"] = session.clone();
        }
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": id,
                "method": "_io.github.leanandmean.scramjet/mcp", "params": params}),
        );
        until(&messages, |message| message["id"] == id).0
    };
    let reconnected = mcp(serde_json::json!({"action": "reconnect"}));
    let servers = reconnected["result"]["servers"].as_array().unwrap().clone();
    let named = |name: &str| {
        (servers.iter())
            .find(|server| server["name"] == name)
            .unwrap_or_else(|| panic!("{reconnected}"))
            .clone()
    };
    let editor = named("editor");
    assert_eq!(editor["state"], "ready", "{reconnected}");
    assert_eq!(editor["command"], "python3", "{reconnected}");
    assert!(editor["tools"].as_array().unwrap().contains(&"echo".into()));
    assert_eq!(named("broken")["state"], "failed", "{reconnected}");
    assert!(named("broken")["error"].is_string(), "{reconnected}");
    assert_eq!(named("mine")["state"], "ready", "{reconnected}");
    assert_eq!(named("kept")["state"], "disabled", "{reconnected}");
    // A program's arguments may hold a key: only its name is given.
    assert!(
        !reconnected.to_string().contains("secret-arg"),
        "{reconnected}"
    );

    let disabled = mcp(serde_json::json!({"action": "disable", "server": "editor"}));
    let editor = &disabled["result"]["servers"].as_array().unwrap();
    let editor = editor
        .iter()
        .find(|server| server["name"] == "editor")
        .unwrap();
    assert_eq!(editor["state"], "disabled", "{disabled}");
    let saved = || -> serde_json::Value {
        let file = scratch.0.join("config/scramjet/settings.json");
        serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
    };
    assert_eq!(
        saved()["disabledMcpServers"],
        serde_json::json!(["kept", "mine", "editor"])
    );
    let refused = mcp(serde_json::json!({"action": "reconnect", "server": "editor"}));
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
    let refused = mcp(serde_json::json!({"action": "disable", "server": "mine"}));
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
    let refused = mcp(serde_json::json!({"action": "enable", "server": "nobody"}));
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("nobody")
    );
    let refused = mcp(serde_json::json!({"action": "restart"}));
    assert_eq!(refused["error"]["code"], -32602, "{refused}");

    // All the settings' servers; the file's `mine` stays, as the client's is not the settings'.
    let enabled = mcp(serde_json::json!({"action": "enable", "server": "all"}));
    assert!(enabled["result"]["servers"].is_array(), "{enabled}");
    assert_eq!(saved()["disabledMcpServers"], serde_json::json!(["mine"]));
    let listed = mcp(serde_json::json!({}));
    let servers = listed["result"]["servers"].as_array().unwrap();
    assert_eq!(servers.len(), 4, "{listed}");
    assert!(
        (servers.iter()).all(|server| server["state"] != "disabled"),
        "{listed}"
    );
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_shows_compactions_and_what_commands_sent() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-compact-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    let skill = project.join(".scramjet/kit/skills/greet");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::create_dir_all(project.join(".scramjet/kit/commands")).unwrap();
    let file = "---\nname: greet\ndescription: Greets.\n---\n\nSay hello.\n";
    std::fs::write(skill.join("SKILL.md"), file).unwrap();
    let reply = |text: &str, input: u64| {
        [
            serde_json::json!({"type": "message_start", "message": {"id": "msg_1",
                "usage": {"input_tokens": input, "output_tokens": 1}}})
            .to_string(),
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#.to_owned(),
            serde_json::json!({"type": "content_block_delta", "index": 0,
                "delta": {"type": "text_delta", "text": text}})
            .to_string(),
            r#"{"type":"content_block_stop","index":0}"#.to_owned(),
            r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}"#.to_owned(),
            r#"{"type":"message_stop"}"#.to_owned(),
        ]
        .to_vec()
    };
    let settings = serde_json::json!({"hideCredentials": "never",
        "compaction": {"reserveTokens": 100, "keepRecentTokens": 1}});
    // The second turn fills the window (1000 tokens, less the reserve), so it compacts after.
    for offered in [true, false] {
        let replies = vec![
            reply("Hello.", 3),
            reply("Again.", 950),
            reply("The summary.", 3),
        ];
        let (port, _bodies) = serve_events(replies);
        let (mut child, mut stdin, messages) = acp_with(&scratch.0, port, settings.clone(), &[]);
        let capabilities = match offered {
            true => serde_json::json!({"session": {"compaction": {}}}),
            false => serde_json::json!({}),
        };
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"protocolVersion": 1, "clientCapabilities": capabilities}}),
        );
        next(&messages);
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
                "params": {"cwd": project, "mcpServers": []}}),
        );
        let session = next(&messages)["result"]["sessionId"].clone();
        let mut turn = |id: u64, text: &str| {
            send(
                &mut stdin,
                serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "session/prompt",
                    "params": {"sessionId": session,
                        "prompt": [{"type": "text", "text": text}]}}),
            );
            let (answer, updates) = until(&messages, |message| message.get("id").is_some());
            assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
            (updates.into_iter())
                .map(|message| message["params"]["update"].clone())
                .collect::<Vec<_>>()
        };
        let first = turn(3, "/skill:greet world");
        let sent = (first.iter())
            .find(|update| update["sessionUpdate"] == "user_message_chunk")
            .unwrap_or_else(|| panic!("no expansion in {first:?}"));
        assert!(
            sent["content"]["text"]
                .as_str()
                .unwrap()
                .ends_with("Say hello.\n</skill>\n\nworld"),
            "{sent}"
        );
        assert_eq!(
            sent["_meta"]["io.github.leanandmean.scramjet"]["expands"],
            "/skill:greet world"
        );
        let second = turn(4, "more");
        let compactions: Vec<_> = (second.iter())
            .filter(|update| update["sessionUpdate"] == "compaction_update")
            .collect();
        match offered {
            true => {
                assert_eq!(compactions.len(), 2, "{second:?}");
                assert_eq!(compactions[0]["status"], "in_progress");
                assert_eq!(compactions[1]["status"], "completed");
                assert_eq!(
                    compactions[0]["compactionId"],
                    compactions[1]["compactionId"]
                );
                let summary = compactions[1]["summary"][0]["text"].as_str().unwrap();
                assert!(summary.contains("The summary."), "{summary}");
                let meta = &compactions[1]["_meta"]["io.github.leanandmean.scramjet"];
                assert!(meta["keptItems"].as_u64().is_some(), "{meta}");
                assert_eq!(meta["automatic"], "threshold", "{meta}");
                assert!(
                    meta["reason"].as_str().unwrap().starts_with("Automatic"),
                    "{meta}"
                );
                send(
                    &mut stdin,
                    serde_json::json!({"jsonrpc": "2.0", "id": 5, "method": "session/load",
                        "params": {"sessionId": session, "cwd": project, "mcpServers": []}}),
                );
                let (answer, replayed) = until(&messages, |message| message.get("id").is_some());
                assert!(answer.get("result").is_some(), "{answer}");
                let replayed: Vec<_> = (replayed.iter())
                    .map(|message| &message["params"]["update"])
                    .filter(|update| update["sessionUpdate"] == "compaction_update")
                    .collect();
                assert_eq!(replayed.len(), 1, "{replayed:?}");
                assert_eq!(replayed[0]["summary"], compactions[1]["summary"]);
                let again = &replayed[0]["_meta"]["io.github.leanandmean.scramjet"];
                for key in ["tokensBefore", "keptItems", "automatic", "reason"] {
                    assert_eq!(again[key], meta[key], "{key}: {again}");
                }
            }
            false => {
                assert!(compactions.is_empty(), "{second:?}");
                let said = (second.iter())
                    .find(|update| {
                        update["sessionUpdate"] == "agent_message_chunk"
                            && update["content"]["text"]
                                .as_str()
                                .is_some_and(|text| text.starts_with("Context compacted."))
                    })
                    .unwrap_or_else(|| panic!("no compaction message in {second:?}"));
                assert!(
                    said["messageId"]
                        .as_str()
                        .unwrap()
                        .starts_with("compaction-")
                );
            }
        }
        drop(stdin);
        assert!(child.wait().unwrap().success());
    }
}

#[test]
#[cfg(unix)]
fn acp_compacts_and_renames_sessions_through_the_extensions() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-rename-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let reply = |text: &str| {
        [
            r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#.to_owned(),
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#.to_owned(),
            serde_json::json!({"type": "content_block_delta", "index": 0,
                "delta": {"type": "text_delta", "text": text}})
            .to_string(),
            r#"{"type":"content_block_stop","index":0}"#.to_owned(),
            r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}"#.to_owned(),
            r#"{"type":"message_stop"}"#.to_owned(),
        ]
        .to_vec()
    };
    // Summaries are held, so that a prompt or a cancel comes during the compaction.
    let replies = [reply("Hello."), reply("Again.")]
        .into_iter()
        .chain(std::iter::repeat_n(reply("The summary."), 8))
        .collect();
    let (port, bodies) = serve_events_after(replies, |n| match n {
        0 | 1 => Duration::ZERO,
        _ => Duration::from_millis(500),
    });
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 1000}]);
    let settings = serde_json::json!({"hideCredentials": "never",
        "compaction": {"reserveTokens": 100, "keepRecentTokens": 1}});
    let (mut child, mut stdin, messages) = acp_models(&scratch.0, port, models, settings, &[]);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1,
                "clientCapabilities": {"session": {"compaction": {}}}}}),
    );
    let offered = &next(&messages)["result"]["_meta"]["io.github.leanandmean.scramjet"];
    assert_eq!(offered["version"], 1, "{offered}");
    assert!(
        (offered["methods"].as_array().unwrap().iter())
            .any(|method| method == "_io.github.leanandmean.scramjet/compact"),
        "{offered}"
    );
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = next(&messages)["result"]["sessionId"].clone();
    let prompt = |id: u64, text: &str| {
        serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": text}]}})
    };
    let compact = |id: u64| {
        serde_json::json!({"jsonrpc": "2.0", "id": id,
            "method": "_io.github.leanandmean.scramjet/compact",
            "params": {"sessionId": session, "instructions": "Keep the names."}})
    };
    for (id, text) in [(3, "first"), (4, "second")] {
        send(&mut stdin, prompt(id, text));
        let (answer, _) = until(&messages, |message| message.get("id").is_some());
        assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    }
    send(&mut stdin, compact(5));
    send(&mut stdin, compact(6));
    send(&mut stdin, prompt(7, "after it"));
    // The compaction may begin before or after the refusal goes out.
    let (refused, mut updates) = until(&messages, |message| message.get("id").is_some());
    assert_eq!(refused["id"], 6, "{refused}");
    assert_eq!(refused["error"]["code"], -32602);
    assert_eq!(refused["error"]["message"], "a turn is running");
    let (compacted, more) = until(&messages, |message| message.get("id").is_some());
    updates.extend(more);
    assert_eq!(compacted["id"], 5, "{compacted}");
    assert_eq!(compacted["result"]["compacted"], true, "{compacted}");
    let statuses: Vec<_> = (updates.iter())
        .map(|message| &message["params"]["update"])
        .filter(|update| update["sessionUpdate"] == "compaction_update")
        .map(|update| update["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuses, ["in_progress", "completed"], "{updates:?}");
    let (turned, _) = until(&messages, |message| message.get("id").is_some());
    assert_eq!(turned["id"], 7, "{turned}");
    assert_eq!(turned["result"]["stopReason"], "end_turn", "{turned}");
    let bodies: Vec<String> =
        std::iter::from_fn(|| bodies.recv_timeout(Duration::from_secs(2)).ok()).collect();
    assert!(bodies[2].contains("Keep the names."), "{}", bodies[2]);
    let last = bodies.last().unwrap();
    assert!(
        last.contains("after it") && last.contains("The summary."),
        "{last}"
    );

    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 8,
            "method": "_io.github.leanandmean.scramjet/rename",
            "params": {"sessionId": session, "name": " "}}),
    );
    assert_eq!(next(&messages)["error"]["message"], "name is required");
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 9,
            "method": "_io.github.leanandmean.scramjet/rename",
            "params": {"sessionId": session, "name": "My work"}}),
    );
    let renamed = next(&messages);
    assert_eq!(renamed["id"], 9, "{renamed}");
    assert_eq!(renamed["result"], serde_json::json!({}));
    let info = &next(&messages)["params"]["update"];
    assert_eq!(info["sessionUpdate"], "session_info_update", "{info}");
    assert_eq!(info["title"], "My work");
    assert!(info["updatedAt"].as_str().unwrap().ends_with('Z'), "{info}");
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 10, "method": "session/list",
            "params": {"cwd": project}}),
    );
    let listed = next(&messages);
    assert_eq!(
        listed["result"]["sessions"][0]["title"], "My work",
        "{listed}"
    );

    send(&mut stdin, compact(11));
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "method": "session/cancel",
            "params": {"sessionId": session}}),
    );
    let (cancelled, _) = until(&messages, |message| message.get("id").is_some());
    assert_eq!(cancelled["id"], 11, "{cancelled}");
    assert_eq!(cancelled["error"]["code"], -32800, "{cancelled}");
    send(&mut stdin, prompt(12, "still here"));
    let (answer, _) = until(&messages, |message| message.get("id").is_some());
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_reloads_the_settings_commands_and_models_through_the_extension() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-reload-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let reply = [
        r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hello."}}"#,
        r#"{"type":"content_block_stop","index":0}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}"#,
        r#"{"type":"message_stop"}"#,
    ]
    .map(str::to_owned)
    .to_vec();
    // Held, so that the reload comes during the turn.
    let (port, _bodies) = serve_events_after(vec![reply], |_| Duration::from_millis(500));
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 1000}]);
    let settings = serde_json::json!({"hideCredentials": "never"});
    let (mut child, mut stdin, messages) = acp_models(&scratch.0, port, models, settings, &[]);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1,
                "clientCapabilities": {"session": {"notices": {}}}}}),
    );
    let offered = &next(&messages)["result"]["_meta"]["io.github.leanandmean.scramjet"];
    assert!(
        (offered["methods"].as_array().unwrap().iter())
            .any(|method| method == "_io.github.leanandmean.scramjet/reload"),
        "{offered}"
    );
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = next(&messages)["result"]["sessionId"].clone();
    let commands = &next(&messages)["params"]["update"];
    assert_eq!(commands["sessionUpdate"], "available_commands_update");
    let greets = |listed: &serde_json::Value| {
        (listed.as_array().unwrap().iter()).any(|command| command["name"] == "skill:greet")
    };
    assert!(!greets(&commands["availableCommands"]), "{commands}");
    let reload = |id: u64| {
        serde_json::json!({"jsonrpc": "2.0", "id": id,
            "method": "_io.github.leanandmean.scramjet/reload"})
    };
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": "hi"}]}}),
    );
    send(&mut stdin, reload(4));
    let (refused, _) = until(&messages, |message| message.get("id").is_some());
    assert_eq!(refused["id"], 4, "{refused}");
    assert_eq!(refused["error"]["message"], "a turn is running");
    let (answer, _) = until(&messages, |message| message.get("id").is_some());
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");

    let config = scratch.0.join("config/scramjet");
    let skill = scratch.0.join("skills/greet");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::write(
        skill.join("SKILL.md"),
        "---\nname: greet\ndescription: Greets the user.\n---\nSay hello.\n",
    )
    .unwrap();
    let settings = serde_json::json!({"hideCredentials": "never",
        "skills": [scratch.0.join("skills")], "commandSets": 5});
    std::fs::write(config.join("settings.json"), settings.to_string()).unwrap();
    let models = serde_json::json!({"providers": {"test": {
        "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
        "models": [{"id": "claude-test", "contextWindow": 1000},
            {"id": "claude-other", "contextWindow": 1000}],
    }}});
    std::fs::write(config.join("models.json"), models.to_string()).unwrap();
    send(&mut stdin, reload(5));
    let (reloaded, updates) = until(&messages, |message| message.get("id").is_some());
    assert_eq!(reloaded["id"], 5, "{reloaded}");
    assert_eq!(reloaded["result"], serde_json::json!({}), "{reloaded}");
    let updates: Vec<_> = (updates.iter())
        .map(|message| &message["params"]["update"])
        .collect();
    let of = |kind: &str| {
        (updates.iter())
            .find(|update| update["sessionUpdate"] == kind)
            .unwrap_or_else(|| panic!("no {kind} in {updates:?}"))
    };
    assert_eq!(of("notice")["severity"], "warning", "{updates:?}");
    let warning = of("notice")["title"].as_str().unwrap();
    assert!(
        warning.contains("commandSets must be a list of directories"),
        "{warning}"
    );
    let listed = &of("available_commands_update")["availableCommands"];
    assert!(greets(listed), "{listed}");
    let options = of("config_option_update")["configOptions"].to_string();
    assert!(options.contains("test/claude-other"), "{options}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_sends_the_display_settings_and_the_session_s_context_files() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-display-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("AGENTS.md"), "Be brief.\n").unwrap();
    let (port, _bodies) = serve_events(Vec::new());
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 1000}]);
    let settings = serde_json::json!({"look": "classic", "hideThinkingBlock": true,
        "copyMarkdown": false, "markdown": {"toolDisplay": "source"}});
    let (mut child, mut stdin, messages) = acp_models(&scratch.0, port, models, settings, &[]);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1,
                "clientCapabilities": {"_meta": {"io.github.leanandmean.scramjet": {}}}}}),
    );
    let initialized = next(&messages);
    let display = &initialized["result"]["_meta"]["io.github.leanandmean.scramjet"]["display"];
    let expected = serde_json::json!({"look": "classic", "bottom": "bar", "banner": "header",
        "hideThinkingBlock": true, "copyMarkdown": false, "markdown": {"toolDisplay": "source"}});
    assert_eq!(display, &expected);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let opened = next(&messages);
    let session = opened["result"]["sessionId"].clone();
    let meta = &opened["result"]["_meta"]["io.github.leanandmean.scramjet"];
    let real = std::fs::canonicalize(&project).unwrap();
    let agents = real.join("AGENTS.md");
    assert_eq!(meta["contextFiles"], serde_json::json!([agents]), "{meta}");
    let path = std::path::Path::new(meta["path"].as_str().unwrap());
    assert!(path.starts_with(scratch.0.join("state")), "{meta}");

    // Another program changes the settings: the client is told, once for each change it sees.
    let config = scratch.0.join("config/scramjet/settings.json");
    let changed = serde_json::json!({"look": "classic", "hideThinkingBlock": true,
        "copyMarkdown": false, "markdown": {"toolDisplay": "source"}, "bottom": "pi"});
    std::fs::write(&config, changed.to_string()).unwrap();
    let display = "_io.github.leanandmean.scramjet/display";
    let (told, _) = until(&messages, |message| message["method"] == display);
    let mut expected = expected;
    expected["bottom"] = "pi".into();
    assert_eq!(told["params"]["display"], expected, "{told}");

    std::fs::write(project.join("CLAUDE.md"), "Be kind.\n").unwrap();
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 3,
            "method": "_io.github.leanandmean.scramjet/reload"}),
    );
    let (reloaded, before) = until(&messages, |message| message["id"] == 3);
    assert_eq!(reloaded["result"], serde_json::json!({}), "{reloaded}");
    let files = serde_json::json!([real.join("CLAUDE.md"), agents]);
    let told = (before.iter())
        .find(|message| message["method"] == "_io.github.leanandmean.scramjet/context_files")
        .unwrap_or_else(|| panic!("{before:?}"));
    assert_eq!(told["params"]["sessionId"], session);
    assert_eq!(told["params"]["contextFiles"], files);
    assert!(
        !(before.iter()).any(|message| message["method"] == display),
        "{before:?}"
    );
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 4,
            "method": "_io.github.leanandmean.scramjet/state",
            "params": {"sessionId": session}}),
    );
    let (state, _) = until(&messages, |message| message["id"] == 4);
    assert_eq!(state["result"]["contextFiles"], files, "{state}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn a_reload_makes_writable_what_allow_write_lists_now() {
    // Not under /tmp, which the sandbox replaces.
    let scratch = Scratch(
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("scramjet-cli-reload-write-{}", std::process::id())),
    );
    let (project, extra) = (scratch.0.join("project"), scratch.0.join("extra"));
    std::fs::create_dir_all(&project).unwrap();
    let command = format!("echo x >> {0}/f; wc -l < {0}/f", extra.display());
    let (port, _bodies) =
        serve_events(call_events("bash", serde_json::json!({"command": command})));
    let settings = |listed: serde_json::Value| {
        serde_json::json!({"hideCredentials": "never",
            "sandbox": {"mode": "workspace-write", "filesystem": {"allowWrite": listed}}})
    };
    let (mut child, mut stdin, messages) =
        acp_with(&scratch.0, port, settings(serde_json::json!([extra])), &[]);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1}}),
    );
    next(&messages);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let (opened, _) = until(&messages, |message| message["id"] == 2);
    let session = opened["result"]["sessionId"].clone();
    let config = scratch.0.join("config/scramjet/settings.json");
    let mut id = 2;
    let mut turn = |stdin: &mut std::process::ChildStdin| {
        id += 2;
        send(
            stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": id - 1,
                "method": "_io.github.leanandmean.scramjet/reload"}),
        );
        until(&messages, |message| message["id"] == id - 1);
        send(
            stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "session/prompt",
                "params": {"sessionId": session, "prompt": [{"type": "text", "text": "go"}]}}),
        );
        let (answer, _) = until(&messages, |message| message["id"] == id);
        assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    };

    // Made after the start: writable once reloaded.
    std::fs::create_dir_all(&extra).unwrap();
    turn(&mut stdin);
    assert_eq!(std::fs::read_to_string(extra.join("f")).unwrap(), "x\n");

    // No longer listed: read-only once reloaded.
    std::fs::write(&config, settings(serde_json::json!([])).to_string()).unwrap();
    turn(&mut stdin);
    assert_eq!(std::fs::read_to_string(extra.join("f")).unwrap(), "x\n");
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_saves_api_keys_through_the_extension_without_echoing_them() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-acp-key-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let (port, requests) = serve_refusals();
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 1000}]);
    let settings = serde_json::json!({"hideCredentials": "never"});
    let given = ["--no-session"];
    let (mut child, mut stdin, messages) = acp_models(&scratch.0, port, models, settings, &given);
    let mut seen = Vec::new();
    let mut answer = |stdin: &mut std::process::ChildStdin, message: serde_json::Value| {
        let id = message["id"].clone();
        send(stdin, message);
        let (answer, before) = until(&messages, |message| message["id"] == id);
        seen.extend(before);
        seen.push(answer.clone());
        answer
    };
    let initialized = answer(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": {}}}),
    );
    let offered = &initialized["result"]["_meta"]["io.github.leanandmean.scramjet"]["methods"];
    assert!(
        (offered.as_array().unwrap().iter())
            .any(|method| method == "_io.github.leanandmean.scramjet/set_api_key"),
        "{offered}"
    );
    let set = |id: u64, provider: &str, key: &str| {
        serde_json::json!({"jsonrpc": "2.0", "id": id,
            "method": "_io.github.leanandmean.scramjet/set_api_key",
            "params": {"provider": provider, "key": key}})
    };
    assert!(
        (offered.as_array().unwrap().iter())
            .any(|method| method == "_io.github.leanandmean.scramjet/api_keys"),
        "{offered}"
    );
    let list = |id: u64| {
        serde_json::json!({"jsonrpc": "2.0", "id": id,
            "method": "_io.github.leanandmean.scramjet/api_keys", "params": {}})
    };
    let listed = answer(&mut stdin, list(20));
    assert_eq!(
        listed["result"],
        serde_json::json!({"providers": [{"provider": "test", "key": null},
            {"provider": "anthropic", "key": null}, {"provider": "google", "key": null},
            {"provider": "openai", "key": null},
            {"provider": "openrouter", "key": null}]}),
        "{listed}"
    );
    let unknown = answer(&mut stdin, set(2, "nowhere", "sk-unknown"));
    let said = unknown["error"]["message"].as_str().unwrap();
    assert!(said.contains("no provider \"nowhere\""), "{unknown}");
    let spaced = answer(&mut stdin, set(3, "test", "sk two words"));
    let said = spaced["error"]["message"].as_str().unwrap();
    assert!(said.contains("without spaces"), "{spaced}");
    let opened = answer(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 4, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = opened["result"]["sessionId"].clone();
    let saved = answer(&mut stdin, set(5, "test", " sk-acp-secret\n"));
    assert_eq!(saved["result"], serde_json::json!({}), "{saved}");
    let auth: serde_json::Value = serde_json::from_slice(
        &std::fs::read(scratch.0.join("config/scramjet/auth.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(auth["test"]["key"], "sk-acp-secret", "{auth}");
    let listed = answer(&mut stdin, list(21));
    assert_eq!(
        listed["result"]["providers"][0],
        serde_json::json!({"provider": "test", "key": "saved"}),
        "{listed}"
    );
    assert_eq!(
        auth["test"]["origins"],
        serde_json::json!([format!("http://127.0.0.1:{port}")])
    );
    // The open session reads the key before its next request.
    answer(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 6, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": "hi"}]}}),
    );
    let (head, _) = requests.recv_timeout(Duration::from_secs(20)).unwrap();
    let key = (head.lines()).find_map(|line| line.strip_prefix("x-api-key: "));
    assert_eq!(key, Some("sk-acp-secret"), "{head}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
    seen.extend(messages.try_iter());
    for message in &seen {
        let text = message.to_string();
        assert!(
            !text.contains("sk-acp") && !text.contains("sk-unknown") && !text.contains("sk two"),
            "{text}"
        );
    }
}

#[test]
#[cfg(unix)]
fn acp_requires_authentication_for_a_model_whose_login_is_not_made() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-unauth-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    let set = scratch.0.join("acme");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&set).unwrap();
    let (port, requests) = serve_refusals();
    let declared = serde_json::json!({
        "logins": {"acme": {"name": "Acme", "command": ["./login"]}},
        "providers": {"acme": {"baseUrl": format!("http://127.0.0.1:{port}"),
            "api": "anthropic-messages", "models": [{"id": "acme-model"}]}},
    });
    std::fs::write(set.join("models.json"), declared.to_string()).unwrap();
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 1000}]);
    let settings = serde_json::json!({"commandSets": [set], "hideCredentials": "never"});
    let state = scratch.0.join("sessions");
    let state = state.to_str().unwrap();
    let given = ["--model", "acme/acme-model", "--session-dir", state];
    let (mut child, mut stdin, messages) = acp_models(&scratch.0, port, models, settings, &given);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": {}}}),
    );
    next(&messages);
    let open = |id: u64| {
        serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}})
    };
    let prompt = |id: u64, session: &serde_json::Value| {
        serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": "hi"}]}})
    };
    send(&mut stdin, open(2));
    let refused = until(&messages, |message| message["id"] == 2).0;
    assert_eq!(refused["error"]["code"], -32000, "{refused}");
    assert_eq!(
        refused["error"]["data"]["details"],
        refused["error"]["message"]
    );
    assert_eq!(
        refused["error"]["message"],
        "authentication required: not logged in to Acme (/login)"
    );
    assert!(
        !std::path::Path::new(state).exists() || std::fs::read_dir(state).unwrap().count() == 0
    );

    // Signed in, a session opens; signed out again, its prompt is refused unsent.
    let auth_file = scratch.0.join("config/scramjet/auth.json");
    let saved = serde_json::json!({"acme": {"type": "oauth", "access": "acme-token",
        "expires": 99_999_999_999_999_u64}});
    std::fs::write(&auth_file, saved.to_string()).unwrap();
    std::fs::set_permissions(
        &auth_file,
        std::os::unix::fs::PermissionsExt::from_mode(0o600),
    )
    .unwrap();
    send(&mut stdin, open(3));
    let opened = until(&messages, |message| message["id"] == 3).0;
    let session = opened["result"]["sessionId"].clone();
    assert!(session.is_string(), "{opened}");
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 4, "method": "logout", "params": {}}),
    );
    until(&messages, |message| message["id"] == 4);
    send(&mut stdin, prompt(5, &session));
    let refused = until(&messages, |message| message["id"] == 5).0;
    assert_eq!(refused["error"]["code"], -32000, "{refused}");
    assert!(requests.try_recv().is_err(), "a request was sent");
    drop(stdin);
    assert!(child.wait().unwrap().success());

    // A model of a provider that needs no login is asked as before.
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 1000}]);
    let settings = serde_json::json!({"hideCredentials": "never"});
    let given = ["--no-session"];
    let (mut child, mut stdin, messages) = acp_models(&scratch.0, port, models, settings, &given);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": {}}}),
    );
    next(&messages);
    send(&mut stdin, open(2));
    let opened = until(&messages, |message| message["id"] == 2).0;
    send(&mut stdin, prompt(3, &opened["result"]["sessionId"]));
    let failed = until(&messages, |message| message["id"] == 3).0;
    assert_eq!(failed["error"]["code"], -32603, "{failed}");
    drop(stdin);
    assert!(child.wait().unwrap().success());

    // With no model offered at all, a sign-in is what is missing.
    // The discard port: nothing listens there, and no test can take it.
    let closed_port = 9;
    let settings = serde_json::json!({"hideCredentials": "never"});
    let models = serde_json::json!([]);
    let (mut child, mut stdin, messages) =
        acp_models(&scratch.0, closed_port, models, settings, &given);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": {}}}),
    );
    next(&messages);
    send(&mut stdin, open(2));
    let refused = until(&messages, |message| message["id"] == 2).0;
    assert_eq!(refused["error"]["code"], -32000, "{refused}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_signs_in_through_url_elicitations_and_logs_out() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-acp-auth-{}", std::process::id())));
    let project = scratch.0.join("project");
    let set = scratch.0.join("acme");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&set).unwrap();
    // The login waits for `go` once its page is open, so that the test sees it waiting.
    let login = set.join("login");
    std::fs::write(
        &login,
        r#"#!/bin/sh
read -r request
case "$request" in
*'"action":"login"'*) echo '{"say":"Waiting for Acme."}'; echo '{"open":"https://sign-in.example/start"}'
  while [ ! -f go ]; do sleep 0.05; done; rm go
  echo '{"credential":{"access":"acme-secret-token","expires":99999999999999}}' ;;
*'"action":"models"'*) echo '{"provider":{"baseUrl":"http://127.0.0.1:9","api":"anthropic-messages","models":[{"id":"acme-model"}]}}' ;;
esac
"#,
    )
    .unwrap();
    std::fs::set_permissions(&login, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let declared =
        serde_json::json!({"logins": {"acme": {"name": "Acme", "command": ["./login"]}}});
    std::fs::write(set.join("models.json"), declared.to_string()).unwrap();
    let (port, _requests) = serve_refusals();
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 1000}]);
    let settings = serde_json::json!({"commandSets": [set], "hideCredentials": "never"});
    let given = ["--no-session"];
    let (mut child, mut stdin, messages) = acp_models(&scratch.0, port, models, settings, &given);
    let mut seen = Vec::new();
    let mut wait = |found: &dyn Fn(&serde_json::Value) -> bool| {
        let (answer, before) = until(&messages, found);
        seen.extend(before);
        seen.push(answer.clone());
        answer
    };
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities":
                {"elicitation": {"url": {}}}}}),
    );
    let initialized = wait(&|message| message["id"] == 1);
    let result = &initialized["result"];
    assert_eq!(
        result["agentCapabilities"]["auth"]["logout"],
        serde_json::json!({})
    );
    let ids: Vec<&str> = (result["authMethods"].as_array().unwrap().iter())
        .map(|method| method["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["chatgpt", "copilot", "acme"], "{result}");
    assert_eq!(result["authMethods"][2]["name"], "Acme");
    let signed_in_to = |result: &serde_json::Value| -> Vec<bool> {
        (result["authMethods"].as_array().unwrap().iter())
            .map(|method| {
                method["_meta"]["io.github.leanandmean.scramjet"]["signedIn"]
                    .as_bool()
                    .unwrap()
            })
            .collect()
    };
    assert_eq!(signed_in_to(result), [false, false, false], "{result}");
    let authenticate = |id: u64, method: &str| {
        serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "authenticate",
            "params": {"methodId": method}})
    };
    send(&mut stdin, authenticate(2, "nowhere"));
    let unknown = wait(&|message| message["id"] == 2);
    assert!(
        unknown["error"]["message"]
            .as_str()
            .unwrap()
            .contains("nowhere"),
        "{unknown}"
    );

    // The page goes to the client, with what the program said before it.
    send(&mut stdin, authenticate(3, "acme"));
    let asked = wait(&|message| message["method"] == "elicitation/create");
    let params = &asked["params"];
    assert_eq!(
        (
            &params["requestId"],
            &params["mode"],
            &params["url"],
            &params["message"]
        ),
        (
            &serde_json::json!(3),
            &serde_json::json!("url"),
            &serde_json::json!("https://sign-in.example/start"),
            &serde_json::json!("Waiting for Acme.")
        ),
        "{asked}"
    );
    let elicitation = params["elicitationId"].clone();
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": asked["id"], "result": {"action": "accept"}}),
    );
    std::fs::write(set.join("go"), "").unwrap();
    let completed = wait(&|message| message["method"] == "elicitation/complete");
    assert_eq!(completed["params"]["elicitationId"], elicitation);
    let signed_in = wait(&|message| message["id"] == 3);
    assert_eq!(signed_in["result"], serde_json::json!({}), "{signed_in}");
    let auth_file = scratch.0.join("config/scramjet/auth.json");
    let auth: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&auth_file).unwrap()).unwrap();
    assert_eq!(auth["acme"]["access"], "acme-secret-token", "{auth}");
    // A session started now offers the login's models.
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 4, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let opened = wait(&|message| message["id"] == 4);
    assert!(
        opened["result"].to_string().contains("acme/acme-model"),
        "{opened}"
    );

    // Declining the page, or cancelling the request, stops the sign-in.
    send(&mut stdin, authenticate(5, "acme"));
    let asked = wait(&|message| message["method"] == "elicitation/create");
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": asked["id"], "result": {"action": "decline"}}),
    );
    let declined = wait(&|message| message["id"] == 5);
    assert_eq!(declined["error"]["code"], -32800, "{declined}");
    send(&mut stdin, authenticate(6, "acme"));
    wait(&|message| message["method"] == "elicitation/create");
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "method": "$/cancel_request",
            "params": {"requestId": 6}}),
    );
    let cancelled = wait(&|message| message["id"] == 6);
    assert_eq!(cancelled["error"]["code"], -32800, "{cancelled}");

    // Logging out of one method removes its login only.
    let mut saved =
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(&auth_file).unwrap()).unwrap();
    saved["github-copilot"] = serde_json::json!({"type": "oauth", "access": "gh", "expires": 1});
    std::fs::write(&auth_file, saved.to_string()).unwrap();
    let meta =
        |method: &str| serde_json::json!({"io.github.leanandmean.scramjet": {"methodId": method}});
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 7, "method": "logout",
            "params": {"_meta": meta("acme")}}),
    );
    assert_eq!(
        wait(&|message| message["id"] == 7)["result"],
        serde_json::json!({})
    );
    let auth: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&auth_file).unwrap()).unwrap();
    assert!(
        auth.get("acme").is_none() && auth.get("github-copilot").is_some(),
        "{auth}"
    );
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 8, "method": "logout", "params": {}}),
    );
    assert_eq!(
        wait(&|message| message["id"] == 8)["result"],
        serde_json::json!({})
    );
    let auth: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&auth_file).unwrap()).unwrap();
    assert!(auth.get("github-copilot").is_none(), "{auth}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
    seen.extend(messages.try_iter());
    for message in &seen {
        assert!(!message.to_string().contains("acme-secret"), "{message}");
    }

    // A client that opens no pages is told to sign in from a terminal; `authMethods` say which
    // are signed in.
    let saved =
        serde_json::json!({"github-copilot": {"type": "oauth", "access": "gh", "expires": 1}});
    std::fs::write(&auth_file, saved.to_string()).unwrap();
    let given = ["--no-session"];
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 1000}]);
    let settings = serde_json::json!({"hideCredentials": "never"});
    let (mut child, mut stdin, messages) = acp_models(&scratch.0, port, models, settings, &given);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": {"elicitation": {"form": {}}}}}),
    );
    let initialized = next(&messages);
    assert_eq!(
        signed_in_to(&initialized["result"]),
        [false, true],
        "{initialized}"
    );
    send(&mut stdin, authenticate(2, "copilot"));
    let refused = next(&messages);
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("/login"),
        "{refused}"
    );
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_runs_bang_commands_between_and_during_turns_through_the_extension() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-acp-bash-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let reply = [
        r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hello."}}"#,
        r#"{"type":"content_block_stop","index":0}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}"#,
        r#"{"type":"message_stop"}"#,
    ]
    .map(str::to_owned)
    .to_vec();
    // The first reply is held, so that a command runs and ends during its turn.
    let (port, bodies) = serve_events_after(vec![reply.clone(), reply], |n| match n {
        0 => Duration::from_millis(1000),
        _ => Duration::ZERO,
    });
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 100000}]);
    let settings = serde_json::json!({"hideCredentials": "never"});
    let (mut child, mut stdin, messages) = acp_models(&scratch.0, port, models, settings, &[]);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities":
                {"_meta": {"io.github.leanandmean.scramjet": {}}}}}),
    );
    next(&messages);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = next(&messages)["result"]["sessionId"].clone();
    let bash = |id: u64, command: &str, exclude: bool| {
        serde_json::json!({"jsonrpc": "2.0", "id": id,
            "method": "_io.github.leanandmean.scramjet/bash",
            "params": {"sessionId": session, "command": command, "exclude": exclude}})
    };
    let prompt = |id: u64, text: &str| {
        serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": text}]}})
    };
    let answered = |messages: &std::sync::mpsc::Receiver<serde_json::Value>| {
        until(messages, |message| message.get("id").is_some())
    };

    send(&mut stdin, bash(3, "pwd; exit 3", false));
    let (ran, before) = answered(&messages);
    assert_eq!(ran["id"], 3, "{ran}");
    let output = project.canonicalize().unwrap().display().to_string();
    assert_eq!(
        ran["result"],
        serde_json::json!({"output": output, "exitCode": 3, "cancelled": false}),
        "{ran}"
    );
    let told: Vec<_> = (before.iter())
        .filter(|message| message["method"] == "_io.github.leanandmean.scramjet/user_command")
        .map(|message| &message["params"])
        .collect();
    assert_eq!(told.len(), 2, "{before:?}");
    assert_eq!(told[0]["command"], "pwd; exit 3");
    assert_eq!(told[0]["include"], true);
    assert!(told[0].get("result").is_none(), "{}", told[0]);
    assert_eq!(told[1]["result"], ran["result"]);
    send(&mut stdin, bash(4, "echo secret", true));
    assert_eq!(answered(&messages).0["result"]["exitCode"], 0);

    send(&mut stdin, bash(5, "sleep 30", false));
    send(&mut stdin, bash(6, "true", false));
    let (refused, _) = answered(&messages);
    assert_eq!(refused["id"], 6, "{refused}");
    assert_eq!(refused["error"]["message"], "a command is running");
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 7,
            "method": "_io.github.leanandmean.scramjet/abort_bash",
            "params": {"sessionId": session}}),
    );
    let started = Instant::now();
    let (first, _) = answered(&messages);
    let (second, _) = answered(&messages);
    let mut both = [first, second];
    both.sort_by_key(|message| message["id"].as_u64());
    assert_eq!(both[0]["id"], 5);
    assert_eq!(both[0]["result"]["cancelled"], true, "{}", both[0]);
    assert_eq!(both[1]["result"], serde_json::json!({}), "{}", both[1]);
    assert!(started.elapsed() < Duration::from_secs(10));

    send(&mut stdin, prompt(8, "first"));
    std::thread::sleep(Duration::from_millis(200));
    send(&mut stdin, bash(9, "echo during", false));
    let (during, _) = answered(&messages);
    assert_eq!(during["id"], 9, "{during}");
    assert_eq!(during["result"]["output"], "during");
    let (turned, _) = answered(&messages);
    assert_eq!(turned["result"]["stopReason"], "end_turn", "{turned}");
    send(&mut stdin, prompt(10, "second"));
    assert_eq!(answered(&messages).0["result"]["stopReason"], "end_turn");
    let first = bodies.recv_timeout(Duration::from_secs(5)).unwrap();
    let second = bodies.recv_timeout(Duration::from_secs(5)).unwrap();
    let sent = |body: &str| {
        serde_json::from_str::<serde_json::Value>(body).unwrap()["messages"].to_string()
    };
    let (first, second) = (sent(&first), sent(&second));
    assert!(first.contains("Ran `pwd; exit 3`"), "{first}");
    assert!(first.contains("Ran `sleep 30`"), "{first}");
    // `!!`'s output is never sent; one ending during a turn goes with the next prompt.
    assert!(
        !first.contains("secret") && !first.contains("during"),
        "{first}"
    );
    assert!(second.contains("Ran `echo during`"), "{second}");
    // Loaded again, the session replays each command where it went in, as it ended.
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 11, "method": "session/load",
            "params": {"sessionId": session, "cwd": project, "mcpServers": []}}),
    );
    let (loaded, replayed) = answered(&messages);
    assert!(loaded["result"].is_object(), "{loaded}");
    let shown: Vec<_> = (replayed.iter())
        .filter_map(|message| match message["method"].as_str() {
            Some("_io.github.leanandmean.scramjet/user_command") => {
                let params = &message["params"];
                assert_eq!(params["sessionId"], session, "{params}");
                assert!(params["entryId"].is_u64(), "{params}");
                let result = &params["result"];
                Some(format!(
                    "{} {} {} {}",
                    params["command"], params["include"], result["exitCode"], result["cancelled"]
                ))
            }
            _ => message["params"]["update"]["content"]["text"]
                .as_str()
                .map(str::to_owned),
        })
        .collect();
    assert_eq!(
        shown,
        [
            r#""pwd; exit 3" true 3 false"#,
            r#""echo secret" false 0 false"#,
            r#""sleep 30" true null true"#,
            "first",
            "Hello.",
            r#""echo during" true 0 false"#,
            "second",
            "Hello.",
        ],
        "{replayed:?}"
    );
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_forks_branches_and_lists_the_tree_through_the_extensions() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-acp-fork-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let reply = |text: &str| {
        [
            r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#.to_owned(),
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#.to_owned(),
            serde_json::json!({"type": "content_block_delta", "index": 0,
                "delta": {"type": "text_delta", "text": text}})
            .to_string(),
            r#"{"type":"content_block_stop","index":0}"#.to_owned(),
            r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}"#.to_owned(),
            r#"{"type":"message_stop"}"#.to_owned(),
        ]
        .to_vec()
    };
    // The third reply is held, so that a branch comes during its turn.
    let replies = vec![reply("One."), reply("Two."), reply("Three.")];
    let (port, bodies) = serve_events_after(replies, |n| match n {
        2 => Duration::from_millis(500),
        _ => Duration::ZERO,
    });
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 1000}]);
    let settings = serde_json::json!({"hideCredentials": "never"});
    let (mut child, mut stdin, messages) = acp_models(&scratch.0, port, models, settings, &[]);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1,
                "clientCapabilities": {"_meta": {"io.github.leanandmean.scramjet": {}}}}}),
    );
    let offered = &next(&messages)["result"]["_meta"]["io.github.leanandmean.scramjet"];
    let methods = offered["methods"].as_array().unwrap();
    for method in ["fork", "branch", "tree"] {
        let method = format!("_io.github.leanandmean.scramjet/{method}");
        assert!(methods.iter().any(|m| *m == method), "{offered}");
    }
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let first = next(&messages)["result"]["sessionId"].clone();
    let answer = |messages: &std::sync::mpsc::Receiver<serde_json::Value>| {
        until(messages, |message| message.get("id").is_some())
    };
    let prompt = |id: u64, session: &serde_json::Value, text: &str| {
        serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": text}]}})
    };
    let extension = |id: u64, method: &str, params: serde_json::Value| {
        serde_json::json!({"jsonrpc": "2.0", "id": id,
            "method": format!("_io.github.leanandmean.scramjet/{method}"), "params": params})
    };
    for (id, text) in [(3, "first"), (4, "second")] {
        send(&mut stdin, prompt(id, &first, text));
        assert_eq!(answer(&messages).0["result"]["stopReason"], "end_turn");
    }
    send(
        &mut stdin,
        extension(5, "tree", serde_json::json!({"sessionId": first})),
    );
    let tree = answer(&messages).0["result"].clone();
    let all = tree["entries"].as_array().unwrap();
    assert_eq!(all[0]["kind"], "model", "{tree}");
    assert_eq!(all[0]["model"], "test/claude-test", "{tree}");
    let entries: Vec<_> = (all.iter())
        .filter(|entry| entry["kind"] != "model" && entry["kind"] != "thoughtLevel")
        .collect();
    let shown: Vec<_> = (entries.iter())
        .map(|entry| (entry["kind"].as_str().unwrap(), entry["text"].as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            ("prompt", Some("first")),
            ("reply", Some("One.")),
            ("prompt", Some("second")),
            ("reply", Some("Two.")),
        ],
        "{tree}"
    );
    assert!(all.iter().all(|entry| entry["active"] == true), "{tree}");
    assert_eq!(tree["currentId"], entries[3]["entryId"], "{tree}");
    assert_eq!(entries[2]["parentId"], entries[1]["entryId"], "{tree}");

    let at = |entry: &&serde_json::Value| {
        serde_json::json!({"sessionId": first,
        "entryId": entry["entryId"]})
    };
    send(&mut stdin, extension(6, "fork", at(&entries[1])));
    let refused = answer(&messages).0;
    let line = &entries[1]["entryId"];
    assert_eq!(
        refused["error"]["message"],
        format!("no prompt at entry {line}"),
        "{refused}"
    );
    send(&mut stdin, extension(7, "fork", at(&entries[2])));
    let (forked, before) = answer(&messages);
    let changed = (before.iter())
        .find(|message| message["method"] == "_io.github.leanandmean.scramjet/session_changed")
        .unwrap_or_else(|| panic!("{before:?}"));
    let fork = forked["result"]["sessionId"].clone();
    assert_eq!(changed["params"]["sessionId"], first, "{changed}");
    assert_eq!(changed["params"]["newSessionId"], fork, "{changed}");
    assert_ne!(fork, first);
    assert_eq!(forked["result"]["prompt"], "second", "{forked}");
    send(
        &mut stdin,
        extension(8, "tree", serde_json::json!({"sessionId": fork})),
    );
    let tree = answer(&messages).0;
    let prompts: Vec<_> = (tree["result"]["entries"].as_array().unwrap().iter())
        .filter_map(|entry| entry["text"].as_str())
        .collect();
    assert_eq!(prompts, ["first", "One."], "{tree}");

    send(&mut stdin, prompt(9, &fork, "/fork 1"));
    let refused = answer(&messages).0;
    let message = refused["error"]["message"].as_str().unwrap();
    assert!(message.ends_with("scramjet/fork forks"), "{refused}");
    send(&mut stdin, prompt(10, &fork, "third"));
    send(
        &mut stdin,
        extension(11, "branch", serde_json::json!({"sessionId": fork})),
    );
    let refused = answer(&messages).0;
    assert_eq!(refused["id"], 11, "{refused}");
    assert_eq!(refused["error"]["message"], "a turn is running");
    assert_eq!(answer(&messages).0["result"]["stopReason"], "end_turn");
    let bodies: Vec<String> =
        std::iter::from_fn(|| bodies.recv_timeout(Duration::from_secs(2)).ok()).collect();
    let last = bodies.last().unwrap();
    assert!(
        last.contains("first") && last.contains("third") && !last.contains("second"),
        "{last}"
    );

    send(
        &mut stdin,
        extension(
            12,
            "branch",
            serde_json::json!({"sessionId": fork, "name": "Copy"}),
        ),
    );
    let (branched, _) = answer(&messages);
    let branch = branched["result"]["sessionId"].clone();
    assert!(branch.is_string() && branch != fork, "{branched}");
    let info = &next(&messages)["params"]["update"];
    assert_eq!(info["sessionUpdate"], "session_info_update", "{info}");
    assert_eq!(info["title"], "Copy");
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 13, "method": "session/list",
            "params": {"cwd": project}}),
    );
    let listed = answer(&messages).0;
    let sessions = listed["result"]["sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 3, "{listed}");
    assert_eq!(sessions[0]["sessionId"], branch, "{listed}");
    assert_eq!(sessions[0]["title"], "Copy", "{listed}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_labels_and_moves_in_the_tree_through_the_extensions() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-acp-move-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let ended = |stop: &str| {
        [
            r#"{"type":"content_block_stop","index":0}"#.to_owned(),
            serde_json::json!({"type": "message_delta", "delta": {"stop_reason": stop},
                "usage": {"output_tokens": 4}})
            .to_string(),
            r#"{"type":"message_stop"}"#.to_owned(),
        ]
    };
    let start = r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#;
    let reply = |text: &str| {
        let mut events = vec![
            start.to_owned(),
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#
                .to_owned(),
            serde_json::json!({"type": "content_block_delta", "index": 0,
                "delta": {"type": "text_delta", "text": text}})
            .to_string(),
        ];
        events.extend(ended("end_turn"));
        events
    };
    let question = serde_json::json!({"type": "confirm", "message": "Ready?"}).to_string();
    let mut asks = vec![
        start.to_owned(),
        serde_json::json!({"type": "content_block_start", "index": 0, "content_block":
            {"type": "tool_use", "id": "toolu_1", "name": "get_scramjet_user_input", "input": {}}})
        .to_string(),
        serde_json::json!({"type": "content_block_delta", "index": 0,
            "delta": {"type": "input_json_delta", "partial_json": question}})
        .to_string(),
    ];
    asks.extend(ended("tool_use"));
    let replies = vec![
        reply("One."),
        asks,
        reply("Two."),
        reply("Again."),
        reply("Summary."),
        reply("Three."),
    ];
    let (port, bodies) = serve_events(replies);
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 100000}]);
    let settings = serde_json::json!({"hideCredentials": "never"});
    let (mut child, mut stdin, messages) = acp_models(&scratch.0, port, models, settings, &[]);
    let capabilities = serde_json::json!({"elicitation": {"form": {}},
        "session": {"compaction": {}}, "_meta": {"io.github.leanandmean.scramjet": {}}});
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": capabilities}}),
    );
    let offered = &next(&messages)["result"]["_meta"]["io.github.leanandmean.scramjet"];
    let methods = offered["methods"].as_array().unwrap();
    for method in ["navigate_tree", "set_label"] {
        let method = format!("_io.github.leanandmean.scramjet/{method}");
        assert!(methods.iter().any(|m| *m == method), "{offered}");
    }
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = next(&messages)["result"]["sessionId"].clone();
    // The answer to request `id`, the questions asked meanwhile confirmed; with the messages
    // before it and how many questions were asked.
    let answer = |stdin: &mut std::process::ChildStdin, id: u64| {
        let (mut before, mut asked) = (Vec::new(), 0);
        loop {
            let message = next(&messages);
            if message["method"] == "elicitation/create" {
                asked += 1;
                let result = serde_json::json!({"action": "accept", "content": {"answer": true}});
                send(
                    stdin,
                    serde_json::json!({"jsonrpc": "2.0", "id": message["id"], "result": result}),
                );
            } else if message["id"] == id && message.get("method").is_none() {
                return (message, before, asked);
            } else {
                before.push(message);
            }
        }
    };
    let prompt = |id: u64, text: &str| {
        serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": text}]}})
    };
    let extension = |id: u64, method: &str, mut params: serde_json::Value| {
        params["sessionId"] = session.clone();
        serde_json::json!({"jsonrpc": "2.0", "id": id,
            "method": format!("_io.github.leanandmean.scramjet/{method}"), "params": params})
    };
    send(&mut stdin, prompt(3, "first"));
    assert_eq!(answer(&mut stdin, 3).0["result"]["stopReason"], "end_turn");
    send(&mut stdin, prompt(4, "second"));
    let (ended, _, asked) = answer(&mut stdin, 4);
    assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
    assert_eq!(asked, 1);
    let tree = |stdin: &mut std::process::ChildStdin, id: u64| {
        send(stdin, extension(id, "tree", serde_json::json!({})));
        let tree = answer(stdin, id).0["result"].clone();
        let entries: Vec<_> = (tree["entries"].as_array().unwrap().iter())
            .filter(|entry| entry["kind"] != "model" && entry["kind"] != "thoughtLevel")
            .cloned()
            .collect();
        (entries, tree["currentId"].clone())
    };
    let (entries, current) = tree(&mut stdin, 5);
    let kinds: Vec<_> = (entries.iter())
        .map(|entry| entry["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        ["prompt", "reply", "prompt", "toolResult", "reply"],
        "{entries:?}"
    );
    let id = |at: usize| entries[at]["entryId"].clone();

    send(
        &mut stdin,
        extension(
            6,
            "set_label",
            serde_json::json!({"entryId": id(2), "label": " here "}),
        ),
    );
    assert_eq!(answer(&mut stdin, 6).0["result"]["label"], "here");
    send(
        &mut stdin,
        extension(
            7,
            "set_label",
            serde_json::json!({"entryId": 9999, "label": "x"}),
        ),
    );
    let refused = answer(&mut stdin, 7).0;
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
    let (labeled, _) = tree(&mut stdin, 8);
    assert_eq!(labeled[2]["label"], "here", "{labeled:?}");
    send(
        &mut stdin,
        extension(9, "set_label", serde_json::json!({"entryId": id(2)})),
    );
    assert_eq!(
        answer(&mut stdin, 9).0["result"]["label"],
        serde_json::Value::Null
    );
    let (unlabeled, _) = tree(&mut stdin, 10);
    assert!(unlabeled[2].get("label").is_none(), "{unlabeled:?}");

    send(
        &mut stdin,
        extension(11, "navigate_tree", serde_json::json!({"entryId": current})),
    );
    assert_eq!(answer(&mut stdin, 11).0["result"]["moved"], false);

    // Back at the question, it is asked again and its turn goes on.
    send(
        &mut stdin,
        extension(12, "navigate_tree", serde_json::json!({"entryId": id(3)})),
    );
    let (ended, before, asked) = answer(&mut stdin, 12);
    assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
    assert_eq!(asked, 1, "{before:?}");
    let said = |before: &[serde_json::Value], text: &str| {
        before
            .iter()
            .any(|message| message["params"]["update"]["content"]["text"] == text)
    };
    assert!(said(&before, "Again."), "{before:?}");

    // The branch left summarized: shown as a compaction marked as a branch's.
    send(
        &mut stdin,
        extension(
            13,
            "navigate_tree",
            serde_json::json!({"entryId": id(1), "summarize": true}),
        ),
    );
    let (moved, before, _) = answer(&mut stdin, 13);
    assert_eq!(moved["result"]["moved"], true, "{moved}");
    assert_eq!(
        moved["result"]["prompt"],
        serde_json::Value::Null,
        "{moved}"
    );
    let compactions: Vec<_> = (before.iter())
        .map(|message| &message["params"]["update"])
        .filter(|update| update["sessionUpdate"] == "compaction_update")
        .collect();
    assert_eq!(compactions.len(), 2, "{before:?}");
    assert_eq!(compactions[0]["status"], "in_progress");
    assert_eq!(compactions[1]["status"], "completed");
    for update in &compactions {
        assert_eq!(
            update["_meta"]["io.github.leanandmean.scramjet"]["branch"], true,
            "{update}"
        );
    }
    let summary = compactions[1]["summary"][0]["text"].as_str().unwrap();
    assert!(summary.contains("Summary."), "{summary}");

    // At a prompt, it is given back to edit.
    send(
        &mut stdin,
        extension(14, "navigate_tree", serde_json::json!({"entryId": id(2)})),
    );
    let moved = answer(&mut stdin, 14).0;
    assert_eq!(moved["result"]["moved"], true, "{moved}");
    assert_eq!(moved["result"]["prompt"], "second", "{moved}");
    send(&mut stdin, prompt(15, "third"));
    assert_eq!(answer(&mut stdin, 15).0["result"]["stopReason"], "end_turn");
    let bodies: Vec<String> =
        std::iter::from_fn(|| bodies.recv_timeout(Duration::from_secs(2)).ok()).collect();
    assert_eq!(bodies.len(), 6);
    let last = bodies.last().unwrap();
    assert!(
        last.contains("first") && last.contains("third") && !last.contains("second"),
        "{last}"
    );
    send(&mut stdin, prompt(16, "/tree"));
    let refused = answer(&mut stdin, 16).0;
    let message = refused["error"]["message"].as_str().unwrap();
    assert!(
        message.ends_with("scramjet/navigate_tree moves"),
        "{refused}"
    );
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_exports_sessions_and_gives_the_usage_through_the_extensions() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-export-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let reply = [
        r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hello."}}"#,
        r#"{"type":"content_block_stop","index":0}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}"#,
        r#"{"type":"message_stop"}"#,
    ]
    .map(str::to_owned)
    .to_vec();
    let (port, _bodies) = serve_events_after(vec![reply], |_| Duration::ZERO);
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 1000}]);
    let settings = serde_json::json!({"hideCredentials": "never"});
    let (mut child, mut stdin, messages) = acp_models(&scratch.0, port, models, settings, &[]);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": {}}}),
    );
    let offered = &next(&messages)["result"]["_meta"]["io.github.leanandmean.scramjet"];
    let methods = offered["methods"].as_array().unwrap();
    for method in ["export_html", "usage"] {
        let method = format!("_io.github.leanandmean.scramjet/{method}");
        assert!(methods.iter().any(|m| *m == method), "{offered}");
    }
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = next(&messages)["result"]["sessionId"].clone();
    let export = |id: u64, path: Option<&str>| {
        serde_json::json!({"jsonrpc": "2.0", "id": id,
            "method": "_io.github.leanandmean.scramjet/export_html",
            "params": {"sessionId": session, "path": path}})
    };
    let answer = |messages: &std::sync::mpsc::Receiver<serde_json::Value>| {
        until(messages, |message| message.get("id").is_some()).0
    };
    send(&mut stdin, export(3, None));
    let nothing = answer(&messages);
    assert_eq!(
        nothing["result"],
        serde_json::json!({"path": null}),
        "{nothing}"
    );
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 4, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": "hi"}]}}),
    );
    assert_eq!(answer(&messages)["result"]["stopReason"], "end_turn");
    send(&mut stdin, export(5, None));
    let page = answer(&messages);
    let page = std::path::PathBuf::from(page["result"]["path"].as_str().unwrap());
    let id = session.as_str().unwrap();
    assert_eq!(page.parent().unwrap(), project.canonicalize().unwrap());
    assert_eq!(
        page.file_name().unwrap().to_str().unwrap(),
        format!("scramjet-session-{id}.html")
    );
    assert!(std::fs::read_to_string(&page).unwrap().contains("Hello."));
    #[cfg(unix)]
    let mode = |path: &std::path::Path| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    };
    #[cfg(unix)]
    assert_eq!(mode(&page), 0o600);
    std::fs::write(project.join("copy.jsonl"), "old").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let open = std::fs::Permissions::from_mode(0o644);
        std::fs::set_permissions(project.join("copy.jsonl"), open).unwrap();
    }
    send(&mut stdin, export(6, Some("copy.jsonl")));
    let copy = answer(&messages);
    let copy = std::path::PathBuf::from(copy["result"]["path"].as_str().unwrap());
    assert_eq!(copy, project.canonicalize().unwrap().join("copy.jsonl"));
    assert!(std::fs::read_to_string(&copy).unwrap().contains("Hello."));
    #[cfg(unix)]
    assert_eq!(mode(&copy), 0o600);
    send(&mut stdin, export(7, Some("missing/x.html")));
    assert_eq!(answer(&messages)["error"]["code"], -32603);

    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 8,
            "method": "_io.github.leanandmean.scramjet/usage", "params": {}}),
    );
    let usage = &answer(&messages)["result"];
    assert_eq!(usage["today"]["requests"], 1, "{usage}");
    assert_eq!(usage["today"]["outputTokens"], 4, "{usage}");
    assert_eq!(usage["last30Days"]["requests"], 1, "{usage}");
    assert_eq!(usage["models"][0]["model"], "test/claude-test", "{usage}");
    assert!(usage["quotas"].as_array().unwrap().is_empty(), "{usage}");
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 9, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": "/usage"}]}}),
    );
    let refused = answer(&messages);
    let said = refused["error"]["message"].as_str().unwrap();
    assert!(
        said.contains("_io.github.leanandmean.scramjet/usage"),
        "{refused}"
    );
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_finds_the_projects_files_for_at_mentions_through_the_extension() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-files-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    for directory in [".git", "src/agent", "target"] {
        std::fs::create_dir_all(project.join(directory)).unwrap();
    }
    for file in [
        "src/agent/tools.rs",
        "my tools.md",
        "target/tools.rs",
        ".git/tools",
    ] {
        std::fs::write(project.join(file), "").unwrap();
    }
    std::fs::write(project.join(".gitignore"), "target/\n").unwrap();
    let (mut child, mut stdin, messages) = acp(&scratch.0, 1);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": {}}}),
    );
    let offered = &next(&messages)["result"]["_meta"]["io.github.leanandmean.scramjet"];
    let files = "_io.github.leanandmean.scramjet/files";
    assert!(
        offered["methods"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m == files),
        "{offered}"
    );
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = next(&messages)["result"]["sessionId"].clone();
    let mut ask = |id: u64, params: serde_json::Value| {
        let mut params = params;
        if params.get("sessionId").is_none() {
            params["sessionId"] = session.clone();
        }
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": files, "params": params}),
        );
        until(&messages, |message| message["id"] == id).0
    };
    let found = ask(3, serde_json::json!({"query": "tools"}));
    assert_eq!(
        found["result"]["entries"],
        serde_json::json!([
            {"value": "@src/agent/tools.rs", "label": "tools.rs", "path": "src/agent/tools.rs"},
            {"value": "@\"my tools.md\"", "label": "my tools.md", "path": "my tools.md"},
        ]),
        "{found}"
    );
    let found = ask(4, serde_json::json!({"query": "src/ag", "quoted": true}));
    assert_eq!(
        found["result"]["entries"],
        serde_json::json!([{"value": "@\"src/agent/\"", "label": "agent/", "path": "src/agent"}]),
        "{found}"
    );
    assert_eq!(ask(5, serde_json::json!({}))["error"]["code"], -32602);
    let unknown = ask(6, serde_json::json!({"query": "x", "sessionId": "nope"}));
    assert!(unknown.get("error").is_some(), "{unknown}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn the_sandbox_shown_lists_what_the_settings_hide_grant_and_re_open() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-reads-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    let (extra, notes) = (scratch.0.join("extra"), scratch.0.join("notes"));
    for directory in [&project, &extra, &notes.join("open")] {
        std::fs::create_dir_all(directory).unwrap();
    }
    let real = |path: &std::path::Path| std::fs::canonicalize(path).unwrap();
    let settings = serde_json::json!({
        "hideCredentials": "never",
        "blockReadsOutsideWorkingDirectories": true,
        "sandbox": {"filesystem": {
            "allowWrite": [extra],
            "denyRead": [notes],
            "allowRead": [notes.join("open")],
        }},
    });
    let (mut child, mut stdin, messages) =
        acp_with(&scratch.0, 1, settings, &["--sandbox", "workspace-write"]);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": {}}}),
    );
    next(&messages);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = next(&messages)["result"]["sessionId"].clone();
    let mut id = 2;
    let mut ask = |params: serde_json::Value| {
        id += 1;
        let mut params = params;
        params["sessionId"] = session.clone();
        let method = "_io.github.leanandmean.scramjet/sandbox";
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}),
        );
        let answer = until(&messages, |message| message["id"] == id).0;
        answer["result"]["summary"].as_str().unwrap().to_owned()
    };
    let summary = ask(serde_json::json!({}));
    let project = real(&project);
    for part in [
        format!(
            "Writable: {} (the project), {} (allowWrite).",
            project.display(),
            real(&extra).display()
        ),
        format!("Hidden: {}.", notes.display()),
        "(blockReadsOutsideWorkingDirectories).".to_owned(),
        format!("Re-opened: {}.", notes.join("open").display()),
    ] {
        assert!(summary.contains(&part), "{part} in {summary}");
    }
    assert!(!summary.contains("without a sandbox"), "{summary}");
    let off = ask(serde_json::json!({"mode": "off"}));
    assert!(!off.contains("Writable:"), "{off}");
    assert!(
        off.contains(&format!("Hidden: {}.", notes.display())),
        "{off}"
    );
    assert!(!off.contains("read, grep and find"), "{off}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_shows_and_changes_the_sandbox_screens_lists_and_subagents_rows() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-lists-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    let (extra, notes, secret) = (
        scratch.0.join("extra"),
        scratch.0.join("notes"),
        scratch.0.join("secret"),
    );
    for directory in [&project, &extra, &notes, &secret] {
        std::fs::create_dir_all(directory).unwrap();
    }
    let extra = std::fs::canonicalize(&extra).unwrap();
    let secret = std::fs::canonicalize(&secret).unwrap();
    let settings = serde_json::json!({
        "hideCredentials": "never",
        "sandbox": {"filesystem": {"denyRead": [notes]}},
    });
    let (mut child, mut stdin, messages) =
        acp_with(&scratch.0, 1, settings, &["--sandbox", "workspace-write"]);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": {}}}),
    );
    next(&messages);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = next(&messages)["result"]["sessionId"].clone();
    let mut id = 2;
    let mut ask = |params: serde_json::Value| {
        id += 1;
        let mut params = params;
        params["sessionId"] = session.clone();
        let method = "_io.github.leanandmean.scramjet/sandbox";
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}),
        );
        until(&messages, |message| message["id"] == id).0
    };
    let entry = |path: &std::path::Path, set_here: bool, taken_out: bool| serde_json::json!({"path": path, "setHere": set_here, "takenOut": taken_out});
    let shown = ask(serde_json::json!({}))["result"].clone();
    assert_eq!(
        shown["hidden"],
        serde_json::json!([entry(&notes, false, false)]),
        "{shown}"
    );
    assert_eq!(shown["readable"], serde_json::json!([]), "{shown}");
    assert_eq!(shown["projectSets"], false, "{shown}");
    let theirs = &shown["subagents"];
    assert_eq!(theirs["mode"], "read-only", "{shown}");
    assert_eq!(theirs["reach"], "same", "{shown}");
    assert_eq!(theirs["hidden"], serde_json::Value::Null, "{shown}");
    let hidden =
        ask(serde_json::json!({"listed": {"list": "hidden", "path": secret, "add": true}}));
    let hidden = &hidden["result"];
    let said = format!("{} is hidden from the agent's tools", secret.display());
    assert_eq!(hidden["message"], said, "{hidden}");
    assert_eq!(
        hidden["hidden"],
        serde_json::json!([entry(&notes, false, false), entry(&secret, true, false)]),
        "{hidden}"
    );
    assert_eq!(hidden["projectSets"], true, "{hidden}");
    let shown_again =
        ask(serde_json::json!({"listed": {"list": "hidden", "path": notes, "add": false}}));
    assert_eq!(
        shown_again["result"]["hidden"],
        serde_json::json!([entry(&secret, true, false), entry(&notes, true, true)]),
        "{shown_again}"
    );
    let writable =
        ask(serde_json::json!({"listed": {"list": "writable", "path": extra, "add": true}}));
    assert_eq!(
        writable["result"]["granted"],
        serde_json::json!([{"path": extra, "granted": true, "always": true, "from": "project"}]),
        "{writable}"
    );
    let network = ask(serde_json::json!({"subagents": {"network": true}}))["result"].clone();
    let theirs = &network["subagents"];
    assert_eq!(
        (&theirs["mode"], &theirs["network"]),
        (&serde_json::json!("read-only"), &serde_json::json!(true)),
        "{network}"
    );
    assert_eq!(theirs["setHere"]["network"], true, "{network}");
    let reach = ask(serde_json::json!({"subagents": {"reach": "minimal"}}))["result"].clone();
    assert_eq!(reach["subagents"]["reach"], "minimal", "{reach}");
    assert_eq!(reach["subagents"]["network"], true, "{reach}");
    let same = ask(serde_json::json!({"subagents": {"reach": "same"}}))["result"].clone();
    assert_eq!(same["subagents"]["reach"], "same", "{same}");
    let own =
        ask(serde_json::json!({"ownList": {"list": "hidden", "own": true}}))["result"].clone();
    assert_eq!(
        own["message"], "Subagents have a list of their own",
        "{own}"
    );
    assert!(own["subagents"]["hidden"].is_array(), "{own}");
    let theirs = ask(serde_json::json!({"listed":
        {"list": "writable", "path": extra, "add": true, "subagents": true}}))["result"]
        .clone();
    let said = format!("{} is writable to subagents", extra.display());
    assert_eq!(theirs["message"], said, "{theirs}");
    let listed = theirs["subagents"]["writable"].as_array().unwrap();
    assert!(
        listed
            .iter()
            .any(|entry| entry["path"] == serde_json::json!(extra)),
        "{theirs}"
    );
    for wrong in [
        serde_json::json!({"save": true, "reset": true}),
        serde_json::json!({"listed": {"list": "hidden", "path": secret}}),
        serde_json::json!({"listed": {"list": "nowhere", "path": secret, "add": true}}),
        serde_json::json!({"subagents": {}}),
        serde_json::json!({"subagents": {"mode": "danger-full-access"}}),
        serde_json::json!({"ownList": {"list": "writable", "own": true}}),
        serde_json::json!({"save": false}),
    ] {
        let refused = ask(wrong.clone());
        assert_eq!(refused["error"]["code"], -32602, "{wrong}: {refused}");
    }
    let reset = ask(serde_json::json!({"reset": true}))["result"].clone();
    assert_eq!(reset["projectSets"], false, "{reset}");
    assert_eq!(
        reset["hidden"],
        serde_json::json!([entry(&notes, false, false)]),
        "{reset}"
    );
    assert_eq!(reset["subagents"]["network"], false, "{reset}");
    let saved = ask(serde_json::json!({"subagents": {"network": true}}));
    assert_eq!(
        saved["result"]["subagents"]["setHere"]["network"], true,
        "{saved}"
    );
    let saved = ask(serde_json::json!({"save": true}))["result"].clone();
    assert_eq!(
        saved["message"], "Saved as the default for every project",
        "{saved}"
    );
    assert_eq!(saved["subagents"]["setHere"]["network"], false, "{saved}");
    assert_eq!(saved["projectSets"], false, "{saved}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_shows_and_changes_the_sandbox_through_the_extension_as_slash_sandbox() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-sandbox-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    let extra = scratch.0.join("extra");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&extra).unwrap();
    let extra = std::fs::canonicalize(&extra).unwrap();
    let settings = serde_json::json!({"hideCredentials": "never"});
    let (mut child, mut stdin, messages) =
        acp_with(&scratch.0, 1, settings, &["--sandbox", "workspace-write"]);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": {}}}),
    );
    let offered = &next(&messages)["result"]["_meta"]["io.github.leanandmean.scramjet"];
    let method = "_io.github.leanandmean.scramjet/sandbox";
    let methods = offered["methods"].as_array().unwrap();
    assert!(methods.iter().any(|m| m == method), "{offered}");
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = next(&messages)["result"]["sessionId"].clone();
    let mut id = 2;
    let mut ask = |method: &str, mut params: serde_json::Value| {
        id += 1;
        params["sessionId"] = session.clone();
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}),
        );
        until(&messages, |message| message["id"] == id).0
    };
    let shown = ask(method, serde_json::json!({}))["result"].clone();
    assert_eq!(shown["mode"], "workspace-write", "{shown}");
    assert_eq!(shown["network"], true, "{shown}");
    assert_eq!(shown["granted"], serde_json::json!([]), "{shown}");
    assert_eq!(shown["message"], serde_json::Value::Null, "{shown}");
    assert!(
        shown["summary"].as_str().unwrap().contains("Writable:"),
        "{shown}"
    );
    let added = ask(method, serde_json::json!({"add": extra}))["result"].clone();
    let said = format!("{} is writable for this session", extra.display());
    assert_eq!(added["message"], said, "{added}");
    assert_eq!(
        added["granted"],
        serde_json::json!([{"path": extra, "granted": true, "always": false, "from": "session"}]),
        "{added}"
    );
    let again = ask(method, serde_json::json!({"add": extra}));
    assert!(
        again["error"]["message"]
            .as_str()
            .unwrap()
            .ends_with("already writable"),
        "{again}"
    );
    let network = ask(method, serde_json::json!({"network": false}))["result"].clone();
    assert_eq!(network["network"], false, "{network}");
    assert_eq!(network["message"], "Sandbox: no network");
    assert_eq!(network["reach"], "everything", "{network}");
    let reach = ask(method, serde_json::json!({"reach": "minimal"}))["result"].clone();
    assert_eq!(reach["reach"], "minimal", "{reach}");
    assert_eq!(
        reach["message"],
        "Can read: this project and the system only"
    );
    let wrong = ask(method, serde_json::json!({"reach": true}));
    assert_eq!(wrong["error"]["code"], -32602, "{wrong}");
    let read_only = ask(method, serde_json::json!({"mode": "read-only"}))["result"].clone();
    assert_eq!(read_only["mode"], "read-only", "{read_only}");
    assert_eq!(read_only["network"], false, "{read_only}");
    assert_eq!(read_only["granted"].as_array().unwrap().len(), 1);
    let state = ask(
        "_io.github.leanandmean.scramjet/state",
        serde_json::json!({}),
    );
    assert_eq!(state["result"]["sandbox"], "read-only", "{state}");
    let removed = ask(method, serde_json::json!({"remove": extra}))["result"].clone();
    let said = format!("{} is read-only again", extra.display());
    assert_eq!(removed["message"], said, "{removed}");
    assert_eq!(removed["granted"], serde_json::json!([]), "{removed}");
    let gone = ask(method, serde_json::json!({"remove": extra}));
    assert!(
        gone["error"]["message"]
            .as_str()
            .unwrap()
            .ends_with("was not granted"),
        "{gone}"
    );
    let off = ask(method, serde_json::json!({"mode": "off"}))["result"].clone();
    assert_eq!(off["mode"], "danger-full-access", "{off}");
    assert_eq!(off["network"], false, "{off}");
    assert_eq!(
        off["message"],
        "No sandbox: the agent's tools run with your access, commands off the network"
    );
    let state = ask(
        "_io.github.leanandmean.scramjet/state",
        serde_json::json!({}),
    );
    assert_eq!(state["result"]["sandbox"], "danger-full-access", "{state}");
    // Without a sandbox, the network is still the user's to turn off.
    let on = ask(method, serde_json::json!({"network": true}))["result"].clone();
    assert_eq!(on["network"], true, "{on}");
    assert_eq!(on["message"], "Commands reach the network", "{on}");
    let no_network = ask(method, serde_json::json!({"network": false}))["result"].clone();
    assert_eq!(no_network["network"], false, "{no_network}");
    assert_eq!(
        no_network["message"],
        "Commands are kept off the network, with no sandbox"
    );
    // Without a sandbox, the reach kept to the project and the system hides what is taken out.
    let added = ask(method, serde_json::json!({"add": extra}))["result"].clone();
    let said = format!("{} is writable for this session", extra.display());
    assert_eq!(added["message"], said, "{added}");
    let removed = ask(method, serde_json::json!({"remove": extra}))["result"].clone();
    let said = format!("{} is hidden again", extra.display());
    assert_eq!(removed["message"], said, "{removed}");
    for wrong in [
        serde_json::json!({"mode": "open"}),
        serde_json::json!({"network": "yes"}),
        serde_json::json!({"add": " "}),
        serde_json::json!({"mode": "off", "network": true}),
    ] {
        let refused = ask(method, wrong.clone());
        assert_eq!(refused["error"]["code"], -32602, "{wrong}: {refused}");
    }
    let typed = serde_json::json!({"prompt": [{"type": "text", "text": "/add-dir /tmp"}]});
    let typed = ask("session/prompt", typed);
    assert!(
        typed["error"]["message"].as_str().unwrap().contains(method),
        "{typed}"
    );
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_fresh_session_steps_change_the_session_for_clients_that_follow() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-fresh-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    let flow = project.join(".scramjet/flow/commands");
    std::fs::create_dir_all(&flow).unwrap();
    let step = "---\nnext:\n  mode: closed\n  candidates:\n    - name: flow:done\n---\nStep.\n";
    std::fs::write(flow.join("flow:step.md"), step).unwrap();
    std::fs::write(flow.join("flow:done.md"), "Finish.\n").unwrap();
    let autonomy = "edges:\n  flow:step:\n    flow:done: chain\n";
    std::fs::write(project.join(".scramjet/autonomy.yaml"), autonomy).unwrap();
    for follows in [true, false] {
        let (port, _bodies) = serve_events(vec![
            report_events(
                "Stepped.",
                serde_json::json!({"status": "completed", "summary": "Stepped.",
                    "next_steps": [{"message": "/flow:done", "fresh_session": true,
                        "reason": "Finish."}],
                    "recommended_next_step": 0}),
            ),
            report_events(
                "All done.",
                serde_json::json!({"status": "completed", "summary": "Done."}),
            ),
        ]);
        let models = serde_json::json!([{"id": "claude-test", "contextWindow": 1000}]);
        let settings = serde_json::json!({"hideCredentials": "never"});
        let (mut child, mut stdin, messages) = acp_models(&scratch.0, port, models, settings, &[]);
        let capabilities = match follows {
            true => serde_json::json!({"_meta": {"io.github.leanandmean.scramjet": {}}}),
            false => serde_json::json!({}),
        };
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"protocolVersion": 1, "clientCapabilities": capabilities}}),
        );
        next(&messages);
        // A profile goes on in the fresh session's file, so resuming it keeps the profile.
        let profile = serde_json::json!({"appendSystemPrompt": "A task."});
        let meta = serde_json::json!({"io.github.leanandmean.scramjet": {"profile": profile}});
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
                "params": {"cwd": project, "mcpServers": [], "_meta": meta}}),
        );
        let started = next(&messages)["result"].clone();
        let session = started["sessionId"].clone();
        let first = started["_meta"]["io.github.leanandmean.scramjet"]["path"].clone();
        let first = std::path::PathBuf::from(first.as_str().unwrap_or_else(|| panic!("{started}")));
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "session/prompt",
                "params": {"sessionId": session,
                    "prompt": [{"type": "text", "text": "/flow:step"}]}}),
        );
        let (answer, before) = until(&messages, |message| message.get("id").is_some());
        assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
        let changed = (before.iter()).position(|message| {
            message["method"] == "_io.github.leanandmean.scramjet/session_changed"
        });
        let ids = |messages: &[serde_json::Value]| {
            let mut ids: Vec<_> = (messages.iter())
                .filter(|message| message["method"] == "session/update")
                .map(|message| message["params"]["sessionId"].clone())
                .collect();
            ids.dedup();
            ids
        };
        let texts: Vec<&str> = (before.iter())
            .filter_map(|message| message["params"]["update"]["content"]["text"].as_str())
            .collect();
        assert!(texts.contains(&"/flow:done"), "{texts:?}");
        assert!(texts.contains(&"All done."), "{texts:?}");
        let fresh = match follows {
            true => {
                let at = changed.unwrap_or_else(|| panic!("{before:?}"));
                let params = &before[at]["params"];
                assert_eq!(params["sessionId"], session, "{params}");
                let fresh = params["newSessionId"].clone();
                assert_ne!(fresh, session);
                assert_eq!(ids(&before[..at]), std::slice::from_ref(&session));
                assert_eq!(ids(&before[at..]), std::slice::from_ref(&fresh));
                fresh
            }
            false => {
                assert_eq!(changed, None, "{before:?}");
                assert_eq!(ids(&before), std::slice::from_ref(&session));
                assert!(
                    texts
                        .iter()
                        .any(|text| text.starts_with("✓ New session started")),
                    "{texts:?}"
                );
                session.clone()
            }
        };
        // The new id reaches the session, and with a follower so does the old one.
        for id in [&fresh, &session] {
            send(
                &mut stdin,
                serde_json::json!({"jsonrpc": "2.0", "id": 4, "method": "session/prompt",
                    "params": {"sessionId": id, "prompt": [{"type": "text", "text": "/model"}]}}),
            );
            let refused = next(&messages);
            assert!(
                refused["error"]["message"]
                    .as_str()
                    .unwrap()
                    .contains("built-in"),
                "{refused}"
            );
        }
        drop(stdin);
        assert!(child.wait().unwrap().success());
        let files: Vec<_> = (std::fs::read_dir(first.parent().unwrap()).unwrap())
            .map(|entry| entry.unwrap().path())
            .filter(|path| *path != first)
            .collect();
        assert_eq!(files.len(), 1, "{files:?}");
        let saved = std::fs::read_to_string(&files[0]).unwrap();
        let line = (saved.lines())
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
            .find(|line| line["type"] == "profile");
        assert_eq!(
            line.map(|line| line["profile"].clone()),
            Some(profile),
            "{saved}"
        );
        std::fs::remove_dir_all(first.parent().unwrap()).unwrap();
    }
}

/// A scripted Claude reply: `text`, then a `handoff` call with `input`.
#[cfg(unix)]
fn report_events(text: &str, input: serde_json::Value) -> Vec<String> {
    let mut events = vec![
        r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#.to_owned(),
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#.to_owned(),
        serde_json::json!({"type": "content_block_delta", "index": 0,
            "delta": {"type": "text_delta", "text": text}})
        .to_string(),
        r#"{"type":"content_block_stop","index":0}"#.to_owned(),
        serde_json::json!({"type": "content_block_start", "index": 1,
            "content_block": {"type": "tool_use", "id": "toolu_1",
                "name": "handoff", "input": {}}})
        .to_string(),
        serde_json::json!({"type": "content_block_delta", "index": 1,
            "delta": {"type": "input_json_delta", "partial_json": input.to_string()}})
        .to_string(),
        r#"{"type":"content_block_stop","index":1}"#.to_owned(),
    ];
    events.extend([
        r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":4}}"#.to_owned(),
        r#"{"type":"message_stop"}"#.to_owned(),
    ]);
    events
}

#[test]
#[cfg(unix)]
fn acp_offers_next_steps_with_the_extension_or_as_text_and_counts_down_under_autopilot() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-acp-next-{}", std::process::id())));
    let project = scratch.0.join("project");
    let flow = project.join(".scramjet/flow/commands");
    std::fs::create_dir_all(&flow).unwrap();
    let step = "---\nnext:\n  mode: closed\n  candidates:\n    - name: flow:done\n---\nStep.\n";
    std::fs::write(flow.join("flow:step.md"), step).unwrap();
    std::fs::write(flow.join("flow:done.md"), "Finish.\n").unwrap();
    let stepped = report_events(
        "Stepped.",
        serde_json::json!({"status": "completed", "summary": "Stepped.",
            "next_steps": [{"message": "/flow:done", "fresh_session": false, "reason": "Finish."}],
            "recommended_next_step": 0}),
    );
    let done = report_events(
        "All done.",
        serde_json::json!({"status": "completed", "summary": "Done."}),
    );
    let instead = [
        r#"{"type":"message_start","message":{"id":"msg_2","usage":{"input_tokens":3,"output_tokens":1}}}"#,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Instead."}}"#,
        r#"{"type":"content_block_stop","index":0}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}"#,
        r#"{"type":"message_stop"}"#,
    ]
    .map(str::to_owned)
    .to_vec();
    let scramjet = serde_json::json!({"_meta": {"io.github.leanandmean.scramjet": {}}});
    let booleans = serde_json::json!({"session": {"configOptions": {"boolean": {}}}});
    // A session in `project` for a client offering `capabilities`, autopilot set to `autopilot`
    // when given, and `/flow:step` sent: the process, its stdin and messages, the session's id,
    // the provider's bodies.
    let start = |capabilities: &serde_json::Value,
                 autopilot: Option<serde_json::Value>,
                 replies: Vec<Vec<String>>| {
        let (port, bodies) = serve_events(replies);
        let (child, mut stdin, messages) = acp(&scratch.0, port);
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"protocolVersion": 1, "clientCapabilities": capabilities}}),
        );
        next(&messages);
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
                "params": {"cwd": project, "mcpServers": []}}),
        );
        let started = next(&messages);
        let session = started["result"]["sessionId"].clone();
        let options = &started["result"]["configOptions"];
        let autopilot_of = |options: &serde_json::Value| {
            (options.as_array().unwrap().iter())
                .find(|option| option["id"] == "autopilot")
                .cloned()
                .unwrap()
        };
        autopilot_of(options);
        if let Some(value) = autopilot {
            send(
                &mut stdin,
                serde_json::json!({"jsonrpc": "2.0", "id": 5, "method": "session/set_config_option",
                    "params": {"sessionId": session, "configId": "autopilot", "value": value}}),
            );
            let (set, _) = until(&messages, |message| message["id"] == 5);
            assert!(set["result"]["configOptions"].is_array(), "{set}");
            let current = &autopilot_of(&set["result"]["configOptions"])["currentValue"];
            assert!(*current == true || *current == "on", "{set}");
        }
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "session/prompt",
                "params": {"sessionId": session,
                    "prompt": [{"type": "text", "text": "/flow:step"}]}}),
        );
        (child, stdin, messages, session, bodies)
    };
    let is_list = |message: &serde_json::Value| {
        message["method"] == "_io.github.leanandmean.scramjet/next_step"
    };
    let texts = |messages: &[serde_json::Value]| -> Vec<String> {
        (messages.iter())
            .filter_map(|message| message["params"]["update"]["content"]["text"].as_str())
            .map(str::to_owned)
            .collect()
    };

    // The extension: the step chosen runs; a list cancelled ends the turn.
    for (answer, runs) in [
        (serde_json::json!({"index": 0}), true),
        (serde_json::json!({"cancelled": true}), false),
    ] {
        let (mut child, mut stdin, messages, session, bodies) =
            start(&scramjet, None, vec![stepped.clone(), done.clone()]);
        let (list, _) = until(&messages, is_list);
        let params = &list["params"];
        assert_eq!(params["sessionId"], session);
        assert_eq!(params["kind"], "nextStep");
        assert_eq!(params["recommended"], 0);
        assert_eq!(params["model"], "test/claude-test");
        assert_eq!(params.get("autoselectMs"), None, "{list}");
        let offered = serde_json::json!([{"message": "/flow:done", "reason": "Finish.",
            "freshSession": false}]);
        assert_eq!(params["steps"], offered);
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": list["id"], "result": answer}),
        );
        let (ended, after) = until(&messages, |message| message["id"] == 3);
        assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
        let shown = texts(&after);
        assert_eq!(
            shown.iter().any(|text| text == "All done."),
            runs,
            "{shown:?}"
        );
        drop(stdin);
        assert!(child.wait().unwrap().success());
        let bodies: Vec<String> = bodies.try_iter().collect();
        assert_eq!(bodies.len(), if runs { 2 } else { 1 });
        if runs {
            assert!(bodies[1].contains("→ /flow:done"), "{}", bodies[1]);
        }
    }

    // Under autopilot the countdown takes the recommended step and withdraws the request,
    // unless the client holds it.
    for hold in [false, true] {
        let (mut child, mut stdin, messages, session, _bodies) = start(
            &scramjet,
            Some(serde_json::json!("on")),
            vec![stepped.clone(), done.clone()],
        );
        let (list, _) = until(&messages, is_list);
        assert_eq!(list["params"]["autoselectMs"], 3000, "{list}");
        if hold {
            send(
                &mut stdin,
                serde_json::json!({"jsonrpc": "2.0",
                    "method": "_io.github.leanandmean.scramjet/hold",
                    "params": {"sessionId": session}}),
            );
            std::thread::sleep(Duration::from_secs(4));
            send(
                &mut stdin,
                serde_json::json!({"jsonrpc": "2.0", "id": list["id"],
                    "result": {"cancelled": true}}),
            );
        }
        let (ended, after) = until(&messages, |message| message["id"] == 3);
        assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
        let withdrawn = (after.iter()).any(|message| {
            message["method"] == "$/cancel_request" && message["params"]["requestId"] == list["id"]
        });
        assert_eq!(withdrawn, !hold, "{after:?}");
        let shown = texts(&after);
        assert_eq!(
            shown.iter().any(|text| text == "All done."),
            !hold,
            "{shown:?}"
        );
        drop(stdin);
        assert!(child.wait().unwrap().success());
    }

    // Without the extension the list is said; autopilot's countdown runs the same, and a
    // prompt sent during it stops it and runs.
    for (autopilot, prompted) in [(None, false), (Some(true), false), (Some(true), true)] {
        let replies = match prompted {
            true => vec![stepped.clone(), instead.clone()],
            false => vec![stepped.clone(), done.clone()],
        };
        let capabilities = match autopilot {
            Some(_) => &booleans,
            None => &serde_json::json!({}),
        };
        let (mut child, mut stdin, messages, session, bodies) = start(
            capabilities,
            autopilot.map(serde_json::Value::Bool),
            replies,
        );
        let (list, _) = until(&messages, |message| {
            (message["params"]["update"]["content"]["text"].as_str())
                .is_some_and(|text| text.starts_with("Select next step:"))
        });
        let list = list["params"]["update"]["content"]["text"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(
            list.contains("/flow:done (recommended) — Finish."),
            "{list}"
        );
        let counts = autopilot.is_some();
        assert_eq!(list.contains("runs in 3 s"), counts, "{list}");
        if prompted {
            send(
                &mut stdin,
                serde_json::json!({"jsonrpc": "2.0", "id": 4, "method": "session/prompt",
                    "params": {"sessionId": session,
                        "prompt": [{"type": "text", "text": "do this instead"}]}}),
            );
        }
        let (ended, after) = until(&messages, |message| message["id"] == 3);
        assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
        assert!(!after.iter().any(is_list), "{after:?}");
        let shown = texts(&after);
        let ran = shown.iter().any(|text| text == "All done.");
        assert_eq!(ran, counts && !prompted, "{shown:?}");
        if prompted {
            assert!(shown.iter().any(|text| text == "Instead."), "{shown:?}");
            assert_eq!(next(&messages)["result"]["stopReason"], "end_turn");
        }
        drop(stdin);
        assert!(child.wait().unwrap().success());
        let bodies: Vec<String> = bodies.try_iter().collect();
        assert_eq!(bodies.len(), if counts || prompted { 2 } else { 1 });
        if prompted {
            assert!(bodies[1].contains("do this instead"), "{}", bodies[1]);
        }
    }
}

#[test]
#[cfg(unix)]
fn acp_offers_the_agents_suggested_steps_with_the_extension_or_as_text() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-suggest-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let suggested = serde_json::json!({
        "next_steps": [{"message": "Write the tests", "fresh_session": false, "reason": "Cover it."}],
        "recommended_next_step": 0});
    let scramjet = serde_json::json!({"_meta": {"io.github.leanandmean.scramjet": {}}});
    for capabilities in [scramjet, serde_json::json!({})] {
        let knows = capabilities != serde_json::json!({});
        let (port, _bodies) = serve_events(call_events("handoff", suggested.clone()));
        let (mut child, mut stdin, messages) = acp(&scratch.0, port);
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"protocolVersion": 1, "clientCapabilities": capabilities}}),
        );
        next(&messages);
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
                "params": {"cwd": project, "mcpServers": []}}),
        );
        let session = next(&messages)["result"]["sessionId"].clone();
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "session/prompt",
                "params": {"sessionId": session, "prompt": [{"type": "text", "text": "Go"}]}}),
        );
        let result = |message: &serde_json::Value| {
            message["params"]["update"]["sessionUpdate"] == "tool_call_update"
                && message["params"]["update"]["status"] == "completed"
        };
        let (call, _) = until(&messages, result);
        let output = call["params"]["update"]["content"][0]["content"]["text"].as_str();
        assert!(output.unwrap().starts_with("Handed off"), "{call}");
        if knows {
            let (list, _) = until(&messages, |message| {
                message["method"] == "_io.github.leanandmean.scramjet/next_step"
            });
            assert_eq!(list["params"]["kind"], "suggestion", "{list}");
            let offered = serde_json::json!([{"message": "Write the tests", "reason": "Cover it.",
                "freshSession": false}]);
            assert_eq!(list["params"]["steps"], offered);
            send(
                &mut stdin,
                serde_json::json!({"jsonrpc": "2.0", "id": list["id"],
                    "result": {"cancelled": true}}),
            );
        } else {
            let (list, _) = until(&messages, |message| {
                (message["params"]["update"]["content"]["text"].as_str())
                    .is_some_and(|text| text.contains("Write the tests (recommended) — Cover it."))
            });
            assert_eq!(
                list["params"]["update"]["sessionUpdate"],
                "agent_message_chunk"
            );
        }
        let (ended, _) = until(&messages, |message| message["id"] == 3);
        assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
        drop(stdin);
        assert!(child.wait().unwrap().success());
    }
}

#[test]
#[cfg(unix)]
fn acp_sends_a_text_step_chosen_unless_the_client_edits_it_first() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-text-step-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let suggested = serde_json::json!({
        "next_steps": [{"message": "Write the tests", "fresh_session": false, "reason": "Cover it."}],
        "recommended_next_step": 0});
    let (port, bodies) = serve_events(call_events("handoff", suggested));
    let (mut child, mut stdin, messages) = acp(&scratch.0, port);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1,
                "clientCapabilities": {"_meta": {"io.github.leanandmean.scramjet": {}}}}}),
    );
    next(&messages);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let session = next(&messages)["result"]["sessionId"].clone();
    let is_list = |message: &serde_json::Value| {
        message["method"] == "_io.github.leanandmean.scramjet/next_step"
    };
    for (id, edit) in [(3, false), (4, true)] {
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "session/prompt",
                "params": {"sessionId": session, "prompt": [{"type": "text", "text": "Go"}]}}),
        );
        let (list, _) = until(&messages, is_list);
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": list["id"],
                "result": {"index": 0, "edit": edit}}),
        );
        let (ended, before) = until(&messages, |message| message["id"] == id);
        assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
        let texts: Vec<_> = (before.iter())
            .filter_map(|message| message["params"]["update"]["content"]["text"].as_str())
            .collect();
        let shown = texts
            .iter()
            .any(|text| text.contains("Next: Write the tests"));
        assert_eq!(shown, edit, "{texts:?}");
        bodies.recv_timeout(Duration::from_secs(5)).unwrap();
        if !edit {
            // Sent as the user's prompt, the next request ending with it.
            let body: serde_json::Value =
                serde_json::from_str(&bodies.recv_timeout(Duration::from_secs(5)).unwrap())
                    .unwrap();
            let last = body["messages"].as_array().unwrap().last().unwrap();
            assert_eq!(last["role"], "user", "{last}");
            assert!(last.to_string().contains("Write the tests"), "{last}");
        }
    }
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_offers_again_the_next_step_list_a_fork_or_move_goes_back_to() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-reopen-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    let flow = project.join(".scramjet/flow/commands");
    std::fs::create_dir_all(&flow).unwrap();
    let step = "---\nnext:\n  mode: closed\n  candidates:\n    - name: flow:done\n---\nStep.\n";
    std::fs::write(flow.join("flow:step.md"), step).unwrap();
    std::fs::write(flow.join("flow:done.md"), "Finish.\n").unwrap();
    let stepped = report_events(
        "Stepped.",
        serde_json::json!({"status": "completed", "summary": "Stepped.",
            "next_steps": [{"message": "/flow:done", "fresh_session": false, "reason": "Finish."}],
            "recommended_next_step": 0}),
    );
    let done = report_events(
        "All done.",
        serde_json::json!({"status": "completed", "summary": "Done."}),
    );
    let other = [
        r#"{"type":"message_start","message":{"id":"msg_2","usage":{"input_tokens":3,"output_tokens":1}}}"#,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Other."}}"#,
        r#"{"type":"content_block_stop","index":0}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}"#,
        r#"{"type":"message_stop"}"#,
    ]
    .map(str::to_owned)
    .to_vec();
    let (port, bodies) = serve_events(vec![stepped, other, done]);
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 1000}]);
    let settings = serde_json::json!({"hideCredentials": "never"});
    let (mut child, mut stdin, messages) = acp_models(&scratch.0, port, models, settings, &[]);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1,
                "clientCapabilities": {"_meta": {"io.github.leanandmean.scramjet": {}}}}}),
    );
    next(&messages);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let first = next(&messages)["result"]["sessionId"].clone();
    let prompt = |id: u64, text: &str| {
        serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "session/prompt",
            "params": {"sessionId": first, "prompt": [{"type": "text", "text": text}]}})
    };
    let extension = |id: u64, method: &str, params: serde_json::Value| {
        serde_json::json!({"jsonrpc": "2.0", "id": id,
            "method": format!("_io.github.leanandmean.scramjet/{method}"), "params": params})
    };
    let is_list = |message: &serde_json::Value| {
        message["method"] == "_io.github.leanandmean.scramjet/next_step"
    };
    let cancelled = |list: &serde_json::Value| serde_json::json!({"jsonrpc": "2.0", "id": list["id"], "result": {"cancelled": true}});
    send(&mut stdin, prompt(3, "/flow:step"));
    let (list, _) = until(&messages, is_list);
    send(&mut stdin, cancelled(&list));
    let (ended, _) = until(&messages, |message| message["id"] == 3);
    assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
    send(&mut stdin, prompt(4, "other"));
    let (ended, _) = until(&messages, |message| message["id"] == 4);
    assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
    send(
        &mut stdin,
        extension(5, "tree", serde_json::json!({"sessionId": first})),
    );
    let (tree, _) = until(&messages, |message| message["id"] == 5);
    let entry = (tree["result"]["entries"].as_array().unwrap().iter())
        .find(|entry| entry["kind"] == "prompt" && entry["text"] == "other")
        .unwrap_or_else(|| panic!("{tree}"))["entryId"]
        .clone();

    // A move back there offers the list again; cancelled, the session is left idle.
    send(
        &mut stdin,
        extension(
            6,
            "navigate_tree",
            serde_json::json!({"sessionId": first, "entryId": entry}),
        ),
    );
    let (list, _) = until(&messages, is_list);
    assert_eq!(
        list["params"]["steps"][0]["message"], "/flow:done",
        "{list}"
    );
    send(&mut stdin, cancelled(&list));
    let (moved, _) = until(&messages, |message| message["id"] == 6);
    assert_eq!(moved["result"]["moved"], true, "{moved}");
    assert_eq!(moved["result"]["prompt"], "other", "{moved}");
    assert_eq!(moved["result"].get("stopReason"), None, "{moved}");

    // A fork there offers it again too, and the step chosen runs in the fork.
    send(
        &mut stdin,
        extension(
            7,
            "fork",
            serde_json::json!({"sessionId": first, "entryId": entry}),
        ),
    );
    let (list, _) = until(&messages, is_list);
    let fork = list["params"]["sessionId"].clone();
    assert_ne!(fork, first, "{list}");
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": list["id"], "result": {"index": 0}}),
    );
    let (forked, during) = until(&messages, |message| message["id"] == 7);
    assert_eq!(forked["result"]["sessionId"], fork, "{forked}");
    assert_eq!(forked["result"]["prompt"], "other", "{forked}");
    assert_eq!(forked["result"]["stopReason"], "end_turn", "{forked}");
    let shown = |text: &str| {
        (during.iter()).any(|message| message["params"]["update"]["content"]["text"] == text)
    };
    assert!(shown("/flow:done") && shown("All done."), "{during:?}");
    send(
        &mut stdin,
        extension(8, "tree", serde_json::json!({"sessionId": fork})),
    );
    let (tree, _) = until(&messages, |message| message["id"] == 8);
    let texts: Vec<_> = (tree["result"]["entries"].as_array().unwrap().iter())
        .filter_map(|entry| entry["text"].as_str())
        .collect();
    assert!(!texts.contains(&"other"), "{tree}");
    assert_eq!(texts.last(), Some(&"All done."), "{tree}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
    let bodies: Vec<String> = bodies.try_iter().collect();
    assert_eq!(bodies.len(), 3);
    assert!(bodies[2].contains("→ /flow:done"), "{}", bodies[2]);
    assert!(!bodies[2].contains(r#""text":"other""#), "{}", bodies[2]);
}

#[cfg(unix)]
#[test]
fn acp_profiled_sessions_set_the_model_and_level_without_saving_them() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-unsaved-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let models = serde_json::json!([
        {"id": "claude-test", "contextWindow": 1000, "reasoning": true},
        {"id": "claude-other", "contextWindow": 2000, "reasoning": true},
    ]);
    let settings = serde_json::json!({"hideCredentials": "never"});
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    let (mut child, mut stdin, messages) = acp_models(
        &scratch.0,
        port,
        models,
        settings.clone(),
        &["--no-session"],
    );
    let mut id = 0;
    let mut ask = |method: &str, params: serde_json::Value| {
        id += 1;
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}),
        );
        until(&messages, |message| message["id"] == id).0
    };
    ask("initialize", serde_json::json!({"protocolVersion": 1}));
    let started = ask(
        "session/new",
        serde_json::json!({"cwd": project, "mcpServers": [],
            "_meta": {"io.github.leanandmean.scramjet": {"profile": {}}}}),
    );
    let session = started["result"]["sessionId"].clone();
    for (option, value) in [("thought_level", "high"), ("model", "test/claude-other")] {
        let answer = ask(
            "session/set_config_option",
            serde_json::json!({"sessionId": session, "configId": option, "value": value}),
        );
        let options = answer["result"]["configOptions"].as_array().unwrap();
        let set = options.iter().find(|known| known["id"] == option).unwrap();
        assert_eq!(set["currentValue"], value, "{answer}");
    }
    let saved = std::fs::read_to_string(scratch.0.join("config/scramjet/settings.json")).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&saved).unwrap(),
        settings
    );
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_sets_the_model_and_thinking_level_between_and_during_turns() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-config-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let models = serde_json::json!([
        {"id": "claude-test", "contextWindow": 1000, "reasoning": true},
        {"id": "claude-other", "name": "Other", "contextWindow": 2000, "reasoning": true},
        {"id": "claude-plain", "contextWindow": 2000},
    ]);
    let booleans = serde_json::json!({"session": {"configOptions": {"boolean": {}}}});
    // A session with the provider at `port`: the process, its stdin and messages, the session's
    // id and the options it started with.
    let start = |port: u16| {
        let (child, mut stdin, messages) = acp_models(
            &scratch.0,
            port,
            models.clone(),
            serde_json::json!({"hideCredentials": "never"}),
            &[
                "--no-session",
                "--model",
                "test/claude-test",
                "--thinking",
                "low",
            ],
        );
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"protocolVersion": 1, "clientCapabilities": booleans}}),
        );
        next(&messages);
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/new",
                "params": {"cwd": project, "mcpServers": []}}),
        );
        let started = next(&messages);
        let session = started["result"]["sessionId"].clone();
        let options = started["result"]["configOptions"].clone();
        (child, stdin, messages, session, options)
    };
    let option = |options: &serde_json::Value, id: &str| {
        (options.as_array().unwrap().iter())
            .find(|option| option["id"] == id)
            .cloned()
            .unwrap_or_else(|| panic!("no {id} in {options}"))
    };
    let set = |stdin: &mut std::process::ChildStdin,
               id: u64,
               session: &serde_json::Value,
               option: &str,
               value: serde_json::Value| {
        send(
            stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "session/set_config_option",
                "params": {"sessionId": session, "configId": option, "value": value}}),
        );
    };

    // Set while a bash call runs, the model is taken at the turn's pause and answered before
    // the turn ends; the request after the call uses it.
    let (port, bodies) = serve_bash_call("sleep 1");
    let (mut child, mut stdin, messages, session, options) = start(port);
    let model = option(&options, "model");
    assert_eq!(model["currentValue"], "test/claude-test", "{options}");
    assert_eq!(model["category"], "model");
    let group = &model["options"][0];
    assert_eq!(group["group"], "test", "{options}");
    let names: Vec<_> = (group["options"].as_array().unwrap().iter())
        .map(|value| (value["value"].clone(), value["name"].clone()))
        .collect();
    assert_eq!(
        names,
        [
            ("test/claude-test".into(), "claude-test".into()),
            ("test/claude-other".into(), "Other".into()),
            ("test/claude-plain".into(), "claude-plain".into())
        ]
    );
    let level = option(&options, "thought_level");
    assert_eq!(level["currentValue"], "low", "{options}");
    assert_eq!(
        level["_meta"]["io.github.leanandmean.scramjet"]["reasons"],
        true
    );
    let levels: Vec<_> = (level["options"].as_array().unwrap().iter())
        .map(|value| value["value"].as_str().unwrap())
        .collect();
    assert_eq!(levels, ["none", "minimal", "low", "medium", "high"]);
    assert_eq!(level["options"][0]["name"], "Off");
    assert_eq!(option(&options, "autopilot")["currentValue"], false);

    set(&mut stdin, 4, &session, "thought_level", "high".into());
    let (answer, _) = until(&messages, |message| message["id"] == 4);
    let options = &answer["result"]["configOptions"];
    assert_eq!(
        option(options, "thought_level")["currentValue"],
        "high",
        "{answer}"
    );
    let saved = std::fs::read_to_string(scratch.0.join("config/scramjet/settings.json")).unwrap();
    assert!(saved.contains(r#""effortLevel": "high""#), "{saved}");
    for (id, option, value) in [
        (5, "model", serde_json::json!("test/claude-none")),
        (6, "thought_level", "xhigh".into()),
        (7, "autopilot", "maybe".into()),
        (8, "colour", "red".into()),
    ] {
        set(&mut stdin, id, &session, option, value);
        let (answer, _) = until(&messages, |message| message["id"] == id);
        assert_eq!(answer["error"]["code"], -32602, "{answer}");
    }
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": "go"}]}}),
    );
    until(&messages, |message| {
        message["params"]["update"]["status"] == "in_progress"
    });
    set(&mut stdin, 9, &session, "model", "test/claude-other".into());
    let (answer, _) = until(&messages, |message| message.get("id").is_some());
    assert_eq!(
        answer["id"], 9,
        "the change waits for the turn's end: {answer}"
    );
    let options = &answer["result"]["configOptions"];
    assert_eq!(
        option(options, "model")["currentValue"],
        "test/claude-other"
    );
    let (answer, updates) = until(&messages, |message| message["id"] == 3);
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    assert!(
        !(updates.iter())
            .any(|message| message["params"]["update"]["sessionUpdate"] == "config_option_update"),
        "the client's own change is in its answer only: {updates:?}"
    );
    let sent: Vec<serde_json::Value> = (0..2)
        .map(|_| {
            serde_json::from_str(&bodies.recv_timeout(Duration::from_secs(5)).unwrap()).unwrap()
        })
        .collect();
    assert_eq!(sent[0]["model"], "claude-test");
    assert_eq!(sent[1]["model"], "claude-other");
    let saved = std::fs::read_to_string(scratch.0.join("config/scramjet/settings.json")).unwrap();
    assert!(saved.contains("claude-other"), "remembered: {saved}");
    drop(stdin);
    assert!(child.wait().unwrap().success());

    // The agent's own switch is told in a `config_option_update`. A model with no levels keeps
    // the level's option, with the model's own only.
    let (port, _bodies) = serve_call(
        "switch_scramjet_model",
        serde_json::json!({"provider": "test", "model": "claude-plain"}),
    );
    let (mut child, mut stdin, messages, session, _) = start(port);
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": "go"}]}}),
    );
    let (answer, updates) = until(&messages, |message| message["id"] == 3);
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    let update = (updates.iter())
        .map(|message| &message["params"]["update"])
        .find(|update| update["sessionUpdate"] == "config_option_update")
        .unwrap_or_else(|| panic!("no config_option_update: {updates:?}"));
    let options = &update["configOptions"];
    assert_eq!(
        option(options, "model")["currentValue"],
        "test/claude-plain",
        "{update}"
    );
    let level = option(options, "thought_level");
    assert_eq!(level["currentValue"], "default", "{update}");
    assert_eq!(
        level["_meta"]["io.github.leanandmean.scramjet"]["reasons"],
        false
    );
    assert_eq!(
        level["options"],
        serde_json::json!([{"value": "default", "name": "Model's default"}])
    );
    for (id, value, code) in [(4, "default", None), (5, "high", Some(-32602))] {
        set(&mut stdin, id, &session, "thought_level", value.into());
        let (answer, _) = until(&messages, |message| message["id"] == id);
        assert_eq!(answer["error"]["code"].as_i64(), code, "{answer}");
    }
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_lists_the_sessions_running_terminals_hold() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-acp-live-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let project = std::fs::canonicalize(&project).unwrap();
    let text = [
        r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Done."}}"#,
        r#"{"type":"content_block_stop","index":0}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}"#,
        r#"{"type":"message_stop"}"#,
    ]
    .map(str::to_owned)
    .to_vec();
    let (port, bodies) = serve_events_after(vec![text], |_| Duration::from_secs(2));
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 1000}]);
    let settings = serde_json::json!({"hideCredentials": "never"});
    let (mut child, mut stdin, messages) = acp_models(&scratch.0, port, models, settings, &[]);
    let initialize = serde_json::json!({"jsonrpc": "2.0", "id": 0, "method": "initialize",
        "params": {"protocolVersion": 1}});
    send(&mut stdin, initialize);
    until(&messages, |message| message["id"] == 0);
    let mut ids = 0;
    let mut live = |stdin: &mut std::process::ChildStdin| {
        ids += 1;
        let method = "_io.github.leanandmean.scramjet/live_sessions";
        send(
            stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": ids, "method": method, "params": {}}),
        );
        let answer = until(&messages, |message| message["id"] == ids).0;
        answer["result"]["sessions"]
            .as_array()
            .unwrap_or_else(|| panic!("{answer}"))
            .clone()
    };
    assert!(live(&mut stdin).is_empty());
    // A terminal's session in line mode, its prompt's reply held for 2 s.
    let mut terminal = program(&binary())
        .args(["--model", "test/claude-test", "--retries", "0"])
        .current_dir(&project)
        .env("XDG_CONFIG_HOME", scratch.0.join("config"))
        .env("XDG_STATE_HOME", scratch.0.join("state"))
        .env("XDG_RUNTIME_DIR", scratch.0.join("runtime"))
        .env("SCRAMJET_CACHE", scratch.0.join("cache"))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut typed = terminal.stdin.take().unwrap();
    writeln!(typed, "first prompt").unwrap();
    let until_state =
        |live: &mut dyn FnMut(&mut std::process::ChildStdin) -> Vec<serde_json::Value>,
         stdin: &mut std::process::ChildStdin,
         state: &str| {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                let sessions = live(stdin);
                if sessions.len() == 1 && sessions[0]["state"] == state {
                    return sessions[0].clone();
                }
                assert!(Instant::now() < deadline, "never {state}: {sessions:?}");
                std::thread::sleep(Duration::from_millis(50));
            }
        };
    let running = until_state(&mut live, &mut stdin, "running");
    assert_eq!(running["pid"], terminal.id());
    assert_eq!(running["cwd"], project.to_str().unwrap());
    bodies.recv_timeout(Duration::from_secs(10)).unwrap();
    let idle = until_state(&mut live, &mut stdin, "idle");
    assert_eq!(idle["sessionId"], running["sessionId"]);
    assert_eq!(idle["title"], "first prompt");
    let path = &idle["_meta"]["io.github.leanandmean.scramjet"]["path"];
    assert!(
        std::path::Path::new(path.as_str().unwrap()).is_file(),
        "{idle}"
    );
    let since = idle["since"].as_str().unwrap();
    assert!(since.len() == 20 && since.ends_with('Z'), "{since}");
    // Killed, it leaves its record, which the next listing removes.
    terminal.kill().unwrap();
    terminal.wait().unwrap();
    assert!(live(&mut stdin).is_empty());
    let left = std::fs::read_dir(scratch.0.join("runtime/scramjet-live")).unwrap();
    assert_eq!(left.count(), 0);
    drop(stdin);
    child.wait().unwrap();
}

#[test]
#[cfg(unix)]
fn a_session_another_terminal_holds_is_forked_not_shared() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-held-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let project = std::fs::canonicalize(&project).unwrap();
    let text = [
        r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Done."}}"#,
        r#"{"type":"content_block_stop","index":0}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}"#,
        r#"{"type":"message_stop"}"#,
    ]
    .map(str::to_owned)
    .to_vec();
    let (port, bodies) = serve_events_after(vec![text], |_| Duration::ZERO);
    let config = scratch.0.join("config");
    std::fs::create_dir_all(config.join("scramjet")).unwrap();
    let models = serde_json::json!({"providers": {"test": {
        "baseUrl": format!("http://127.0.0.1:{port}"), "api": "anthropic-messages",
        "models": [{"id": "claude-test", "contextWindow": 1000}],
    }}});
    std::fs::write(config.join("scramjet/models.json"), models.to_string()).unwrap();
    let settings = serde_json::json!({"hideCredentials": "never"});
    std::fs::write(config.join("scramjet/settings.json"), settings.to_string()).unwrap();
    std::fs::create_dir_all(scratch.0.join("runtime")).unwrap();
    let scramjet = || {
        let mut command = program(&binary());
        command
            .args(["--model", "test/claude-test", "--retries", "0"])
            .current_dir(&project)
            .env("XDG_CONFIG_HOME", &config)
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("XDG_RUNTIME_DIR", scratch.0.join("runtime"))
            .env("SCRAMJET_CACHE", scratch.0.join("cache"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    };
    let mut terminal = scramjet().stdout(Stdio::null()).spawn().unwrap();
    let mut typed = terminal.stdin.take().unwrap();
    writeln!(typed, "first prompt").unwrap();
    bodies.recv_timeout(Duration::from_secs(10)).unwrap();
    let records = scratch.0.join("runtime/scramjet-live");
    let deadline = Instant::now() + Duration::from_secs(10);
    let path = loop {
        let record = (std::fs::read_dir(&records).into_iter().flatten().flatten())
            .filter(|entry| entry.path().extension().is_some_and(|e| e == "json"))
            .find_map(|entry| std::fs::read(entry.path()).ok())
            .and_then(|read| serde_json::from_slice::<serde_json::Value>(&read).ok())
            .filter(|record| record["state"] == "idle");
        if let Some(record) = record {
            break std::path::PathBuf::from(record["path"].as_str().unwrap());
        }
        assert!(Instant::now() < deadline, "no idle record");
        std::thread::sleep(Duration::from_millis(50));
    };
    let held = std::fs::read_to_string(&path).unwrap();
    let pid = terminal.id();
    let open = format!("is open in another terminal (process {pid})");
    // Without a terminal to ask on, `--session` and `-c` refuse and name `--fork`.
    for given in [&["--session", path.to_str().unwrap()][..], &["-c"]] {
        let ran = scramjet().args(given).args(["-p", "hi"]).output().unwrap();
        let said = String::from_utf8_lossy(&ran.stderr);
        assert!(!ran.status.success(), "{given:?}: {said}");
        assert!(
            said.contains(&open) && said.contains("--fork"),
            "{given:?}: {said}"
        );
    }
    // `/resume` forks it.
    let mut other = scramjet().spawn().unwrap();
    writeln!(other.stdin.take().unwrap(), "/resume 1").unwrap();
    let ran = other.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(
        said.contains(&format!(
            "Forked session, as another terminal has it open (process {pid})"
        )),
        "{said}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), held);
    drop(typed);
    terminal.wait().unwrap();
}

#[test]
#[cfg(unix)]
fn a_session_an_acp_client_holds_is_listed_and_not_shared() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-acp-held-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let project = std::fs::canonicalize(&project).unwrap();
    let text = [
        r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Done."}}"#,
        r#"{"type":"content_block_stop","index":0}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}"#,
        r#"{"type":"message_stop"}"#,
    ]
    .map(str::to_owned)
    .to_vec();
    let (port, bodies) = serve_events_after(vec![text], |_| Duration::from_secs(1));
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 1000}]);
    let settings = serde_json::json!({"hideCredentials": "never"});
    let start = |client: serde_json::Value| {
        let (child, mut stdin, messages) =
            acp_models(&scratch.0, port, models.clone(), settings.clone(), &[]);
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": 0, "method": "initialize",
                "params": {"protocolVersion": 1, "clientInfo": client}}),
        );
        until(&messages, |message| message["id"] == 0);
        (child, stdin, messages)
    };
    let (mut zed, mut stdin, messages) = start(serde_json::json!({"name": "zed", "title": "Zed"}));
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "session/new",
            "params": {"cwd": project, "mcpServers": []}}),
    );
    let created = until(&messages, |message| message["id"] == 1).0;
    let session = created["result"]["sessionId"].as_str().unwrap().to_owned();
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": "hi"}]}}),
    );
    // Another ACP client sees it running, then idle, named by the client holding it.
    let (mut other, mut asks, answers) = start(serde_json::json!({"name": "flightdeck"}));
    let mut ids = 0;
    let mut live_state = |state: &str| {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            ids += 1;
            let method = "_io.github.leanandmean.scramjet/live_sessions";
            send(
                &mut asks,
                serde_json::json!({"jsonrpc": "2.0", "id": ids, "method": method, "params": {}}),
            );
            let answer = until(&answers, |message| message["id"] == ids).0;
            let sessions = answer["result"]["sessions"].as_array().unwrap().clone();
            if sessions.len() == 1 && sessions[0]["state"] == state {
                return sessions[0].clone();
            }
            assert!(Instant::now() < deadline, "never {state}: {sessions:?}");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    let running = live_state("running");
    assert_eq!(running["sessionId"], session.as_str());
    assert_eq!(running["pid"], zed.id());
    assert_eq!(running["client"], "Zed");
    bodies.recv_timeout(Duration::from_secs(10)).unwrap();
    until(&messages, |message| message["id"] == 2);
    let idle = live_state("idle");
    let path = idle["_meta"]["io.github.leanandmean.scramjet"]["path"]
        .as_str()
        .unwrap()
        .to_owned();
    let held = std::fs::read_to_string(&path).unwrap();
    // The holder's own connection does not list its session as another's.
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 3,
            "method": "_io.github.leanandmean.scramjet/live_sessions", "params": {}}),
    );
    let own = until(&messages, |message| message["id"] == 3).0;
    assert_eq!(own["result"]["sessions"], serde_json::json!([]), "{own}");
    // A terminal does not open it.
    let ran = program(&binary())
        .args(["--model", "test/claude-test", "--retries", "0"])
        .args(["--session", &path, "-p", "hi"])
        .current_dir(&project)
        .env("XDG_CONFIG_HOME", scratch.0.join("config"))
        .env("XDG_STATE_HOME", scratch.0.join("state"))
        .env("XDG_RUNTIME_DIR", scratch.0.join("runtime"))
        .env("SCRAMJET_CACHE", scratch.0.join("cache"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(!ran.status.success(), "{said}");
    let open = format!("is open in Zed (process {})", zed.id());
    assert!(said.contains(&open) && said.contains("--fork"), "{said}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), held);
    // Closed, the session is free again.
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 4, "method": "session/close",
            "params": {"sessionId": session}}),
    );
    until(&messages, |message| message["id"] == 4);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        ids += 1;
        send(
            &mut asks,
            serde_json::json!({"jsonrpc": "2.0", "id": ids,
                "method": "_io.github.leanandmean.scramjet/live_sessions", "params": {}}),
        );
        let answer = until(&answers, |message| message["id"] == ids).0;
        if answer["result"]["sessions"] == serde_json::json!([]) {
            break;
        }
        assert!(Instant::now() < deadline, "still held: {answer}");
        std::thread::sleep(Duration::from_millis(50));
    }
    drop((stdin, asks));
    zed.wait().unwrap();
    other.wait().unwrap();
}

#[test]
#[cfg(unix)]
fn acp_follows_a_terminals_session_read_only() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-watch-{}", std::process::id())),
    );
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let project = std::fs::canonicalize(&project).unwrap();
    let reply = |text: &str| {
        [
            r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#.to_owned(),
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#.to_owned(),
            serde_json::json!({"type": "content_block_delta", "index": 0,
                "delta": {"type": "text_delta", "text": text}}).to_string(),
            r#"{"type":"content_block_stop","index":0}"#.to_owned(),
            r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}"#.to_owned(),
            r#"{"type":"message_stop"}"#.to_owned(),
        ]
        .to_vec()
    };
    let go = scratch.0.join("go");
    let command = format!(
        "while [ ! -e '{}' ]; do sleep 0.05; done; echo ran",
        go.display()
    );
    let bash = vec![
        r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#.to_owned(),
        serde_json::json!({"type": "content_block_start", "index": 0,
            "content_block": {"type": "tool_use", "id": "toolu_1", "name": "bash", "input": {}}})
        .to_string(),
        serde_json::json!({"type": "content_block_delta", "index": 0, "delta": {"type": "input_json_delta",
            "partial_json": serde_json::json!({"command": command}).to_string()}})
        .to_string(),
        r#"{"type":"content_block_stop","index":0}"#.to_owned(),
        r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":4}}"#.to_owned(),
        r#"{"type":"message_stop"}"#.to_owned(),
    ];
    let (port, bodies) = serve_events_after(
        vec![
            reply("Done."),
            reply("Again."),
            reply("Summary."),
            // The turn `/compact` cuts has its start summarized apart.
            reply("Summary."),
            bash,
            reply("Ran."),
        ],
        |_| Duration::ZERO,
    );
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 200000}]);
    // Little kept, so that `/compact` has something to summarize.
    let settings =
        serde_json::json!({"hideCredentials": "never", "compaction": {"keepRecentTokens": 1}});
    let (mut child, mut stdin, messages) = acp_models(&scratch.0, port, models, settings, &[]);
    let initialize = serde_json::json!({"jsonrpc": "2.0", "id": 0, "method": "initialize",
        "params": {"protocolVersion": 1}});
    send(&mut stdin, initialize);
    until(&messages, |message| message["id"] == 0);
    let watch = "_io.github.leanandmean.scramjet/watch";
    let watch_request = |id: u64, session: &str| {
        serde_json::json!({"jsonrpc": "2.0", "id": id, "method": watch,
            "params": {"sessionId": session}})
    };
    send(&mut stdin, watch_request(1, "nobody"));
    let refused = until(&messages, |message| message["id"] == 1).0;
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
    let mut terminal = program(&binary())
        .args(["--model", "test/claude-test", "--retries", "0"])
        .current_dir(&project)
        .env("XDG_CONFIG_HOME", scratch.0.join("config"))
        .env("XDG_STATE_HOME", scratch.0.join("state"))
        .env("XDG_RUNTIME_DIR", scratch.0.join("runtime"))
        .env("SCRAMJET_CACHE", scratch.0.join("cache"))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut typed = terminal.stdin.take().unwrap();
    writeln!(typed, "first prompt").unwrap();
    bodies.recv_timeout(Duration::from_secs(10)).unwrap();
    let live = "_io.github.leanandmean.scramjet/live_sessions";
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut ids = 1;
    let session = loop {
        ids += 1;
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": ids, "method": live, "params": {}}),
        );
        let answer = until(&messages, |message| message["id"] == ids).0;
        let sessions = answer["result"]["sessions"].as_array().unwrap().clone();
        if let [session] = &sessions[..]
            && session["state"] == "idle"
            && session["title"] == "first prompt"
        {
            break session["sessionId"].as_str().unwrap().to_owned();
        }
        assert!(Instant::now() < deadline, "never idle: {sessions:?}");
        std::thread::sleep(Duration::from_millis(50));
    };
    // Watched, its branch replays before the answer, each update carrying its entry's line.
    send(&mut stdin, watch_request(100, &session));
    let (answer, replayed) = until(&messages, |message| message["id"] == 100);
    assert_eq!(answer["result"], serde_json::json!({}), "{answer}");
    let shown = |updates: &[serde_json::Value]| -> Vec<(String, String)> {
        (updates.iter())
            .filter(|message| message["params"]["sessionId"] == session.as_str())
            .map(|message| &message["params"]["update"])
            .filter(|update| update["content"]["text"].is_string())
            .map(|update| {
                let line = &update["_meta"]["io.github.leanandmean.scramjet"]["entryId"];
                assert!(line.is_u64(), "{update}");
                let kind = update["sessionUpdate"].as_str().unwrap().to_owned();
                (kind, update["content"]["text"].as_str().unwrap().to_owned())
            })
            .collect()
    };
    let pair = |kind: &str, text: &str| (kind.to_owned(), text.to_owned());
    assert_eq!(
        shown(&replayed),
        [
            pair("user_message_chunk", "first prompt"),
            pair("agent_message_chunk", "Done.")
        ]
    );
    // Loading or resuming it would write to the terminal's file.
    let cwd = project.to_str().unwrap();
    for (id, method) in [(101, "session/load"), (102, "session/resume")] {
        send(
            &mut stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method,
                "params": {"sessionId": session, "cwd": cwd, "mcpServers": []}}),
        );
        let refused = until(&messages, |message| message["id"] == id).0;
        let message = refused["error"]["message"].as_str().unwrap_or_default();
        assert!(message.contains("open in another terminal"), "{refused}");
    }
    // What the terminal does next follows as its file takes it.
    writeln!(typed, "second prompt").unwrap();
    bodies.recv_timeout(Duration::from_secs(10)).unwrap();
    let (_, followed) = until(&messages, |message| {
        message["params"]["update"]["content"]["text"] == "Again."
    });
    assert_eq!(
        shown(&followed),
        [pair("user_message_chunk", "second prompt")]
    );
    // A compaction makes another branch of it: it is shown again from its start.
    writeln!(typed, "/compact").unwrap();
    bodies.recv_timeout(Duration::from_secs(10)).unwrap();
    let reset = until(&messages, |message| {
        message["method"] == "_io.github.leanandmean.scramjet/watch_reset"
    })
    .0;
    assert_eq!(reset["params"]["sessionId"], session.as_str(), "{reset}");
    let (_, replayed) = until(&messages, |message| {
        message["params"]["update"]["content"]["text"] == "Again."
    });
    assert_eq!(
        shown(&replayed),
        [pair("agent_message_chunk", "Context compacted.")]
    );
    // A call shows running before its result is in, and its result updates it.
    writeln!(typed, "third prompt").unwrap();
    let tool_call = |message: &serde_json::Value| {
        message["params"]["update"]["rawInput"]["command"] == command.as_str()
    };
    let running = until(&messages, tool_call).0;
    let running = &running["params"]["update"];
    assert_eq!(running["sessionUpdate"], "tool_call", "{running}");
    assert_eq!(running["status"], "in_progress", "{running}");
    std::fs::write(&go, "").unwrap();
    let (done, _) = until(&messages, |message| {
        message["params"]["update"]["toolCallId"] == running["toolCallId"]
            && message["params"]["update"]["status"] == "completed"
    });
    let done = &done["params"]["update"];
    assert_eq!(done["sessionUpdate"], "tool_call_update", "{done}");
    assert!(done.to_string().contains("ran"), "{done}");
    until(&messages, |message| {
        message["params"]["update"]["content"]["text"] == "Ran."
    });
    // Its terminal gone, the watch ends; `unwatch` after it is answered all the same.
    drop(typed);
    terminal.wait().unwrap();
    let ended = until(&messages, |message| {
        message["method"] == "_io.github.leanandmean.scramjet/watch_ended"
    })
    .0;
    assert_eq!(ended["params"]["sessionId"], session.as_str(), "{ended}");
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 103,
            "method": "_io.github.leanandmean.scramjet/unwatch",
            "params": {"sessionId": session}}),
    );
    until(&messages, |message| message["id"] == 103);
    drop(stdin);
    child.wait().unwrap();
}

#[test]
#[cfg(unix)]
fn acp_lists_resumes_closes_and_deletes_saved_sessions() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-acp-sessions-{}", std::process::id())),
    );
    let (project, other) = (scratch.0.join("project"), scratch.0.join("other"));
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    let (project, other) = (
        std::fs::canonicalize(&project).unwrap(),
        std::fs::canonicalize(&other).unwrap(),
    );
    let text = [
        r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":3,"output_tokens":1}}}"#,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Done."}}"#,
        r#"{"type":"content_block_stop","index":0}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}"#,
        r#"{"type":"message_stop"}"#,
    ]
    .map(str::to_owned)
    .to_vec();
    let (port, bodies) = serve_events(vec![text]);
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 1000}]);
    let settings = serde_json::json!({"hideCredentials": "never"});
    let (mut child, mut stdin, messages) = acp_models(&scratch.0, port, models, settings, &[]);
    let mut ids = 0;
    let mut request = |stdin: &mut std::process::ChildStdin, method: &str, params| {
        ids += 1;
        send(
            stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": ids, "method": method, "params": params}),
        );
        until(&messages, |message| message["id"] == ids)
    };
    let initialized = request(
        &mut stdin,
        "initialize",
        serde_json::json!({"protocolVersion": 1}),
    );
    let capabilities = &initialized.0["result"]["agentCapabilities"]["sessionCapabilities"];
    assert_eq!(
        *capabilities,
        serde_json::json!({"list": {}, "resume": {}, "close": {}, "delete": {}})
    );
    // Three sessions with a turn each, two in `project`, the newest last.
    let mut started = Vec::new();
    for (cwd, prompt) in [
        (&project, "first prompt\nmore of it"),
        (&other, "elsewhere"),
        (&project, "second"),
    ] {
        let params = serde_json::json!({"cwd": cwd, "mcpServers": []});
        let session = request(&mut stdin, "session/new", params).0["result"]["sessionId"].clone();
        let prompt = serde_json::json!([{"type": "text", "text": prompt}]);
        let params = serde_json::json!({"sessionId": session, "prompt": prompt});
        let (ended, _) = request(&mut stdin, "session/prompt", params);
        assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
        bodies.recv_timeout(Duration::from_secs(5)).unwrap();
        started.push(session);
        // Their files' times differ.
        std::thread::sleep(Duration::from_millis(20));
    }
    let answer = request(
        &mut stdin,
        "session/list",
        serde_json::json!({"cwd": project}),
    )
    .0;
    let sessions = answer["result"]["sessions"].as_array().unwrap().clone();
    assert_eq!(answer["result"].get("nextCursor"), None, "{answer}");
    let shown: Vec<_> = (sessions.iter())
        .map(|session| (session["sessionId"].clone(), session["title"].clone()))
        .collect();
    assert_eq!(
        shown,
        [
            (started[2].clone(), "second".into()),
            (started[0].clone(), "first prompt".into())
        ]
    );
    assert_eq!(sessions[0]["cwd"], project.to_str().unwrap());
    let updated = sessions[0]["updatedAt"].as_str().unwrap();
    assert!(
        updated.len() == 20 && updated.starts_with("20") && updated.ends_with('Z'),
        "{updated}"
    );
    let meta = &sessions[0]["_meta"]["io.github.leanandmean.scramjet"];
    let path = &meta["path"];
    assert!(
        std::path::Path::new(path.as_str().unwrap()).is_file(),
        "{path}"
    );
    assert_eq!(
        (&meta["named"], &meta["itemCount"], &meta["outcome"]),
        (&false.into(), &2.into(), &"Done.".into()),
        "{meta}"
    );
    let answer = request(&mut stdin, "session/list", serde_json::json!({})).0;
    assert_eq!(answer["result"]["sessions"].as_array().unwrap().len(), 3);
    let answer = request(
        &mut stdin,
        "session/list",
        serde_json::json!({"cursor": "2"}),
    )
    .0;
    let sessions = answer["result"]["sessions"].as_array().unwrap().clone();
    assert_eq!(sessions.len(), 1, "{answer}");
    assert_eq!(sessions[0]["sessionId"], started[0]);
    let answer = request(
        &mut stdin,
        "session/list",
        serde_json::json!({"cursor": "page two"}),
    )
    .0;
    assert_eq!(answer["error"]["code"], -32602, "{answer}");

    // Closing twice answers both times; the closed session takes no prompts.
    for _ in 0..2 {
        let params = serde_json::json!({"sessionId": started[0]});
        let (answer, _) = request(&mut stdin, "session/close", params);
        assert_eq!(answer["result"], serde_json::json!({}), "{answer}");
    }
    let prompt = serde_json::json!([{"type": "text", "text": "again"}]);
    let params = serde_json::json!({"sessionId": started[0], "prompt": prompt});
    let (answer, _) = request(&mut stdin, "session/prompt", params);
    assert_eq!(answer["error"]["code"], -32002, "{answer}");
    assert_eq!(answer["error"]["data"]["sessionId"], started[0], "{answer}");

    // Unknown, not an id, or open in another folder: refused, an unknown one named.
    let resume = |session: &serde_json::Value, cwd: &std::path::Path| serde_json::json!({"sessionId": session, "cwd": cwd, "mcpServers": []});
    for (params, code) in [
        (resume(&"1-2".into(), &project), -32002),
        (resume(&"../other".into(), &project), -32002),
        (resume(&started[2], &other), -32602),
    ] {
        for method in ["session/resume", "session/load"] {
            let (answer, _) = request(&mut stdin, method, params.clone());
            assert_eq!(answer["error"]["code"], code, "{params}: {answer}");
            if code == -32002 {
                assert_eq!(answer["error"]["data"]["sessionId"], params["sessionId"]);
            }
        }
    }
    // One open already goes on: resumed it shows nothing, loaded its branch again.
    let (answer, before) = request(&mut stdin, "session/resume", resume(&started[2], &project));
    assert_eq!(answer["result"]["sessionId"], started[2], "{answer}");
    assert!(answer["result"]["configOptions"].is_array(), "{answer}");
    let kinds: Vec<_> = (before.iter())
        .map(|message| message["params"]["update"]["sessionUpdate"].as_str())
        .collect();
    assert_eq!(kinds, [Some("usage_update")], "{before:?}");
    let (answer, before) = request(&mut stdin, "session/load", resume(&started[2], &project));
    assert_eq!(answer["result"]["sessionId"], started[2], "{answer}");
    let shown: Vec<_> = (before.iter())
        .map(|message| &message["params"]["update"])
        .filter(|update| {
            update["sessionUpdate"]
                .as_str()
                .is_some_and(|kind| kind.ends_with("message_chunk"))
        })
        .map(|update| {
            (
                update["sessionUpdate"].as_str().unwrap(),
                update["content"]["text"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("user_message_chunk", "second"),
            ("agent_message_chunk", "Done.")
        ],
        "{before:?}"
    );
    // Resumed, in another folder too, it replays nothing and goes on from its conversation
    // there, still listed with its first project's sessions.
    let (answer, before) = request(&mut stdin, "session/resume", resume(&started[0], &other));
    assert!(answer["result"]["configOptions"].is_array(), "{answer}");
    assert!(before.is_empty(), "{before:?}");
    let prompt = serde_json::json!([{"type": "text", "text": "and then"}]);
    let params = serde_json::json!({"sessionId": started[0], "prompt": prompt});
    let (ended, _) = request(&mut stdin, "session/prompt", params);
    assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
    let body = bodies.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(
        body.contains("more of it") && body.contains("and then"),
        "{body}"
    );
    let there = format!("Current working directory: {}", other.display());
    assert!(body.contains(&there), "{body}");
    let answer = request(
        &mut stdin,
        "session/list",
        serde_json::json!({"cwd": project}),
    )
    .0;
    let listed: Vec<_> = (answer["result"]["sessions"].as_array().unwrap().iter())
        .map(|session| (session["sessionId"].clone(), session["cwd"].clone()))
        .collect();
    assert_eq!(
        listed[0],
        (started[0].clone(), project.to_str().into()),
        "{answer}"
    );

    // Deleting an open session is refused; a closed one goes from the list, and deleting it
    // again, or one never saved, succeeds.
    let params = serde_json::json!({"sessionId": started[1]});
    let (answer, _) = request(&mut stdin, "session/delete", params.clone());
    assert_eq!(answer["error"]["code"], -32602, "{answer}");
    request(&mut stdin, "session/close", params.clone());
    for params in [
        params.clone(),
        params,
        serde_json::json!({"sessionId": "1-2"}),
        serde_json::json!({"sessionId": "../other"}),
    ] {
        let (answer, _) = request(&mut stdin, "session/delete", params.clone());
        assert_eq!(
            answer["result"],
            serde_json::json!({}),
            "{params}: {answer}"
        );
    }
    let answer = request(&mut stdin, "session/list", serde_json::json!({})).0;
    let listed: Vec<_> = (answer["result"]["sessions"].as_array().unwrap().iter())
        .map(|session| session["sessionId"].clone())
        .collect();
    assert_eq!(listed, [started[0].clone(), started[2].clone()], "{answer}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
#[cfg(unix)]
fn acp_loads_a_saved_session_replaying_its_branch() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-cli-acp-load-{}", std::process::id())));
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let project = std::fs::canonicalize(&project).unwrap();
    std::fs::write(project.join("a.txt"), "alpha\n").unwrap();
    let event = |value: serde_json::Value| value.to_string();
    let start = |id: &str| {
        event(serde_json::json!({"type": "message_start",
            "message": {"id": id, "usage": {"input_tokens": 3, "output_tokens": 1}}}))
    };
    let end = |reason: &str| {
        [
            event(serde_json::json!({"type": "message_delta",
                "delta": {"stop_reason": reason}, "usage": {"output_tokens": 4}})),
            event(serde_json::json!({"type": "message_stop"})),
        ]
    };
    let mut call = vec![
        start("msg_1"),
        event(
            serde_json::json!({"type": "content_block_start", "index": 0,
            "content_block": {"type": "thinking", "thinking": ""}}),
        ),
        event(
            serde_json::json!({"type": "content_block_delta", "index": 0,
            "delta": {"type": "thinking_delta", "thinking": "Need the file."}}),
        ),
        event(
            serde_json::json!({"type": "content_block_delta", "index": 0,
            "delta": {"type": "signature_delta", "signature": "s"}}),
        ),
        event(serde_json::json!({"type": "content_block_stop", "index": 0})),
        event(
            serde_json::json!({"type": "content_block_start", "index": 1,
            "content_block": {"type": "tool_use", "id": "toolu_1", "name": "read", "input": {}}}),
        ),
        event(
            serde_json::json!({"type": "content_block_delta", "index": 1,
            "delta": {"type": "input_json_delta", "partial_json": r#"{"path":"a.txt"}"#}}),
        ),
        event(serde_json::json!({"type": "content_block_stop", "index": 1})),
    ];
    call.extend(end("tool_use"));
    let mut text = vec![
        start("msg_2"),
        event(
            serde_json::json!({"type": "content_block_start", "index": 0,
            "content_block": {"type": "text", "text": ""}}),
        ),
        event(
            serde_json::json!({"type": "content_block_delta", "index": 0,
            "delta": {"type": "text_delta", "text": "It says alpha."}}),
        ),
        event(serde_json::json!({"type": "content_block_stop", "index": 0})),
    ];
    text.extend(end("end_turn"));
    let (port, bodies) = serve_events(vec![call, text]);
    let models = serde_json::json!([{"id": "claude-test", "contextWindow": 1000}]);
    let settings = serde_json::json!({"hideCredentials": "never"});
    let (mut child, mut stdin, messages) = acp_models(&scratch.0, port, models, settings, &[]);
    let mut ids = 0;
    let mut request = |stdin: &mut std::process::ChildStdin, method: &str, params| {
        ids += 1;
        send(
            stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": ids, "method": method, "params": params}),
        );
        until(&messages, |message| message["id"] == ids)
    };
    let initialized = request(
        &mut stdin,
        "initialize",
        serde_json::json!({"protocolVersion": 1}),
    );
    assert_eq!(
        initialized.0["result"]["agentCapabilities"]["loadSession"],
        true
    );
    let params = serde_json::json!({"cwd": project, "mcpServers": []});
    let session = request(&mut stdin, "session/new", params).0["result"]["sessionId"].clone();
    let prompt = serde_json::json!([{"type": "text", "text": "what does a.txt say?"}]);
    let params = serde_json::json!({"sessionId": session, "prompt": prompt});
    let (ended, live) = request(&mut stdin, "session/prompt", params);
    assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
    for _ in 0..2 {
        bodies.recv_timeout(Duration::from_secs(5)).unwrap();
    }
    let params = serde_json::json!({"sessionId": session});
    request(&mut stdin, "session/close", params);

    let load = |cwd: &std::path::Path| serde_json::json!({"sessionId": session, "cwd": cwd, "mcpServers": []});
    let (answer, replayed) = request(&mut stdin, "session/load", load(&project));
    assert!(answer["result"]["configOptions"].is_array(), "{answer}");
    let updates: Vec<serde_json::Value> = (replayed.iter())
        .inspect(|message| assert_eq!(message["params"]["sessionId"], session, "{message}"))
        .map(|message| message["params"]["update"].clone())
        .collect();
    let kinds: Vec<&str> = (updates.iter())
        .map(|update| update["sessionUpdate"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            "user_message_chunk",
            "agent_thought_chunk",
            "agent_thought_chunk",
            "tool_call",
            "agent_message_chunk"
        ],
        "{updates:?}"
    );
    assert_eq!(updates[0]["content"]["text"], "what does a.txt say?");
    assert_eq!(updates[1]["content"]["text"], "Need the file.");
    // Reasoning and its reply share a response; the user's prompt and the call's reply do not.
    assert_eq!(updates[1]["messageId"], updates[2]["messageId"]);
    assert_ne!(updates[0]["messageId"], updates[1]["messageId"]);
    assert_ne!(updates[1]["messageId"], updates[4]["messageId"]);
    let call = &updates[3];
    assert_eq!(call["status"], "completed", "{call}");
    assert_eq!(call["kind"], "read");
    assert_eq!(call["rawInput"], serde_json::json!({"path": "a.txt"}));
    assert_eq!(
        call["locations"],
        serde_json::json!([{"path": project.join("a.txt")}])
    );
    assert!(
        call["content"][0]["content"]["text"]
            .as_str()
            .unwrap()
            .contains("alpha"),
        "{call}"
    );
    assert_eq!(updates[4]["content"]["text"], "It says alpha.");
    // Each replayed update names its entry, as `tree` lists them.
    let entry = |update: &serde_json::Value| {
        update["_meta"]["io.github.leanandmean.scramjet"]["entryId"]
            .as_u64()
            .unwrap_or_else(|| panic!("no entryId: {update}"))
    };
    let params = serde_json::json!({"sessionId": session});
    let (tree, _) = request(&mut stdin, "_io.github.leanandmean.scramjet/tree", params);
    let listed = |kind: &str| {
        (tree["result"]["entries"].as_array().unwrap().iter())
            .find(|listed| listed["kind"] == kind)
            .and_then(|listed| listed["entryId"].as_u64())
            .unwrap_or_else(|| panic!("no {kind}: {tree}"))
    };
    assert_eq!(entry(&updates[0]), listed("prompt"));
    assert_eq!(entry(&updates[3]), listed("toolResult"));
    assert_eq!(entry(&updates[4]), listed("reply"));
    assert_eq!(entry(&updates[1]), entry(&updates[2]));
    assert!((entry(&updates[0]) + 1..entry(&updates[3])).contains(&entry(&updates[1])));
    // A call carries its run's saved time, and a response's last item the response's.
    let times = |update: &serde_json::Value, key: &str| {
        update["_meta"]["io.github.leanandmean.scramjet"][key].clone()
    };
    let ran = times(call, "ran");
    assert!(ran["durationMs"].is_u64(), "{call}");
    let started = ran["startedAt"]
        .as_str()
        .unwrap_or_else(|| panic!("{call}"));
    assert!(
        started.len() == 24 && started.ends_with('Z') && started.as_bytes()[19] == b'.',
        "{started}"
    );
    for update in [call, &updates[4]] {
        let response = times(update, "response");
        assert!(response["durationMs"].is_u64(), "{update}");
        assert!(response["firstOutputMs"].is_u64(), "{update}");
    }
    let replied = times(call, "response");
    assert!(replied["startedAt"].as_str().unwrap() <= started, "{call}");
    for update in [&updates[0], &updates[1], &updates[2]] {
        assert!(times(update, "response").is_null(), "{update}");
        assert!(times(update, "ran").is_null(), "{update}");
    }
    assert!(times(&updates[4], "ran").is_null());
    // The live turn's call carried the same input.
    let live_call = (live.iter())
        .map(|message| &message["params"]["update"])
        .find(|update| update["sessionUpdate"] == "tool_call")
        .unwrap();
    assert_eq!(live_call["rawInput"], call["rawInput"]);
    // Loaded again while open, it shows the same entries again, then goes on from its
    // conversation.
    let (answer, again) = request(&mut stdin, "session/load", load(&project));
    assert_eq!(answer["result"]["sessionId"], session, "{answer}");
    let usage = again.last().unwrap();
    assert_eq!(
        usage["params"]["update"]["sessionUpdate"], "usage_update",
        "{usage}"
    );
    let again: Vec<_> = (again[..again.len() - 1].iter())
        .map(|message| entry(&message["params"]["update"]))
        .collect();
    assert_eq!(again, updates.iter().map(entry).collect::<Vec<_>>());
    let prompt = serde_json::json!([{"type": "text", "text": "and then"}]);
    let params = serde_json::json!({"sessionId": session, "prompt": prompt});
    let (ended, _) = request(&mut stdin, "session/prompt", params);
    assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
    let body = bodies.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(
        body.contains("what does a.txt say?") && body.contains("and then"),
        "{body}"
    );
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
fn mcp_config_gives_a_runs_servers_and_strict_mcp_config_only_those() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-mcp-config-{}", std::process::id())),
    );
    let config = scratch.0.join("config");
    std::fs::create_dir_all(config.join("scramjet")).unwrap();
    provide(&config, "127.0.0.1:9");
    let server = repository().join("tests/support/mcp_server.py");
    let entry = serde_json::json!({"command": "python3", "args": [server]});
    let settings = serde_json::json!({"mcpServers": {"saved": entry}});
    std::fs::write(config.join("scramjet/settings.json"), settings.to_string()).unwrap();
    let file = scratch.0.join("task.json");
    let given = serde_json::json!({"mcpServers": {"task": entry}});
    std::fs::write(&file, given.to_string()).unwrap();
    // The tools the run's first line lists, or what it says on stderr when it does not start.
    let run_with = |environment: &str, arguments: &[&str]| {
        let output = program(&binary())
            .args([
                "-p",
                "--no-session",
                "--retries",
                "0",
                "--output-format",
                "stream-json",
            ])
            .args(arguments)
            .arg("hi")
            .env("SCRAMJET_MCP_CONFIG", environment)
            .env("XDG_CONFIG_HOME", &config)
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .env("SCRAMJET_OFFLINE", "1")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stdout = String::from_utf8(output.stdout).unwrap();
        match stdout.lines().next() {
            Some(line) => {
                let init: serde_json::Value = serde_json::from_str(line).unwrap();
                let tools = init["tools"].as_array().unwrap().iter();
                Ok(tools
                    .map(|tool| tool.as_str().unwrap().to_owned())
                    .collect::<Vec<_>>())
            }
            None => Err(String::from_utf8(output.stderr).unwrap()),
        }
    };
    let run = |arguments: &[&str]| run_with("", arguments);
    let file = file.to_str().unwrap();
    // SCRAMJET_MCP_CONFIG adds files as PATH lists them; one missing warns and stops nothing.
    let listed = std::env::join_paths([file, "missing.json"]).unwrap();
    let listed = listed.to_str().unwrap();
    assert_eq!(
        run_with(listed, &["-nt"]).unwrap()[..2],
        ["mcp_search", "mcp_call"]
    );
    let login = program(&binary())
        .args(["mcp", "login", "other"])
        .env("SCRAMJET_MCP_CONFIG", listed)
        .env("XDG_CONFIG_HOME", &config)
        .env("XDG_STATE_HOME", scratch.0.join("state"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let error = String::from_utf8(login.stderr).unwrap();
    assert!(
        error.contains("SCRAMJET_MCP_CONFIG missing.json: "),
        "{error}"
    );
    assert!(
        error.contains(
            "no MCP server is named other; the settings and SCRAMJET_MCP_CONFIG list saved, task"
        ),
        "{error}"
    );
    // `-nt` leaves the MCP tools, as Claude Code's `--tools ""`.
    let tools = run(&["-nt"]).unwrap();
    assert_eq!(tools[..2], ["mcp_search", "mcp_call"], "{tools:?}");
    assert!(
        tools[2..].iter().all(|tool| tool.starts_with("mcp__")),
        "{tools:?}"
    );
    assert_eq!(
        run(&["-nt", "--strict-mcp-config"]).unwrap(),
        Vec::<String>::new()
    );
    let tools = run(&[
        "--tools",
        "read",
        "--strict-mcp-config",
        "--mcp-config",
        file,
    ])
    .unwrap();
    assert_eq!(tools[..3], ["read", "mcp_search", "mcp_call"], "{tools:?}");
    let error = run(&["--mcp-config", "missing.json"]).unwrap_err();
    assert!(error.contains("--mcp-config missing.json: "), "{error}");
    let error = run(&["--mcp-config", r#"{"servers": {}}"#]).unwrap_err();
    assert!(
        error.contains(r#"--mcp-config: needs "mcpServers""#),
        "{error}"
    );
}

#[test]
fn an_update_hint_says_how_the_program_is_updated_and_replaces_nothing() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-cli-update-hint-{}", std::process::id())),
    );
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let releases = format!("http://{}/releases", closed.local_addr().unwrap());
    drop(closed);
    let run = |arguments: &[&str]| {
        let output = program(&binary())
            .args(arguments)
            .env("SCRAMJET_UPDATE_HINT", " module load scramjet ")
            .env("SCRAMJET_RELEASES", &releases)
            .env("XDG_CONFIG_HOME", scratch.0.join("config"))
            .env("XDG_DATA_HOME", scratch.0.join("data"))
            .env("XDG_STATE_HOME", scratch.0.join("state"))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(output.status.success(), "{arguments:?}: {stderr}");
        String::from_utf8(output.stdout).unwrap()
    };
    let said = format!(
        "This scramjet ({}) is updated another way here: module load scramjet\n",
        env!("CARGO_PKG_VERSION")
    );
    for arguments in [
        &["update", "self"][..],
        &["update", "self", "--force"],
        &["update"],
    ] {
        assert!(run(arguments).ends_with(&said), "{arguments:?}");
    }
}

/// The helper that starts bubblewrap over a moved root where `/` is the initial ramfs, also run
/// through the session helper as the agent's commands are; on a disk's `/` it works the same.
#[cfg(target_os = "linux")]
#[test]
fn the_moved_root_helper_starts_bubblewrap_as_the_user_in_the_same_directory() {
    let binary = &binary();
    let directory = std::fs::canonicalize(std::env::temp_dir()).unwrap();
    let script = "id -u; pwd; touch /usr/scramjet-moved 2>/dev/null || echo refused";
    let bwrap = [
        "bwrap",
        "--unshare-all",
        "--die-with-parent",
        "--ro-bind",
        "/",
        "/",
    ];
    let mut sandboxed = bwrap.to_vec();
    sandboxed.extend(["--dev", "/dev", "--proc", "/proc", "--", "sh", "-c", script]);
    let uid = String::from_utf8(Command::new("id").arg("-u").output().unwrap().stdout).unwrap();
    let expected = format!("{uid}{}\nrefused\n", directory.display());
    let mut through_session = vec!["__setsid", binary.to_str().unwrap(), "__moved-root"];
    through_session.extend(&sandboxed);
    let direct = [&["__moved-root"][..], &sandboxed].concat();
    let plain = Command::new(sandboxed[0])
        .args(&sandboxed[1..])
        .current_dir(&directory)
        .stdin(Stdio::null())
        .output();
    if !plain.is_ok_and(|plain| plain.status.success()) {
        eprintln!("passed over without a bubblewrap that runs here");
        return;
    }
    for arguments in [direct, through_session] {
        let output = Command::new(binary)
            .args(&arguments)
            .current_dir(&directory)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            expected,
            "{stderr}"
        );
    }
}

/// A mount made outside after a command over a moved root starts (an automount) still reaches it,
/// as with bubblewrap alone: shown in a namespace of the test's own, made shared as a host's is.
#[cfg(target_os = "linux")]
#[test]
fn a_mount_made_later_reaches_bubblewrap_over_a_moved_root() {
    let base = std::env::temp_dir().join(format!("scramjet-propagation-{}", std::process::id()));
    std::fs::create_dir_all(base.join("later")).unwrap();
    let later = base.join("later");
    let script = "mount --make-rshared / && bwrap --dev-bind / / true || { echo skip; exit; }
         \"$0\" __moved-root bwrap --dev-bind / / --die-with-parent -- sh -c 'sleep 1; ls \"$1\"' sh \"$1\" &
         sleep 0.3
         mount -t tmpfs tmpfs \"$1\" && touch \"$1\"/made-later
         wait $!";
    let output = Command::new("unshare")
        .args(["-rm", "sh", "-c", script])
        .arg(binary())
        .arg(&later)
        .stdin(Stdio::null())
        .output();
    std::fs::remove_dir_all(&base).unwrap();
    let Ok(output) = output else { return };
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() && output.stdout.is_empty() || output.stdout == b"skip\n" {
        eprintln!("passed over without unshare or bubblewrap: {stderr}");
        return;
    }
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "made-later\n",
        "{stderr}"
    );
}
