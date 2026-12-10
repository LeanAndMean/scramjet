//! The proxies `HTTP_PROXY`, `HTTPS_PROXY` and `NO_PROXY` name, read as Scramjet 1's undici
//! (`EnvHttpProxyAgent`) reads them: each lower-case name before its upper-case one,
//! `HTTPS_PROXY` falling back to `HTTP_PROXY`, and every request through a proxy in a
//! `CONNECT` tunnel. Unlike undici, servers on this machine are never reached through one: a
//! proxy elsewhere cannot reach them, and a plain `http://` request would show it their keys.

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

const HEAD_BYTES: usize = 16 << 10;

#[derive(Debug, PartialEq)]
pub(super) struct Proxy {
    host: String,
    port: u16,
    /// Its host and port without credentials, for messages.
    shown: String,
    authorization: Option<String>,
}

/// The proxy that requests to `host:port` go through, if the environment names one.
pub(super) fn for_host(tls: bool, host: &str, port: u16) -> Result<Option<Proxy>, String> {
    chosen(|name| std::env::var(name).ok(), tls, host, port)
}

fn chosen(
    variable: impl Fn(&str) -> Option<String>,
    tls: bool,
    host: &str,
    port: u16,
) -> Result<Option<Proxy>, String> {
    // As undici's `??`: a lower-case name set, even empty, hides the upper-case one.
    let read = |lower: &str, upper: &'static str| {
        let value = variable(lower).or_else(|| variable(upper))?;
        (!value.is_empty()).then_some((upper, value))
    };
    let http = read("http_proxy", "HTTP_PROXY");
    let named = match tls {
        true => read("https_proxy", "HTTPS_PROXY").or(http),
        false => http,
    };
    let Some((name, url)) = named else {
        return Ok(None);
    };
    let host = host.to_ascii_lowercase();
    let no_proxy = variable("no_proxy").or_else(|| variable("NO_PROXY"));
    if local(&host) || exempt(&no_proxy.unwrap_or_default(), &host, port) {
        return Ok(None);
    }
    parse(name, &url).map(Some)
}

fn local(host: &str) -> bool {
    host == "localhost"
        || host.ends_with(".localhost")
        || (host.parse::<std::net::IpAddr>()).is_ok_and(|ip| ip.is_loopback())
}

/// Whether `NO_PROXY`'s entries (`host`, `.domain`, `*.domain`, each perhaps with `:port`,
/// or `*`) take `host:port` out of the proxy's way: the host itself and its subdomains.
fn exempt(no_proxy: &str, host: &str, port: u16) -> bool {
    let entries = no_proxy.split(|c: char| c == ',' || c.is_whitespace());
    entries.filter(|entry| !entry.is_empty()).any(|entry| {
        if entry == "*" {
            return true;
        }
        let (name, wanted) = match entry.rsplit_once(':') {
            Some((name, digits))
                if !name.is_empty()
                    && !digits.is_empty()
                    && digits.bytes().all(|b| b.is_ascii_digit()) =>
            {
                (name, digits.parse::<u16>().ok())
            }
            _ => (entry, None),
        };
        let name = name.strip_prefix('*').unwrap_or(name);
        let name = name.strip_prefix('.').unwrap_or(name);
        let name = name.trim_start_matches('[').trim_end_matches(']');
        let name = name.to_ascii_lowercase();
        wanted.is_none_or(|wanted| wanted == port)
            && (host == name
                || host
                    .strip_suffix(name.as_str())
                    .is_some_and(|sub| sub.ends_with('.')))
    })
}

/// `url` (`http://user:password@host:port`, or without the scheme) as `name` gives it. Its
/// messages never repeat it, as it may hold a password.
fn parse(name: &str, url: &str) -> Result<Proxy, String> {
    let rest = match url.split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") => rest,
        Some((scheme, _)) => {
            return Err(format!(
                "{name}: a {scheme}:// proxy is not supported, only http://"
            ));
        }
        None => url,
    };
    let rest = &rest[..rest.find('/').unwrap_or(rest.len())];
    let (userinfo, authority) = match rest.rsplit_once('@') {
        Some((userinfo, authority)) => (Some(userinfo), authority),
        None => (None, rest),
    };
    let (host, port) = match authority.strip_prefix('[') {
        Some(bracketed) => match bracketed.split_once(']') {
            Some((host, after)) => (host, after.strip_prefix(':')),
            None => (bracketed, None),
        },
        None => match authority.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        },
    };
    if host.is_empty() {
        return Err(format!("{name}: the proxy's URL has no host"));
    }
    let port = match port {
        None | Some("") => 80,
        Some(port) => {
            (port.parse()).map_err(|_| format!("{name}: the proxy's port is not a number"))?
        }
    };
    let authorization = userinfo.and_then(|userinfo| {
        let (user, password) = userinfo.split_once(':').unwrap_or((userinfo, ""));
        let credentials = [decoded(user), decoded(password)].join(":");
        (!user.is_empty())
            .then(|| format!("Basic {}", super::image::base64(credentials.as_bytes())))
    });
    Ok(Proxy {
        host: host.to_owned(),
        port,
        shown: authority.to_owned(),
        authorization,
    })
}

/// `text` with its `%XX` escapes decoded, as a URL's user and password are written.
fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = (bytes.get(at + 1..at + 3))
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .filter(|_| bytes[at] == b'%')
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match hex {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A connection to `host:port` through `proxy`'s tunnel, `whom` naming it in failures, which
/// say whether another attempt might succeed.
pub(super) async fn tunnel(
    proxy: &Proxy,
    host: &str,
    port: u16,
    whom: &str,
) -> Result<TcpStream, (String, bool)> {
    let shown = &proxy.shown;
    let broke = |e: std::io::Error| (format!("the proxy {shown} for {whom} failed: {e}"), true);
    let mut socket = (super::client::tcp_connect(&proxy.host, proxy.port).await).map_err(|e| {
        (
            format!("cannot connect to the proxy {shown} for {whom}: {e}"),
            true,
        )
    })?;
    let target = match host.contains(':') {
        true => format!("[{host}]:{port}"),
        false => format!("{host}:{port}"),
    };
    let mut request = format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n");
    if let Some(authorization) = &proxy.authorization {
        request.push_str(&format!("Proxy-Authorization: {authorization}\r\n"));
    }
    request.push_str("\r\n");
    socket.write_all(request.as_bytes()).await.map_err(broke)?;
    // A byte at a time: what follows the head is the tunnel's, read by TLS or HTTP.
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > HEAD_BYTES {
            return Err((
                format!("the proxy {shown} for {whom} answered with a head over 16 KB"),
                false,
            ));
        }
        let mut byte = [0];
        match socket.read(&mut byte).await.map_err(broke)? {
            0 => {
                return Err((
                    format!("the proxy {shown} for {whom} closed the connection"),
                    true,
                ));
            }
            _ => head.push(byte[0]),
        }
    }
    let head = String::from_utf8_lossy(&head);
    let status = head.lines().next().unwrap_or_default().trim();
    let code = (status.split_whitespace().nth(1)).and_then(|code| code.parse::<u16>().ok());
    match code {
        Some(200..=299) => Ok(socket),
        code => {
            let hint = match (code, &proxy.authorization) {
                (Some(407), None) => {
                    "; give its user and password in its URL: http://user:password@host:port"
                }
                _ => "",
            };
            Err((
                format!("the proxy {shown} refused to connect to {whom}: {status}{hint}"),
                matches!(code, Some(502..=504)),
            ))
        }
    }
}

#[cfg(test)]
mod tests;
