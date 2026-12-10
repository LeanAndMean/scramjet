use super::super::tests::{Remote, scratch};
use super::super::{Server, Servers, State};
use super::*;
use serde_json::json;
use std::io::{Read, Write};
use std::time::Duration;

/// What a browser gets for `url` (`http://` only): its status line and `Location`.
fn browse(url: &str) -> (String, Option<String>) {
    let rest = url.strip_prefix("http://").expect("an http:// address");
    let (authority, target) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let authority = authority.replace("localhost", "127.0.0.1");
    let mut stream = std::net::TcpStream::connect(&authority).unwrap();
    let request = format!("GET {target} HTTP/1.0\r\nHost: {authority}\r\n\r\n");
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let status = answer.lines().next().unwrap_or_default().to_owned();
    let location = (answer.lines())
        .find_map(|line| line.strip_prefix("Location: "))
        .map(str::to_owned);
    (status, location)
}

fn post(port: u16, path: &str) {
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let request = format!("POST {path} HTTP/1.0\r\nContent-Length: 0\r\n\r\n");
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.0 200"), "{answer}");
}

fn query(url: &str, name: &str) -> Option<String> {
    codex::query_value(url.split_once('?')?.1, name)
}

fn started(server: &Server, root: &Path, auth: &Path) -> Servers {
    let servers = Servers::start_signed(
        std::slice::from_ref(server),
        root,
        Duration::from_secs(10),
        Some(auth.to_owned()),
    );
    servers.settle(&AtomicBool::new(false));
    servers
}

fn echo(servers: &Servers, text: &str) -> Result<String, String> {
    let arguments = json!({"server": "docs", "tool": "echo", "arguments": {"text": text}});
    let output = servers.call(&arguments, &AtomicBool::new(false))?;
    Ok(output.text)
}

/// Signs in to `server`, the browser coming back by itself, or its last address pasted.
fn sign_in(server: &Server, auth: &Path, paste: bool) -> Result<(), String> {
    let signing = SignIn::start(server, None, &AtomicBool::new(false))?;
    assert!(signing.listening());
    let (status, location) = browse(&signing.url);
    assert!(status.contains("302"), "{status}");
    let location = location.unwrap();
    let (sender, pasted) = mpsc::channel();
    let browser = (!paste).then(|| {
        let location = location.clone();
        std::thread::spawn(move || browse(&location).0)
    });
    if paste {
        sender.send(format!("  {location}\n")).unwrap();
    }
    let answered = AtomicBool::new(false);
    let finished = signing.finish(&pasted, &answered, auth, &AtomicBool::new(false));
    if let Some(browser) = browser {
        assert!(browser.join().unwrap().contains("200"));
    }
    finished
}

#[test]
fn a_server_asking_for_sign_in_is_signed_in_to_and_its_tokens_renewed() {
    if crate::agent::tests::missing("python3") {
        return;
    }
    let scratch = scratch("oauth");
    let (log, auth) = (scratch.0.join("log"), scratch.0.join("auth.json"));
    let remote = Remote::start(&[
        ("MCP_TEST_OAUTH", "1".to_owned()),
        ("MCP_TEST_LOG", log.display().to_string()),
    ]);
    let port = remote.1;
    let url = format!("http://127.0.0.1:{port}/mcp");
    let server = Server::http("docs", &url, Vec::new()).unwrap();

    // Not signed in, it says how to sign in.
    let servers = started(&server, &scratch.0, &auth);
    let failures = servers.unreported_failures();
    let [(_, why, _)] = &failures[..] else {
        panic!("{failures:?}");
    };
    assert!(why.starts_with(NEEDS_SIGN_IN), "{why}");
    assert!(why.contains("/mcp login docs"), "{why}");
    drop(servers);

    let signing = SignIn::start(&server, None, &AtomicBool::new(false)).unwrap();
    let redirect = query(&signing.url, "redirect_uri").unwrap();
    assert!(
        signing
            .url
            .starts_with(&format!("http://127.0.0.1:{port}/auth/authorize?")),
        "{}",
        signing.url
    );
    assert!(redirect.starts_with("http://localhost:") && redirect.ends_with("/callback"));
    assert_eq!(
        query(&signing.url, "resource").as_deref(),
        Some(url.as_str())
    );
    assert_eq!(
        query(&signing.url, "scope").as_deref(),
        Some("tools offline_access")
    );
    assert_eq!(
        query(&signing.url, "code_challenge_method").as_deref(),
        Some("S256")
    );
    drop(signing);

    sign_in(&server, &auth, false).unwrap();
    assert!(signed_in(&auth, &server));
    let saved: Value = serde_json::from_slice(&std::fs::read(&auth).unwrap()).unwrap();
    let saved = &saved[SAVED]["docs"];
    assert_eq!(saved["url"], url);
    assert_eq!(saved["refresh"], "refresh-1");
    assert_eq!(saved["access"], "access-1");
    // Another server's entry at another URL is not sent the token.
    let moved = Server::http("docs", &format!("{url}/other"), Vec::new()).unwrap();
    assert!(!signed_in(&auth, &moved));
    // Nor does a logged-in provider list name the sign-ins.
    assert!(login::logged_in(&auth).unwrap().is_empty());

    let servers = started(&server, &scratch.0, &auth);
    assert!(
        matches!(servers.states()[..], [(_, State::Ready { .. })]),
        "{:?}",
        servers.states()
    );
    assert_eq!(echo(&servers, "one").unwrap(), "echo: one");
    // The server forgets the token: it is renewed and the call sent again.
    post(port, "/expire");
    assert_eq!(echo(&servers, "two").unwrap(), "echo: two");
    let saved: Value = serde_json::from_slice(&std::fs::read(&auth).unwrap()).unwrap();
    assert_eq!(saved[SAVED]["docs"]["access"], "access-2");
    assert_eq!(saved[SAVED]["docs"]["refresh"], "refresh-2");
    // A refused renewal asks for a new sign-in.
    post(port, "/revoke");
    let refused = echo(&servers, "three").unwrap_err();
    assert!(
        refused.contains("renewing its token was refused"),
        "{refused}"
    );
    assert!(
        refused.contains("sign in again with /mcp login docs"),
        "{refused}"
    );
    assert!(!refused.contains("refresh-2"), "{refused}");
    drop(servers);

    // The browser's last address pasted signs in too, and the server starts with it.
    sign_in(&server, &auth, true).unwrap();
    let servers = started(&server, &scratch.0, &auth);
    assert_eq!(echo(&servers, "four").unwrap(), "echo: four");
    drop(servers);

    assert!(logout(&auth, "docs").unwrap());
    assert!(!signed_in(&auth, &server));
    assert!(!logout(&auth, "docs").unwrap());
    let saved: Value = serde_json::from_slice(&std::fs::read(&auth).unwrap()).unwrap();
    assert_eq!(saved, json!({}));

    let logged = std::fs::read_to_string(&log).unwrap();
    let oauth: Vec<&str> = (logged.lines())
        .filter(|line| line.starts_with("REGISTER") || line.starts_with("TOKEN"))
        .collect();
    let resource = format!("resource={url}");
    let token = |grant: &str, client: u32| {
        format!("TOKEN {grant} client=client-{client} secret=- {resource}")
    };
    assert_eq!(oauth.len(), 7, "{logged}");
    for at in [0, 1, 5] {
        let registered = oauth[at];
        assert!(registered.starts_with("REGISTER Scramjet (docs) redirect=http://localhost:"));
        assert!(registered.ends_with("/callback scope=tools offline_access auth=none"));
    }
    assert_eq!(
        oauth[2..5],
        [
            token("authorization_code", 2),
            token("refresh_token", 2),
            token("refresh_token", 2)
        ]
    );
    assert_eq!(oauth[6], token("authorization_code", 3));
}

#[test]
fn a_client_registered_beforehand_signs_in_with_its_secret() {
    if crate::agent::tests::missing("python3") {
        return;
    }
    let scratch = scratch("oauth-client");
    let (log, auth) = (scratch.0.join("log"), scratch.0.join("auth.json"));
    let remote = Remote::start(&[
        ("MCP_TEST_OAUTH", "1".to_owned()),
        ("MCP_TEST_CLIENT", "mine:s3cret".to_owned()),
        ("MCP_TEST_LOG", log.display().to_string()),
    ]);
    let url = format!("http://127.0.0.1:{}/mcp", remote.1);
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let server = (Server::http("docs", &url, Vec::new()).unwrap()).with_oauth(OAuth {
        client_id: Some("mine".to_owned()),
        callback_port: Some(port),
        metadata: None,
        scopes: Some("tools".to_owned()),
    });
    let signing = SignIn::start(&server, Some("s3cret".to_owned()), &AtomicBool::new(false));
    let signing = signing.unwrap();
    assert_eq!(query(&signing.url, "client_id").as_deref(), Some("mine"));
    assert_eq!(
        query(&signing.url, "redirect_uri"),
        Some(format!("http://localhost:{port}/callback"))
    );
    // The scopes the entry names, with a refresh token.
    assert_eq!(
        query(&signing.url, "scope").as_deref(),
        Some("tools offline_access")
    );
    let (_, location) = browse(&signing.url);
    let (sender, pasted) = mpsc::channel();
    sender.send(location.unwrap()).unwrap();
    let finished = signing.finish(
        &pasted,
        &AtomicBool::new(false),
        &auth,
        &AtomicBool::new(false),
    );
    finished.unwrap();
    let servers = started(&server, &scratch.0, &auth);
    assert_eq!(echo(&servers, "mine").unwrap(), "echo: mine");
    drop(servers);
    let logged = std::fs::read_to_string(&log).unwrap();
    assert!(!logged.contains("REGISTER"), "{logged}");
    assert!(
        logged.contains("TOKEN authorization_code client=mine secret=s3cret"),
        "{logged}"
    );
}

#[test]
fn a_refused_sign_in_and_a_pasted_answer_to_another_say_so() {
    if crate::agent::tests::missing("python3") {
        return;
    }
    let scratch = scratch("oauth-refused");
    let auth = scratch.0.join("auth.json");
    let remote = Remote::start(&[("MCP_TEST_OAUTH", "1".to_owned())]);
    let url = format!("http://127.0.0.1:{}/mcp", remote.1);
    let server = Server::http("docs", &url, Vec::new()).unwrap();
    let signing = SignIn::start(&server, None, &AtomicBool::new(false)).unwrap();
    let redirect = query(&signing.url, "redirect_uri").unwrap();
    let state = query(&signing.url, "state").unwrap();
    let refused =
        format!("{redirect}?error=access_denied&error_description=No+thanks&state={state}");
    let browser = std::thread::spawn(move || browse(&refused).0);
    let (_sender, pasted) = mpsc::channel::<String>();
    let finished = signing.finish(
        &pasted,
        &AtomicBool::new(false),
        &auth,
        &AtomicBool::new(false),
    );
    assert_eq!(
        finished.unwrap_err(),
        "the sign-in was refused: access_denied (No thanks)"
    );
    assert!(browser.join().unwrap().contains("200"));

    let signing = SignIn::start(&server, None, &AtomicBool::new(false)).unwrap();
    let (sender, pasted) = mpsc::channel();
    sender
        .send(format!("{redirect}?code=abc&state=another"))
        .unwrap();
    let finished = signing.finish(
        &pasted,
        &AtomicBool::new(false),
        &auth,
        &AtomicBool::new(false),
    );
    assert!(finished.unwrap_err().contains("another login's"));
    assert!(!auth.exists() || !signed_in(&auth, &server));
}

#[test]
fn a_server_naming_another_resource_is_not_signed_in_to() {
    if crate::agent::tests::missing("python3") {
        return;
    }
    let remote = Remote::start(&[
        ("MCP_TEST_OAUTH", "1".to_owned()),
        ("MCP_TEST_RESOURCE", "https://other.example/mcp".to_owned()),
    ]);
    let url = format!("http://127.0.0.1:{}/mcp", remote.1);
    let server = Server::http("docs", &url, Vec::new()).unwrap();
    let error = match SignIn::start(&server, None, &AtomicBool::new(false)) {
        Ok(_) => panic!("signed in for another server's resource"),
        Err(error) => error,
    };
    assert!(
        error.contains("https://other.example/mcp, not this server"),
        "{error}"
    );

    let base = providers::base_url("https://h.example/team/mcp").unwrap();
    for named in [
        "https://h.example",
        "https://H.example:443/team",
        "https://h.example/team/mcp/",
    ] {
        assert!(covers(named, &base), "{named}");
    }
    for named in [
        "http://h.example/team/mcp",
        "https://h.example:8443/team/mcp",
        "https://other.example/team/mcp",
        "https://h.example/te",
        "https://h.example/team/mcp/more",
        "https://h.example/team/mcp?x=1",
    ] {
        assert!(!covers(named, &base), "{named}");
    }
}

#[test]
fn a_challenges_parameters_are_read_quoted_or_not() {
    let challenge = r#"Bearer error="invalid_token", resource_metadata="https://h/.well-known/oauth-protected-resource/mcp", scope="a b""#;
    assert_eq!(
        parameter(challenge, "resource_metadata").as_deref(),
        Some("https://h/.well-known/oauth-protected-resource/mcp")
    );
    assert_eq!(parameter(challenge, "scope").as_deref(), Some("a b"));
    assert_eq!(
        parameter("Bearer realm=x, scope=tools", "scope").as_deref(),
        Some("tools")
    );
    assert_eq!(parameter("Bearer myscope=x", "scope"), None);
    assert_eq!(parameter("Bearer", "scope"), None);
}

#[test]
fn authorization_servers_metadata_is_looked_for_where_mcp_says() {
    assert_eq!(
        metadata_urls("https://auth.example.com").unwrap(),
        [
            "https://auth.example.com/.well-known/oauth-authorization-server",
            "https://auth.example.com/.well-known/openid-configuration",
        ]
    );
    assert_eq!(
        metadata_urls("https://auth.example.com/tenant1/").unwrap(),
        [
            "https://auth.example.com/.well-known/oauth-authorization-server/tenant1",
            "https://auth.example.com/.well-known/openid-configuration/tenant1",
            "https://auth.example.com/tenant1/.well-known/openid-configuration",
        ]
    );
    assert_eq!(secret_method(&[], false), "none");
    assert_eq!(
        secret_method(&["client_secret_basic".to_owned()], true),
        "client_secret_basic"
    );
    assert_eq!(secret_method(&[], true), "client_secret_post");
}
