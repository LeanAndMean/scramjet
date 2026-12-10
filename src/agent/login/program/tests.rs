use super::*;
use crate::agent::Providers;
use crate::agent::tests::ScratchDir;

fn scratch(name: &str) -> (ScratchDir, Logins) {
    let path = std::env::temp_dir().join(format!("scramjet-rs-{name}-{}", std::process::id()));
    let scratch = ScratchDir::new(path);
    std::fs::create_dir_all(&scratch.0).unwrap();
    let logins = Logins {
        auth: scratch.0.join("auth.json"),
        lists: scratch.0.join("logins"),
    };
    (scratch, logins)
}

fn script(scratch: &ScratchDir, name: &str, body: &str) {
    crate::agent::tests::script(&scratch.0.join(name), body);
}

fn program(scratch: &ScratchDir, name: &str) -> LoginProgram {
    let command = vec![format!("./{name}")];
    LoginProgram::new("acme".into(), "Acme".into(), command, scratch.0.clone())
}

#[test]
#[cfg_attr(windows, ignore = "runs `sh` scripts as programs")]
fn a_packages_program_logs_in_renews_the_token_and_lists_the_models() {
    let (scratch, logins) = scratch("login-program");
    let expires = (super::super::now_ms() + 600_000.0) as u64;
    let credential = format!(
        r#"{{"credential":{{"access":"first","refresh":"r1","expires":{expires},"epoch":"e1"}}}}"#
    );
    let provider =
        r#"{"baseUrl":"http://127.0.0.1:9/v1","api":"openai-responses","models":[{"id":"m1"}]}"#;
    script(
        &scratch,
        "login",
        &format!(
            r#"read -r request; echo "$request" >> requests.log
case "$request" in
*'"action":"login"'*) echo '{{"open":"https://sign-in.example/start?state=1"}}'
  echo; echo '{{"say":"Waiting for the browser sign-in.","later":true}}'; echo '{credential}' ;;
*'"action":"refresh"'*) echo '{{"credential":{{"access":"renewed","expires":99999999999999}}}}' ;;
*'"action":"models"'*) echo '{{"say":"Reading the models."}}'
  echo '{{"provider":{provider},"warning":"one source is stale"}}' ;;
esac"#
        ),
    );
    let file = scratch.0.join("models.json");
    let declared = r#"{"logins": {"acme": {"name": "Acme", "command": ["./login"]}}}"#;
    std::fs::write(&file, declared).unwrap();
    let providers = Providers::read(vec![file.clone()], Some(logins.clone()));
    assert_eq!(providers.problems(), [] as [String; 0]);
    let program = providers.login_programs()[0].clone();
    assert_eq!(program, self::program(&scratch, "login"));
    assert!(providers.models().is_empty());

    let mut heard = Vec::new();
    let cancel = AtomicBool::new(false);
    let warning = program.login(&logins, &cancel, |said| heard.push(said));
    assert_eq!(warning.unwrap().as_deref(), Some("one source is stale"));
    assert_eq!(
        heard,
        [
            Said::Open("https://sign-in.example/start?state=1".into()),
            Said::Say("Waiting for the browser sign-in.".into()),
            Said::Say("Reading the models.".into()),
        ]
    );
    let saved = super::super::saved(&logins.auth).unwrap();
    assert_eq!(
        saved["acme"],
        json!({"type": "oauth", "access": "first", "refresh": "r1", "expires": expires,
            "epoch": "e1"})
    );
    // Its models, offered with the login's token.
    let providers = Providers::read(vec![file.clone()], Some(logins.clone()));
    assert_eq!(providers.problems(), [] as [String; 0]);
    let model = providers.find("acme/m1").unwrap();
    let login = model.info.route.as_ref().unwrap().login.as_ref().unwrap();
    assert_eq!(login.program.as_ref(), Some(&program));
    assert!(model.info.route.as_ref().unwrap().headers.is_empty());

    // Expired, it is renewed by the program, what else the login keeps staying.
    let mut expired = saved["acme"].clone();
    expired["expires"] = json!(0);
    super::super::save(&logins.auth, "acme", expired).unwrap();
    let token = super::super::access(&logins.auth, "acme", Some(&program)).unwrap();
    assert_eq!(token, "renewed");
    let renewed = &super::super::saved(&logins.auth).unwrap()["acme"];
    assert_eq!(
        (&renewed["refresh"], &renewed["epoch"]),
        (&json!("r1"), &json!("e1"))
    );
    assert_eq!(
        program.relist(&logins).unwrap().as_deref(),
        Some("one source is stale")
    );

    let requests = std::fs::read_to_string(scratch.0.join("requests.log")).unwrap();
    let requests: Vec<Value> = (requests.lines())
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let given = |at: usize| requests[at]["credential"].clone();
    let actions: Vec<&str> = (requests.iter())
        .map(|request| request["action"].as_str().unwrap())
        .collect();
    assert_eq!(actions, ["login", "models", "refresh", "models"]);
    assert_eq!(
        requests[0],
        json!({"version": 1, "action": "login", "provider": "acme"})
    );
    // Given without the type auth.json adds.
    assert_eq!(given(1)["access"], "first");
    assert_eq!(
        given(2),
        json!({"access": "first", "refresh": "r1", "expires": 0, "epoch": "e1"})
    );
    assert_eq!(given(3)["access"], "renewed");

    // Logged out, its models go.
    assert!(super::super::logout(&logins, "acme").unwrap());
    let providers = Providers::read(vec![file], Some(logins.clone()));
    assert!(providers.models().is_empty());
    assert!(!logins.listed("acme").exists());
}

#[test]
#[cfg_attr(windows, ignore = "runs `sh` scripts as programs")]
fn what_goes_wrong_in_a_login_program_is_said_and_escape_stops_it() {
    let (scratch, logins) = scratch("login-program-failures");
    let cancel = AtomicBool::new(false);
    let run = |name: &str| {
        program(&scratch, name).run("refresh", None, Some(LIMIT), &cancel, &mut |_| {})
    };
    script(
        &scratch,
        "busy",
        r#"read -r r; echo '{"error":"the gateway is busy","transient":true}'"#,
    );
    let failed = run("busy").unwrap_err();
    assert_eq!(
        (failed.message.as_str(), failed.transient),
        ("the gateway is busy", true)
    );
    let renewal = program(&scratch, "busy")
        .refresh(&json!({"access": "a"}))
        .unwrap_err();
    assert_eq!(
        renewal.message,
        "the gateway is busy (renewing the Acme login; /login if it goes on)"
    );
    assert!(renewal.transient);
    for (name, body, said) in [
        (
            "fails",
            "echo 'cannot reach the server' >&2; exit 3",
            "./fails failed (exit status: 3): cannot reach the server",
        ),
        (
            "quiet",
            "read -r r; echo '{\"later\": 1}'",
            "./quiet ended without an answer",
        ),
        (
            "garbled",
            "echo hello",
            "./garbled: a line of its output is not JSON: expected value at line 1 column 1",
        ),
        (
            "listed",
            "echo '[1]'",
            "./listed: a line of its output is not a JSON object",
        ),
        (
            "refused",
            r#"echo '{"error":{"code":401}}'"#,
            r#"{"code":401}"#,
        ),
    ] {
        script(&scratch, name, body);
        let failed = run(name).unwrap_err();
        assert_eq!(
            (failed.message.as_str(), failed.transient),
            (said, false),
            "{name}"
        );
    }
    let failed = run("absent").unwrap_err();
    assert_eq!(
        failed.message,
        format!(
            "cannot run ./absent: there is no {}",
            scratch.0.join("absent").display()
        )
    );
    script(
        &scratch,
        "tokenless",
        r#"echo '{"credential":{"access":"","expires":1}}'"#,
    );
    let failed = program(&scratch, "tokenless").login(&logins, &cancel, |_| {});
    assert_eq!(
        failed.unwrap_err(),
        "./tokenless's credential lacks its access token or when it expires"
    );
    assert!(super::super::saved(&logins.auth).unwrap().is_empty());
    // A credential is taken even when the program goes on after it, which is stopped.
    script(
        &scratch,
        "lingers",
        r#"echo '{"credential":{"access":"a","expires":1}}'; echo $$ > lingers.pid; sleep 30"#,
    );
    let started = Instant::now();
    let answer = run("lingers").unwrap();
    assert_eq!(answer["credential"]["access"], "a");
    assert!(started.elapsed() < ENDING + Duration::from_secs(2));
    let gone = |name: &str| {
        let pid = std::fs::read_to_string(scratch.0.join(name)).unwrap();
        let process = PathBuf::from(format!("/proc/{}", pid.trim()));
        let until = Instant::now() + Duration::from_secs(2);
        while process.exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        !process.exists()
    };
    assert!(gone("lingers.pid"));
    // Escape while it waits for the browser ends it and what it started.
    script(
        &scratch,
        "waits",
        r#"read -r r; sleep 30 & echo $! > waits.pid; echo '{"open":"https://x.example"}'; wait"#,
    );
    let stopping = AtomicBool::new(false);
    let started = Instant::now();
    let failed = program(&scratch, "waits").login(&logins, &stopping, |said| {
        assert_eq!(said, Said::Open("https://x.example".into()));
        stopping.store(true, Ordering::Relaxed);
    });
    assert_eq!(failed.unwrap_err(), CANCELLED);
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(gone("waits.pid"));
}
