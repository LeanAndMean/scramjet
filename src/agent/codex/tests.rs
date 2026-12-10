use super::*;
use crate::agent::tests::{ScratchDir, serve_json, serve_json_status};

/// An access token naming the ChatGPT account `account`, as OpenAI's do.
fn token(account: &str) -> String {
    let claims = json!({CLAIM: {"chatgpt_account_id": account}, "exp": 1, "sub": "s?>"});
    let header = base64url(br#"{"alg":"RS256"}"#);
    format!("{header}.{}.c2ln", base64url(claims.to_string().as_bytes()))
}

fn listed() -> Value {
    let levels = |levels: &[&str]| -> Vec<Value> {
        (levels.iter())
            .map(|effort| json!({"effort": effort, "description": "…"}))
            .collect()
    };
    json!([
        {"slug": "gpt-6.1-sol", "display_name": "GPT-6.1-Sol", "visibility": "list",
         "context_window": 500000, "max_context_window": 872000,
         "supported_reasoning_levels": levels(&["low", "medium", "high", "xhigh", "max", "ultra"]),
         "input_modalities": ["text", "image"], "priority": 1,
         "model_messages": {"persistent_instructions": "## Overview"}},
        {"slug": "codex-auto-review", "visibility": "hide", "context_window": 272000,
         "supported_reasoning_levels": levels(&["low"])},
        {"slug": "plain", "display_name": "Plain", "visibility": "list",
         "context_window": 128000, "supported_reasoning_levels": [],
         "input_modalities": ["text"]},
        {"slug": "bare"},
    ])
}

/// OpenAI, npm and ChatGPT on a closed port: a test that should send nothing reaches none.
pub(super) fn closed() -> Urls {
    Urls {
        issuer: "http://127.0.0.1:1".to_owned(),
        authorize: "http://127.0.0.1:1/oauth/authorize".to_owned(),
        token: "http://127.0.0.1:1/oauth/token".to_owned(),
        api: "http://127.0.0.1:1/backend-api".to_owned(),
        release: "http://127.0.0.1:1/codex".to_owned(),
    }
}

fn scratch(name: &str) -> ScratchDir {
    ScratchDir::new(
        std::env::temp_dir().join(format!("scramjet-codex-{name}-{}", std::process::id())),
    )
}

#[test]
fn pkce_and_tokens_use_base64url_as_rfc_7636_shows() {
    let octets = [
        116, 24, 223, 180, 151, 153, 224, 37, 79, 250, 96, 125, 216, 173, 187, 186, 22, 212, 37,
        77, 105, 214, 191, 240, 91, 88, 5, 88, 83, 132, 141, 121,
    ];
    let verifier = base64url(&octets);
    assert_eq!(verifier, "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");
    let challenge = base64url(&Sha256::digest(verifier.as_bytes()));
    assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    assert_eq!(decode_base64(&verifier).unwrap(), octets);
    for length in 0..7 {
        let bytes: Vec<u8> = (0..length).map(|n| 250 - n as u8).collect();
        assert_eq!(decode_base64(&base64url(&bytes)).unwrap(), bytes);
    }
    assert_eq!(
        decode_base64("a+b/").unwrap(),
        decode_base64("a-b_").unwrap()
    );
    assert_eq!(decode_base64("abcde"), None);
    assert_eq!(decode_base64("ab$d"), None);
    // The account is the token's claim; anything else names none.
    assert_eq!(account_id(&token("acc-1")).as_deref(), Some("acc-1"));
    assert_eq!(account_id(&token("")), None);
    assert_eq!(account_id("a.b"), None);
    assert_eq!(account_id("x.!!!.z"), None);
}

#[test]
fn a_browser_login_takes_the_browsers_answer_then_saves_the_tokens_and_the_models() {
    let access = token("acc-1");
    let served = access.clone();
    let (base, server) = serve_json(3, move |head, _| {
        let path = head.split(' ').nth(1).unwrap_or_default();
        match path {
            "/oauth/token" => json!({"access_token": served, "refresh_token": "rt-1",
                "id_token": "id", "expires_in": 864000}),
            "/%40openai%2Fcodex/latest" => {
                json!({"name": "@openai/codex", "version": "0.170.0"})
            }
            "/backend-api/codex/models?client_version=0.170.0" => json!({"models": listed()}),
            _ => json!({}),
        }
    });
    let urls = Urls {
        issuer: "https://auth.example".to_owned(),
        authorize: "https://auth.example/oauth/authorize".to_owned(),
        token: format!("{base}/oauth/token"),
        api: format!("{base}/backend-api"),
        release: format!("{base}/%40openai%2Fcodex/latest"),
    };
    let browser = BrowserLogin::start_at(urls, "127.0.0.1:0").unwrap();
    assert!(browser.listening());
    let (page, query) = browser.url.split_once('?').unwrap();
    assert_eq!(page, "https://auth.example/oauth/authorize");
    let asked = |name| query_value(query, name).unwrap();
    assert_eq!(asked("client_id"), CLIENT_ID);
    assert_eq!(asked("redirect_uri"), REDIRECT_URI);
    assert!(
        query.contains("&scope=openid+profile+email+offline_access&"),
        "{query}"
    );
    assert_eq!(asked("code_challenge_method"), "S256");
    let challenge = base64url(&Sha256::digest(browser.verifier.as_bytes()));
    assert_eq!(asked("code_challenge"), challenge);
    assert_eq!(asked("state"), browser.callback.state);
    assert_eq!(asked("state").len(), 32);
    assert_eq!(asked("originator"), "scramjet");
    assert_eq!(asked("codex_cli_simplified_flow"), "true");
    let callback = browser
        .callback
        .listener
        .as_ref()
        .unwrap()
        .local_addr()
        .unwrap();
    let (state, verifier) = (browser.callback.state.clone(), browser.verifier.clone());
    // The browser asks for another page, brings another login's answer, then this one's.
    let browsing = std::thread::spawn(move || {
        let get = |target: &str| {
            let mut connection = TcpStream::connect(callback).unwrap();
            write!(
                connection,
                "GET {target} HTTP/1.1\r\nHost: localhost:1455\r\n\r\n"
            )
            .unwrap();
            let mut page = String::new();
            connection.read_to_string(&mut page).unwrap();
            page
        };
        [
            get("/favicon.ico"),
            get("/auth/callback?code=c-0&state=other"),
            get(&format!("/auth/callback?state={state}")),
            get(&format!(
                "/auth/callback?code=c%2B1&state={state}&scope=openid"
            )),
        ]
    });
    let scratch = scratch("login");
    let logins = login::Logins {
        auth: scratch.0.join("config/auth.json"),
        lists: scratch.0.join("state/logins"),
    };
    let (_paste, pasted) = mpsc::channel();
    let answered = AtomicBool::new(false);
    let cancel = AtomicBool::new(false);
    let warned = browser
        .finish(&pasted, &answered, &logins, &cancel)
        .unwrap();
    assert_eq!(warned, None);
    assert!(answered.load(Ordering::Relaxed));
    let pages = browsing.join().unwrap();
    let said = |page: &str| {
        (
            page.lines().next().unwrap().to_owned(),
            page.contains("You can close"),
        )
    };
    assert_eq!(
        said(&pages[0]),
        ("HTTP/1.1 404 Not Found".to_owned(), false)
    );
    assert!(pages[1].starts_with("HTTP/1.1 400") && pages[1].contains("State mismatch."));
    assert!(
        pages[2].contains("Missing authorization code."),
        "{}",
        pages[2]
    );
    assert_eq!(said(&pages[3]), ("HTTP/1.1 200 OK".to_owned(), true));
    let requests = server.join().unwrap();
    let lines: Vec<&str> = (requests.iter())
        .map(|(head, _)| head.lines().next().unwrap())
        .collect();
    // The list is asked for as Codex's current release asks for it.
    assert_eq!(
        lines,
        [
            "POST /oauth/token HTTP/1.1",
            "GET /%40openai%2Fcodex/latest HTTP/1.1",
            "GET /backend-api/codex/models?client_version=0.170.0 HTTP/1.1"
        ]
    );
    let redirect = "http%3A%2F%2Flocalhost%3A1455%2Fauth%2Fcallback";
    assert_eq!(
        requests[0].1,
        format!(
            "grant_type=authorization_code&client_id={CLIENT_ID}&code=c%2B1&code_verifier={verifier}&redirect_uri={redirect}"
        )
    );
    assert!(!requests[1].0.to_lowercase().contains("authorization"));
    let head = &requests[2].0;
    for header in [
        format!("authorization: Bearer {access}\r\n"),
        "chatgpt-account-id: acc-1\r\n".to_owned(),
        "originator: codex_cli_rs\r\n".to_owned(),
        "user-agent: codex_cli_rs/0.170.0 (".to_owned(),
    ] {
        assert!(head.contains(&header), "{header} in {head}");
    }
    let saved = login::saved(&logins.auth).unwrap();
    let credential = &saved[PROVIDER];
    assert_eq!(credential["type"], "oauth");
    assert_eq!(
        (
            credential["access"].as_str(),
            credential["refresh"].as_str()
        ),
        (Some(access.as_str()), Some("rt-1"))
    );
    assert_eq!(credential["accountId"], "acc-1");
    let expires = credential["expires"].as_f64().unwrap() - login::now_ms();
    assert!(
        (863_990_000.0..=864_000_000.0).contains(&expires),
        "{expires}"
    );
    // The list keeps what is used of each model, not its instructions.
    let text = std::fs::read_to_string(logins.listed(PROVIDER)).unwrap();
    let list: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(list["models"].as_array().unwrap().len(), 4);
    assert_eq!(list["release"], "0.170.0");
    assert!(list["models"][0].get("model_messages").is_none());
    assert!(list["models"][0].get("priority").is_none());
    assert_eq!(list["models"][0]["max_context_window"], 872000);
}

#[test]
fn a_device_login_waits_for_the_code_then_saves_the_tokens_and_the_models() {
    let access = token("acc-2");
    let served = access.clone();
    let mut polled = 0;
    let (base, server) = serve_json_status(6, move |head, _| {
        let path = head.split(' ').nth(1).unwrap_or_default();
        match path {
            "/api/accounts/deviceauth/usercode" => (
                200,
                json!({"device_auth_id": "da-1", "user_code": "ABCD-1234", "interval": "1"}),
            ),
            "/api/accounts/deviceauth/token" => {
                polled += 1;
                match polled {
                    1 => (403, json!({"error": "pending"})),
                    _ => (
                        200,
                        json!({"authorization_code": "ac-1",
                        "code_challenge": "ch", "code_verifier": "cv-1"}),
                    ),
                }
            }
            "/oauth/token" => (
                200,
                json!({"access_token": served, "refresh_token": "rt-2",
                "id_token": "id", "expires_in": 864000}),
            ),
            "/%40openai%2Fcodex/latest" => (200, json!({"version": "0.170.0"})),
            "/backend-api/codex/models?client_version=0.170.0" => {
                (200, json!({"models": listed()}))
            }
            _ => (404, json!({})),
        }
    });
    let urls = Urls {
        issuer: base.clone(),
        authorize: format!("{base}/oauth/authorize"),
        token: format!("{base}/oauth/token"),
        api: format!("{base}/backend-api"),
        release: format!("{base}/%40openai%2Fcodex/latest"),
    };
    let device = DeviceLogin::start_at(urls).unwrap();
    assert_eq!(device.url, format!("{base}/codex/device"));
    assert_eq!(device.code, "ABCD-1234");
    let scratch = scratch("device");
    let logins = login::Logins {
        auth: scratch.0.join("config/auth.json"),
        lists: scratch.0.join("state/logins"),
    };
    let warned = device.finish(&logins, &AtomicBool::new(false)).unwrap();
    assert_eq!(warned, None);
    let requests = server.join().unwrap();
    let lines: Vec<&str> = (requests.iter())
        .map(|(head, _)| head.lines().next().unwrap())
        .collect();
    assert_eq!(
        lines,
        [
            "POST /api/accounts/deviceauth/usercode HTTP/1.1",
            "POST /api/accounts/deviceauth/token HTTP/1.1",
            "POST /api/accounts/deviceauth/token HTTP/1.1",
            "POST /oauth/token HTTP/1.1",
            "GET /%40openai%2Fcodex/latest HTTP/1.1",
            "GET /backend-api/codex/models?client_version=0.170.0 HTTP/1.1"
        ]
    );
    let body = |index: usize| serde_json::from_str::<Value>(&requests[index].1).unwrap();
    assert_eq!(body(0), json!({"client_id": CLIENT_ID}));
    assert_eq!(
        body(2),
        json!({"device_auth_id": "da-1", "user_code": "ABCD-1234"})
    );
    let redirect = encode(&format!("{base}/deviceauth/callback"));
    assert_eq!(
        requests[3].1,
        format!(
            "grant_type=authorization_code&client_id={CLIENT_ID}&code=ac-1&code_verifier=cv-1&redirect_uri={redirect}"
        )
    );
    let saved = login::saved(&logins.auth).unwrap();
    assert_eq!(saved[PROVIDER]["access"].as_str(), Some(access.as_str()));
    assert_eq!(saved[PROVIDER]["accountId"], "acc-2");
    assert!(logins.listed(PROVIDER).exists());
}

#[test]
fn a_device_login_says_why_it_cannot_start_and_stops_when_cancelled() {
    let mut polled = 0;
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    let stop = cancel.clone();
    // Cancelled once the token is asked for, so the third request always comes.
    let (base, server) = serve_json_status(3, move |head, _| {
        match head.split(' ').nth(1).unwrap_or_default() {
            "/api/accounts/deviceauth/usercode" => {
                polled += 1;
                match polled {
                    1 => (404, json!({})),
                    _ => (200, json!({"device_auth_id": "da-1", "user_code": "C"})),
                }
            }
            _ => {
                stop.store(true, Ordering::Relaxed);
                (403, json!({}))
            }
        }
    });
    let urls = Urls {
        issuer: base.clone(),
        ..closed()
    };
    let refused = DeviceLogin::start_at(urls.clone()).err().unwrap();
    assert!(refused.contains("no device code sign-in"), "{refused}");
    let device = DeviceLogin::start_at(urls).unwrap();
    assert_eq!(device.interval, Duration::from_secs(5));
    let scratch = scratch("device-cancel");
    let logins = login::Logins {
        auth: scratch.0.join("config/auth.json"),
        lists: scratch.0.join("state/logins"),
    };
    let stopped = device.finish(&logins, &cancel).err().unwrap();
    assert_eq!(stopped, login::CANCELLED);
    assert_eq!(server.join().unwrap().len(), 3);
    assert!(!logins.auth.exists());
}

#[test]
fn a_pasted_address_or_code_is_the_answer_unless_it_is_another_logins() {
    let browser = BrowserLogin::start_at(closed(), "127.0.0.1:0").unwrap();
    let state = browser.callback.state.clone();
    let address =
        format!("http://localhost:1455/auth/callback?code=ac_1%2F2&scope=x&state={state}");
    for (text, code) in [
        (address.as_str(), "ac_1/2"),
        (&format!(" code=ab&state={state} "), "ab"),
        (&format!("?code=ab&state={state}"), "ab"),
        (
            &format!("localhost:1455/auth/callback?code=ab&state={state}"),
            "ab",
        ),
        (&format!("ab#{state}"), "ab"),
        ("just-the-code", "just-the-code"),
        ("http://localhost:1455/auth/callback?code=c#fragment", "c"),
    ] {
        assert_eq!(browser.callback.pasted(text).unwrap(), code, "{text}");
    }
    for text in [
        "",
        "  ",
        "http://localhost:1455/auth/callback?state=x&code=c",
        "ab#other",
    ] {
        assert!(browser.callback.pasted(text).is_err(), "{text}");
    }
    // Another login's answer ends the login before anything is sent.
    let (paste, pasted) = mpsc::channel();
    paste.send("code=c&state=other".to_owned()).unwrap();
    let answered = AtomicBool::new(false);
    let nowhere = login::Logins {
        auth: "/nonexistent/auth.json".into(),
        lists: "/nonexistent".into(),
    };
    let finished = browser.finish(&pasted, &answered, &nowhere, &AtomicBool::new(false));
    assert_eq!(
        finished.unwrap_err(),
        "the pasted address is another login's (its state differs)"
    );
    assert!(!answered.load(Ordering::Relaxed));
    // Cancelled, it stops waiting.
    let browser = BrowserLogin::start_at(closed(), "127.0.0.1:0").unwrap();
    let (_paste, pasted) = mpsc::channel();
    let finished = browser.finish(&pasted, &answered, &nowhere, &AtomicBool::new(true));
    assert_eq!(finished.unwrap_err(), login::CANCELLED);
    // With the port taken, as by another login, the answer is to be pasted.
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = taken.local_addr().unwrap().to_string();
    assert!(
        !BrowserLogin::start_at(closed(), &address)
            .unwrap()
            .listening()
    );
}

#[test]
fn a_list_that_fails_keeps_the_login_and_says_so() {
    let served = token("acc-1");
    let (base, server) = serve_json(3, move |head, _| match head.split(' ').nth(1) {
        Some("/oauth/token") => {
            json!({"access_token": served, "refresh_token": "rt", "expires_in": 60})
        }
        Some("/codex") => json!({"version": "0.170.0"}),
        _ => json!({"detail": "not here"}),
    });
    let urls = Urls {
        issuer: String::new(),
        authorize: String::new(),
        token: format!("{base}/oauth/token"),
        api: base.clone(),
        release: format!("{base}/codex"),
    };
    let browser = BrowserLogin::start_at(urls, "127.0.0.1:0").unwrap();
    let (paste, pasted) = mpsc::channel();
    paste.send(format!("c#{}", browser.callback.state)).unwrap();
    let scratch = scratch("unlisted");
    let logins = login::Logins {
        auth: scratch.0.join("auth.json"),
        lists: scratch.0.join("logins"),
    };
    let answered = AtomicBool::new(false);
    let finished = browser.finish(&pasted, &answered, &logins, &AtomicBool::new(false));
    assert_eq!(
        finished.unwrap_err(),
        "logged in, but ChatGPT's model list has no models field"
    );
    assert_eq!(login::logged_in(&logins.auth).unwrap(), [PROVIDER]);
    assert!(!logins.listed(PROVIDER).exists());
    server.join().unwrap();
    // Cancelled once the tokens are saved, the login is kept, and says so.
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    let (served, cancelling) = (token("acc-2"), cancel.clone());
    let (base, _server) = serve_json(2, move |head, _| match head.split(' ').nth(1) {
        Some("/oauth/token") => {
            json!({"access_token": served, "refresh_token": "rt", "expires_in": 60})
        }
        _ => {
            cancelling.store(true, Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(300));
            json!({})
        }
    });
    let urls = Urls {
        issuer: String::new(),
        authorize: String::new(),
        token: format!("{base}/oauth/token"),
        api: base.clone(),
        release: format!("{base}/codex"),
    };
    let browser = BrowserLogin::start_at(urls, "127.0.0.1:0").unwrap();
    let (paste, pasted) = mpsc::channel();
    paste.send(format!("c#{}", browser.callback.state)).unwrap();
    std::fs::remove_file(&logins.auth).unwrap();
    let finished = browser.finish(&pasted, &answered, &logins, &cancel);
    assert_eq!(
        finished.unwrap_err(),
        "logged in, but the model list was cancelled: /login again for it"
    );
    assert_eq!(login::logged_in(&logins.auth).unwrap(), [PROVIDER]);
    // npm's record must name a release, which goes into the list's request.
    let (base, server) = serve_json(1, |_, _| json!({"version": "1.2.3&x=y"}));
    let named = codex_release(&format!("{base}/codex"), &AtomicBool::new(false));
    assert_eq!(
        named.unwrap_err(),
        r#"npm names no release of Codex: "1.2.3&x=y""#
    );
    server.join().unwrap();
}

#[test]
fn without_npm_the_list_is_asked_for_as_the_release_known_last() {
    let served = token("acc-1");
    let (base, server) = serve_json(5, move |head, _| match head.split(' ').nth(1) {
        Some("/oauth/token") => {
            json!({"access_token": served, "refresh_token": "rt", "expires_in": 60})
        }
        Some("/codex/models?client_version=0.165.0") => json!({"models": listed()}),
        _ => json!({"error": "Not found"}),
    });
    let urls = Urls {
        issuer: String::new(),
        authorize: String::new(),
        token: format!("{base}/oauth/token"),
        api: base.clone(),
        release: format!("{base}/%40openai%2Fcodex/latest"),
    };
    let scratch = scratch("known-release");
    let logins = login::Logins {
        auth: scratch.0.join("auth.json"),
        lists: scratch.0.join("logins"),
    };
    let log_in = || {
        let browser = BrowserLogin::start_at(urls.clone(), "127.0.0.1:0").unwrap();
        let (paste, pasted) = mpsc::channel();
        paste.send(format!("c#{}", browser.callback.state)).unwrap();
        let answered = AtomicBool::new(false);
        browser.finish(&pasted, &answered, &logins, &AtomicBool::new(false))
    };
    // None known yet: the login is kept, without models.
    assert_eq!(
        log_in().unwrap_err(),
        r#"logged in, but npm names no release of Codex: """#
    );
    assert_eq!(login::logged_in(&logins.auth).unwrap(), [PROVIDER]);
    let known = json!({"fetched": 0, "release": "0.165.0", "models": []});
    login::save_list(&logins.listed(PROVIDER), &known).unwrap();
    assert_eq!(
        log_in().unwrap().unwrap(),
        r#"npm names no release of Codex: ""; ChatGPT's models are those it lists for Codex 0.165.0, the release known last"#
    );
    let list = std::fs::read_to_string(logins.listed(PROVIDER)).unwrap();
    let list: Value = serde_json::from_str(&list).unwrap();
    let models = list["models"].as_array().unwrap().len();
    assert_eq!((list["release"].as_str(), models), (Some("0.165.0"), 4));
    server.join().unwrap();
}

#[test]
fn a_saved_login_reads_its_models_again_as_codexs_current_release() {
    let scratch = scratch("relist");
    let logins = login::Logins {
        auth: scratch.0.join("auth.json"),
        lists: scratch.0.join("logins"),
    };
    let credential = json!({"type": "oauth", "access": token("acc-1"), "refresh": "rt",
        "expires": login::now_ms() + 60_000.0, "accountId": "acc-1"});
    login::save(&logins.auth, PROVIDER, credential).unwrap();
    let before = json!({"fetched": 0, "release": "0.165.0", "models": []});
    login::save_list(&logins.listed(PROVIDER), &before).unwrap();
    let read = || {
        let text = std::fs::read_to_string(logins.listed(PROVIDER)).unwrap();
        serde_json::from_str::<Value>(&text).unwrap()
    };
    // Neither npm nor ChatGPT answering, the list stays as it was.
    assert!(relist_at(&logins, &closed()).is_err());
    assert_eq!(read(), before);
    let (base, server) = serve_json(2, |head, _| match head.split(' ').nth(1) {
        Some("/codex/latest") => json!({"version": "0.171.0"}),
        Some("/codex/models?client_version=0.171.0") => json!({"models": listed()}),
        _ => json!({}),
    });
    let urls = Urls {
        api: base.clone(),
        release: format!("{base}/codex/latest"),
        ..closed()
    };
    assert_eq!(relist_at(&logins, &urls), Ok(None));
    let requests = server.join().unwrap();
    assert!(requests[1].0.contains("chatgpt-account-id: acc-1\r\n"));
    let list = read();
    let models = list["models"].as_array().unwrap().len();
    assert_eq!((list["release"].as_str(), models), (Some("0.171.0"), 4));
    assert!(list["fetched"].as_f64().unwrap() > 0.0);
}

#[test]
fn a_refusal_echoing_the_refresh_token_shows_it_redacted() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/oauth/token", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (mut connection, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut chunk = [0; 4096];
        while !String::from_utf8_lossy(&request).contains("client_id=") {
            let read = connection.read(&mut chunk).unwrap();
            request.extend_from_slice(&chunk[..read]);
        }
        let said = r#"{"error": "invalid refresh_token: rt_secret/0123456789"}"#;
        let response = format!(
            "HTTP/1.1 400 Bad Request\r\ncontent-length: {}\r\n\r\n{said}",
            said.len()
        );
        connection.write_all(response.as_bytes()).unwrap();
        String::from_utf8(request).unwrap()
    });
    let failed = refresh_at(&url, &json!({"refresh": "rt_secret/0123456789"})).unwrap_err();
    assert_eq!(
        failed.message,
        "OpenAI's token endpoint answered HTTP 400: {\"error\": \"invalid refresh_token: \
             [redacted]\"} (renewing the ChatGPT token; /login if it goes on)"
    );
    assert!(
        server
            .join()
            .unwrap()
            .contains("refresh_token=rt_secret%2F0123456789")
    );
}

#[test]
fn a_token_is_renewed_with_the_refresh_token_which_changes() {
    let access = token("acc-2");
    let served = access.clone();
    let (base, server) = serve_json(2, move |_, body| match body.contains("rt-1") {
        true => json!({"access_token": served, "refresh_token": "rt-2", "expires_in": 3600}),
        false => json!({"error": "invalid_grant"}),
    });
    let url = format!("{base}/oauth/token");
    let credential = json!({"type": "oauth", "access": "old", "refresh": "rt-1", "expires": 0});
    let renewed = refresh_at(&url, &credential).unwrap();
    assert_eq!(renewed["access"], access);
    assert_eq!(
        (renewed["refresh"].as_str(), renewed["accountId"].as_str()),
        (Some("rt-2"), Some("acc-2"))
    );
    let failed = refresh_at(&url, &json!({"refresh": "rt-0"})).unwrap_err();
    assert_eq!(
        (failed.message.as_str(), failed.transient),
        (
            "OpenAI's token answer lacks a token or its expiry (renewing the ChatGPT token; /login if it goes on)",
            false
        )
    );
    let requests = server.join().unwrap();
    assert_eq!(
        requests[0].1,
        format!("grant_type=refresh_token&refresh_token=rt-1&client_id={CLIENT_ID}")
    );
    // OpenAI out of reach, it may answer later.
    let failed = refresh(&credential).unwrap_err();
    assert!(failed.transient, "{failed:?}");
    assert!(
        failed
            .message
            .ends_with(" (renewing the ChatGPT token; /login if it goes on)")
    );
    let failed = refresh(&json!({"type": "oauth"})).unwrap_err();
    assert!(failed.message.contains("/login again") && !failed.transient);
}

#[test]
fn the_models_listed_become_a_provider_on_codexs_backend() {
    let entry = entry(&json!({"models": listed()}));
    let levels = super::super::providers::level_map(&["low", "medium", "high", "xhigh", "max"]);
    assert_eq!(
        entry["models"],
        json!([
            {"id": "gpt-6.1-sol", "name": "GPT-6.1-Sol", "reasoning": true,
             "input": ["text", "image"], "contextWindow": 872000, "thinkingLevelMap": levels},
            {"id": "plain", "name": "Plain", "reasoning": false, "input": ["text"],
             "contextWindow": 128000},
            {"id": "bare", "reasoning": false, "input": ["text", "image"]},
        ])
    );
    let providers = super::super::Providers::given(json!({"providers": {PROVIDER: entry}}));
    let model = providers.find("openai-codex/gpt-6.1-sol").unwrap();
    assert_eq!(model.info.protocol, client::Protocol::Codex);
    assert_eq!(
        model.info.levels.as_deref().unwrap(),
        ["low", "medium", "high", "xhigh", "max"]
    );
    assert_eq!((model.info.window, model.info.images), (Some(872000), true));
    let route = model.info.route.as_ref().unwrap();
    assert_eq!(
        (route.authority.as_str(), route.path.as_str(), route.tls),
        ("chatgpt.com", "/backend-api", true)
    );
    for (name, value) in [
        ("originator", "scramjet"),
        ("openai-beta", "responses=experimental"),
    ] {
        assert!(
            route.headers.contains(&(name.into(), value.into())),
            "{name}"
        );
    }
    assert_eq!(path(&route.path), "/backend-api/codex/responses");
    assert_eq!(path("/x/codex/"), "/x/codex/responses");
    assert_eq!(path("/x/codex/responses"), "/x/codex/responses");
}

#[test]
fn a_usage_limit_says_the_plan_and_when_it_lifts() {
    let resets = (login::now_ms() / 1000.0) + 42.0 * 60.0;
    let answer = json!({"error": {"code": "usage_limit_reached", "message": "The usage limit has been reached",
        "plan_type": "PLUS", "resets_at": resets}});
    assert_eq!(
        usage_limit(&answer.to_string()).unwrap(),
        "You have hit your ChatGPT usage limit (plus plan). Try again in ~42 min."
    );
    let answer = json!({"error": {"type": "usage_not_included"}});
    assert_eq!(
        usage_limit(&answer.to_string()).unwrap(),
        "You have hit your ChatGPT usage limit."
    );
    let other = json!({"error": {"code": "rate_limit_exceeded", "message": "slow down"}});
    assert_eq!(usage_limit(&other.to_string()), None);
    assert_eq!(usage_limit("Too Many Requests"), None);
}

#[test]
fn a_request_names_its_account_and_session_and_asks_for_no_output_limit() {
    let request = json!({"model": "m", "prompt_cache_key": "s-1", "max_output_tokens": 9,
        "reasoning": {"effort": "low"}});
    let headers = request_headers(&token("acc-3"), &request).unwrap();
    let expected = [
        ("chatgpt-account-id", "acc-3"),
        ("session_id", "s-1"),
        ("x-client-request-id", "s-1"),
    ];
    assert_eq!(
        headers,
        expected.map(|(name, value)| (name, value.to_owned()))
    );
    assert!(
        request_headers("not-a-token", &request)
            .unwrap_err()
            .contains("/login again")
    );
    let body = body(&request);
    assert!(body.get("max_output_tokens").is_none());
    assert_eq!(body["text"], json!({"verbosity": "low"}));
    assert_eq!(body["reasoning"], request["reasoning"]);
}
