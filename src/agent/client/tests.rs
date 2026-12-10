use super::*;
use std::io::{BufRead, BufReader, Write};

#[test]
fn redirects_lead_anywhere_but_from_https_to_http() {
    let to = |from: &str, location: &str| redirected("it", from, Some(location.to_owned()));
    let https = "https://github.com/o/r/releases/download/v1/a.tar.gz";
    let asset = "https://objects.example/a?x=1";
    assert_eq!(to(https, asset).unwrap(), asset);
    assert_eq!(to(https, "/o/r/a").unwrap(), "https://github.com/o/r/a");
    assert_eq!(
        to("http://127.0.0.1:9/x", "/y").unwrap(),
        "http://127.0.0.1:9/y"
    );
    assert_eq!(
        to("http://127.0.0.1:9/x", "http://localhost/y").unwrap(),
        "http://localhost/y"
    );
    for location in ["http://objects.example/a", "//objects.example/a", "a"] {
        assert_eq!(
            to(https, location).unwrap_err(),
            format!("it redirected to {location}, which is not followed")
        );
    }
    assert_eq!(
        redirected("it", https, None).unwrap_err(),
        "it redirected nowhere"
    );
}

/// Answers each connection's request with `answer(path)`'s status, extra header and body.
fn serve(answer: fn(&str) -> (u16, String, &'static str)) -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let request = lines.next().unwrap().unwrap();
            while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
            let path = request.split(' ').nth(1).unwrap().to_owned();
            let (status, header, body) = answer(&path);
            let reply = format!(
                "HTTP/1.1 {status} X\r\n{header}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    format!("http://{address}")
}

#[test]
fn a_download_follows_redirects_and_says_what_failed() {
    let base = serve(|path| match path {
        "/start" => (302, "Location: /next\r\n".to_owned(), ""),
        "/next" => (307, "Location: /body?signed=1\r\n".to_owned(), ""),
        "/body?signed=1" => (200, String::new(), "the bytes"),
        "/loop" => (301, "Location: /loop\r\n".to_owned(), ""),
        _ => (404, String::new(), "{\"message\":\"Not Found\"}"),
    });
    let get = |path: &str| {
        let url = format!("{base}{path}");
        download("the file", &url, &[], 1 << 20, Duration::from_secs(5))
    };
    assert_eq!(get("/start").unwrap(), b"the bytes");
    assert_eq!(
        get("/gone").unwrap_err(),
        "the file answered HTTP 404: {\"message\":\"Not Found\"}"
    );
    assert_eq!(
        get("/loop").unwrap_err(),
        "the file redirected more than 5 times"
    );
}

#[test]
fn a_server_that_never_answers_fails_the_request_in_time() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let mut held = Vec::new();
        for stream in listener.incoming() {
            held.push(stream.unwrap());
        }
    });
    let route = |tls| Route {
        provider: "silent".into(),
        tls,
        host: "127.0.0.1".into(),
        port,
        authority: format!("127.0.0.1:{port}"),
        path: String::new(),
        headers: Vec::new(),
        commanded: Vec::new(),
        login: None,
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let limit = Duration::from_millis(300);
        let started = Instant::now();
        let failure = connect_within(&route(true), "", limit).await.err().unwrap();
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(failure.transient);
        let expected = format!("cannot connect to 127.0.0.1:{port}: no connection in 0s");
        assert_eq!(failure.message, expected);

        let (mut sender, driver) = connect(&route(false)).await.unwrap();
        let request = Request::post("/responses")
            .header("Host", "silent")
            .body(Full::new(Bytes::from_static(b"{}")))
            .unwrap();
        let started = Instant::now();
        let failure = answer(&mut sender, request, "silent", limit)
            .await
            .unwrap_err();
        driver.abort();
        assert!(started.elapsed() >= limit && started.elapsed() < Duration::from_secs(5));
        assert!(failure.transient);
        assert_eq!(failure.message, "request to silent had no answer in 0s");
    });
}

#[test]
fn a_connection_races_past_an_address_that_does_not_answer() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let open = listener.local_addr().unwrap();
        // TEST-NET-1: never answers, or fails at once where there is no route.
        let silent: std::net::SocketAddr = "192.0.2.1:9".parse().unwrap();
        let started = Instant::now();
        let stream = connect_first(&[silent, open], Duration::from_millis(250)).await;
        assert_eq!(stream.unwrap().peer_addr().unwrap(), open);
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(
            connect_first(&[], Duration::ZERO)
                .await
                .unwrap_err()
                .is_none()
        );
    });
}
