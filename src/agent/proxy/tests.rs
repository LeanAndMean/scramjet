use super::*;
use std::collections::HashMap;

fn with(pairs: &[(&str, &str)], tls: bool, host: &str, port: u16) -> Result<Option<Proxy>, String> {
    let env: HashMap<String, String> = (pairs.iter())
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    chosen(|name| env.get(name).cloned(), tls, host, port)
}

fn shown(proxy: Result<Option<Proxy>, String>) -> Option<String> {
    proxy
        .unwrap()
        .map(|proxy| format!("{}:{}", proxy.host, proxy.port))
}

#[test]
fn the_variables_are_read_as_scramjet_1_reads_them() {
    let https = |pairs: &[(&str, &str)]| shown(with(pairs, true, "api.example.com", 443));
    let http = |pairs: &[(&str, &str)]| shown(with(pairs, false, "api.example.com", 80));
    assert_eq!(https(&[]), None);
    assert_eq!(
        https(&[("HTTPS_PROXY", "http://p:3128")]).unwrap(),
        "p:3128"
    );
    assert_eq!(https(&[("HTTP_PROXY", "p")]).unwrap(), "p:80");
    assert_eq!(
        https(&[("HTTPS_PROXY", "s:1"), ("HTTP_PROXY", "h:2")]).unwrap(),
        "s:1"
    );
    assert_eq!(http(&[("HTTPS_PROXY", "s:1")]), None);
    assert_eq!(
        http(&[("http_proxy", "l:1"), ("HTTP_PROXY", "u:2")]).unwrap(),
        "l:1"
    );
    // Set but empty, the lower-case name still hides the upper-case one.
    assert_eq!(http(&[("http_proxy", ""), ("HTTP_PROXY", "u:2")]), None);
    assert_eq!(https(&[("HTTPS_PROXY", "[::1]:8080")]).unwrap(), "::1:8080");
}

#[test]
fn no_proxy_and_this_machine_go_direct() {
    let proxied = |no_proxy: &str, host: &str, port: u16| {
        let pairs = [("HTTPS_PROXY", "p:1"), ("NO_PROXY", no_proxy)];
        shown(with(&pairs, true, host, port)).is_some()
    };
    assert!(proxied("", "api.example.com", 443));
    assert!(!proxied("*", "api.example.com", 443));
    assert!(!proxied("example.com", "api.example.com", 443));
    assert!(!proxied(".example.com", "EXAMPLE.com", 443));
    assert!(!proxied("other, *.example.com", "a.b.example.com", 443));
    assert!(proxied("example.com", "badexample.com", 443));
    assert!(!proxied("example.com:443", "example.com", 443));
    assert!(proxied("example.com:8443", "example.com", 443));
    assert!(!proxied("10.0.0.1", "10.0.0.1", 443));
    for host in ["localhost", "127.0.0.1", "127.8.0.1", "::1", "a.localhost"] {
        assert!(!proxied("", host, 18080), "{host}");
    }
    let lower = [
        ("HTTPS_PROXY", "p:1"),
        ("no_proxy", "a.com"),
        ("NO_PROXY", "b.com"),
    ];
    assert!(shown(with(&lower, true, "b.com", 443)).is_some());
}

#[test]
fn a_proxy_url_gives_its_credentials_and_its_failures_hide_them() {
    let proxy = parse("HTTPS_PROXY", "http://me%40corp:p%3Ass@proxy:3128/").unwrap();
    assert_eq!((proxy.host.as_str(), proxy.port), ("proxy", 3128));
    assert_eq!(proxy.shown, "proxy:3128");
    // base64 of "me@corp:p:ss".
    assert_eq!(proxy.authorization.unwrap(), "Basic bWVAY29ycDpwOnNz");
    assert_eq!(parse("X", "HTTP://p").unwrap().authorization, None);
    for (url, problem) in [
        (
            "https://u:secret@p:1",
            "HTTPS_PROXY: a https:// proxy is not supported, only http://",
        ),
        (
            "socks5://p:1",
            "HTTPS_PROXY: a socks5:// proxy is not supported, only http://",
        ),
        (
            "http://u:secret@p:port",
            "HTTPS_PROXY: the proxy's port is not a number",
        ),
        (
            "http://u:secret@",
            "HTTPS_PROXY: the proxy's URL has no host",
        ),
    ] {
        assert_eq!(parse("HTTPS_PROXY", url).unwrap_err(), problem);
    }
}

/// A proxy answering one CONNECT with `answer`, then, after a 2xx, echoing a line back;
/// gives its address and the request it read.
fn proxy_answering(answer: &'static str) -> (String, std::sync::mpsc::Receiver<String>) {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let (sent, read) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut request = String::new();
        while !request.ends_with("\r\n\r\n") {
            reader.read_line(&mut request).unwrap();
        }
        sent.send(request).unwrap();
        stream.write_all(answer.as_bytes()).unwrap();
        let mut line = String::new();
        if reader.read_line(&mut line).is_ok() {
            let _ = stream.write_all(format!("echo {line}").as_bytes());
        }
    });
    (address, read)
}

fn tunnelled(proxy: &str, answer: &'static str) -> (Result<String, (String, bool)>, String) {
    let (address, request) = proxy_answering(answer);
    let proxy = parse("HTTPS_PROXY", &proxy.replace("ADDRESS", &address)).unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let result = runtime.block_on(async {
        let mut socket = tunnel(
            &proxy,
            "api.example.com",
            443,
            "api.example.com (provider p)",
        )
        .await?;
        socket.write_all(b"hello\n").await.unwrap();
        let mut echoed = String::new();
        socket.read_to_string(&mut echoed).await.unwrap();
        Ok::<_, (String, bool)>(echoed)
    });
    let result = result.map_err(|(problem, again)| (problem.replace(&address, "ADDRESS"), again));
    (result, request.recv().unwrap())
}

#[test]
fn a_tunnel_carries_the_connection_after_the_proxy_agrees() {
    let (echoed, request) = tunnelled(
        "http://u:p@ADDRESS",
        "HTTP/1.1 200 Connection established\r\n\r\n",
    );
    assert_eq!(echoed.unwrap(), "echo hello\n");
    assert_eq!(
        request,
        "CONNECT api.example.com:443 HTTP/1.1\r\nHost: api.example.com:443\r\n\
             Proxy-Authorization: Basic dTpw\r\n\r\n"
    );
    let (refused, _) = tunnelled(
        "ADDRESS",
        "HTTP/1.1 407 Proxy Authentication Required\r\n\r\n",
    );
    assert_eq!(
        refused.unwrap_err(),
        (
            "the proxy ADDRESS refused to connect to api.example.com (provider p): HTTP/1.1 \
                 407 Proxy Authentication Required; give its user and password in its URL: \
                 http://user:password@host:port"
                .to_owned(),
            false
        )
    );
    let (unreachable, _) = tunnelled("ADDRESS", "HTTP/1.1 503 Unavailable\r\n\r\n");
    assert!(unreachable.unwrap_err().1);
}
