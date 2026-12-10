//! Signing in to an MCP server over HTTP, as MCP's authorization (its specification of
//! 2025-11-25) has a client do and Claude Code's and Codex's do: a request refused with HTTP 401
//! names the server's resource metadata (RFC 9728) in its `WWW-Authenticate`, or it is at the
//! well-known path; that names the authorization server, whose metadata (RFC 8414, else OpenID's)
//! gives its endpoints. A server of the revisions before has none, and its own origin is its
//! authorization server. Scramjet registers itself there as a client (RFC 7591), unless the
//! entry's `oauth` names one, and the user signs in in the browser, with PKCE: the browser comes
//! back to 127.0.0.1, or the address it ended on is pasted, as for a browser on another machine.
//! The tokens are kept in `auth.json`, under `mcpOAuth` by server, with the URL they are for: a
//! server whose URL changed is not sent them. They are renewed shortly before they expire, and
//! when the server refuses one.

use super::super::{client, codex, login, providers};
use super::{Server, Transport};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{
    net::TcpListener,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

/// Where `auth.json` keeps the servers' sign-ins, by server, as Claude Code's credentials do.
pub const SAVED: &str = "mcpOAuth";
const CALLBACK_PATH: &str = "/callback";
/// How long before it expires a token is renewed.
const EARLY_MS: f64 = 60_000.0;
/// The revision whose metadata requests are sent.
const VERSION: &str = "2025-11-25";
/// How a server's failure starts its reason when it refused for want of a sign-in.
pub const NEEDS_SIGN_IN: &str = "it needs sign-in";
/// What sign-in failures name the server's `fetch` by.
const WHAT: &str = "mcp";

/// What an entry's `oauth` says, as Claude Code's: a client registered with the authorization
/// server beforehand, the port its redirect names, the authorization server's metadata when the
/// server does not say where it is, and the scopes to ask for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OAuth {
    pub client_id: Option<String>,
    pub callback_port: Option<u16>,
    pub metadata: Option<String>,
    pub scopes: Option<String>,
}

/// What signing in takes: the authorization server's endpoints, the resource the tokens are for
/// and the scopes asked for.
#[derive(Debug)]
struct Endpoints {
    authorize: String,
    token: String,
    register: Option<String>,
    resource: String,
    scope: Option<String>,
    /// How the token endpoint takes a client's secret (`token_endpoint_auth_methods_supported`).
    methods: Vec<String>,
}

/// The client Scramjet signs in as: its id, its secret and how the token endpoint takes it
/// (`none`, `client_secret_post` or `client_secret_basic`).
#[derive(Clone, Debug)]
struct Client {
    id: String,
    secret: Option<String>,
    method: String,
}

/// A sign-in under way: the user opens `url` while `finish` waits for the answer.
pub struct SignIn {
    pub url: String,
    name: String,
    server_url: String,
    verifier: String,
    redirect: String,
    callback: codex::Callback,
    client: Client,
    endpoints: Endpoints,
}

impl SignIn {
    /// Finds where `server` signs in and registers Scramjet there unless its entry names a
    /// client, whose `secret` is given; `cancel` stops it.
    pub fn start(
        server: &Server,
        secret: Option<String>,
        cancel: &AtomicBool,
    ) -> Result<Self, String> {
        let Transport::Http {
            url,
            headers,
            oauth,
        } = &server.transport
        else {
            if let Transport::Unset { variable, .. } = &server.transport {
                return Err(super::unset(variable));
            }
            return Err(format!(
                "{} runs as a program: only servers over HTTP sign in",
                server.name
            ));
        };
        let endpoints = discover(url, headers, oauth, cancel)?;
        let port = oauth.callback_port.unwrap_or(0);
        let listener = TcpListener::bind(("127.0.0.1", port));
        let port = match (&listener, port) {
            (Ok(listener), 0) => (listener.local_addr()).map_err(|e| e.to_string())?.port(),
            // Taken, the answer is to be pasted.
            (_, port) => port,
        };
        let redirect = format!("http://localhost:{port}{CALLBACK_PATH}");
        let client = match &oauth.client_id {
            Some(id) => Client {
                id: id.clone(),
                method: secret_method(&endpoints.methods, secret.is_some()),
                secret,
            },
            None => register(&endpoints, &server.name, &redirect, cancel)?,
        };
        let verifier = codex::base64url(&codex::random(32)?);
        let challenge = codex::base64url(&Sha256::digest(verifier.as_bytes()));
        let state: String = (codex::random(16)?.iter())
            .map(|b| format!("{b:02x}"))
            .collect();
        let mut query = vec![
            ("response_type", "code"),
            ("client_id", client.id.as_str()),
            ("redirect_uri", redirect.as_str()),
            ("code_challenge", challenge.as_str()),
            ("code_challenge_method", "S256"),
            ("state", state.as_str()),
            ("resource", endpoints.resource.as_str()),
        ];
        if let Some(scope) = &endpoints.scope {
            query.push(("scope", scope));
        }
        let joined = if endpoints.authorize.contains('?') {
            '&'
        } else {
            '?'
        };
        let url_to_open = format!("{}{joined}{}", endpoints.authorize, codex::form(&query));
        let done = format!("Signed in to {}. You can close this window.", server.name);
        Ok(Self {
            url: url_to_open,
            name: server.name.clone(),
            server_url: url.clone(),
            verifier,
            redirect,
            callback: codex::Callback::new(listener.ok(), CALLBACK_PATH, state, &done),
            client,
            endpoints,
        })
    }

    /// Whether the browser comes back by itself; else the address it ends on is to be pasted.
    pub fn listening(&self) -> bool {
        self.callback.listener.is_some()
    }

    /// Waits for the answer, from the browser or as `pasted`, then sets `answered`, takes the
    /// tokens and saves them in `auth`. `cancel` stops it.
    pub fn finish(
        self,
        pasted: &mpsc::Receiver<String>,
        answered: &AtomicBool,
        auth: &Path,
        cancel: &AtomicBool,
    ) -> Result<(), String> {
        let code = self.callback.code(pasted, cancel)?;
        answered.store(true, Ordering::Relaxed);
        let grant = [
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("redirect_uri", self.redirect.as_str()),
            ("code_verifier", self.verifier.as_str()),
            ("resource", self.endpoints.resource.as_str()),
        ];
        let answer = tokens(&self.endpoints.token, &grant, &self.client, cancel)
            .map_err(|failure| failure.message)?;
        let mut saved = json!({
            "url": self.server_url,
            "clientId": self.client.id,
            "authMethod": self.client.method,
            "tokenEndpoint": self.endpoints.token,
            "resource": self.endpoints.resource,
        });
        if let Some(secret) = &self.client.secret {
            saved["clientSecret"] = json!(secret);
        }
        took(&mut saved, &answer)?;
        login::update(auth, false, |all| {
            servers(all).insert(self.name.clone(), saved);
            Ok::<(), String>(())
        })
    }
}

/// Removes `name`'s sign-in from `auth`; returns whether it had one.
pub fn logout(auth: &Path, name: &str) -> Result<bool, String> {
    login::update(auth, false, |all| {
        let removed = servers(all).remove(name).is_some();
        if (all.get(SAVED)).is_some_and(|saved| saved.as_object().is_some_and(Map::is_empty)) {
            all.remove(SAVED);
        }
        Ok(removed)
    })
}

/// Whether `auth` keeps a sign-in for `server`, at its URL.
pub fn signed_in(auth: &Path, server: &Server) -> bool {
    let Transport::Http { url, .. } = &server.transport else {
        return false;
    };
    login::saved(auth).is_ok_and(|all| saved_for(&all, &server.name, url).is_some())
}

/// The sign-ins `auth` keeps, by server.
fn servers(all: &mut Map<String, Value>) -> &mut Map<String, Value> {
    let saved = all.entry(SAVED).or_insert_with(|| json!({}));
    if !saved.is_object() {
        *saved = json!({});
    }
    saved.as_object_mut().expect("made an object")
}

fn saved_for<'a>(all: &'a Map<String, Value>, name: &str, url: &str) -> Option<&'a Value> {
    let saved = all.get(SAVED)?.get(name)?;
    let usable = saved["url"] == url && saved["access"].as_str().is_some_and(|t| !t.is_empty());
    usable.then_some(saved)
}

/// A server's sign-in, as its requests take it: the token saved in `file` for `name` at `url`.
#[derive(Clone, Debug)]
pub(super) struct Access {
    pub file: PathBuf,
    pub name: String,
    pub url: String,
}

impl Access {
    /// The token saved, renewed first when it expires within a minute; none when the server is
    /// not signed in. A renewal that fails while the token still holds leaves it in use.
    pub fn token(&self) -> Result<Option<String>, String> {
        let all = login::saved(&self.file)?;
        let Some(saved) = saved_for(&all, &self.name, &self.url) else {
            return Ok(None);
        };
        if !expiring(saved) {
            return Ok(saved["access"].as_str().map(str::to_owned));
        }
        // Another process may have renewed it meanwhile: it is looked at again under the lock.
        login::update(&self.file, true, |all| {
            let saved = (all.get(SAVED).and_then(|saved| saved.get(&self.name)))
                .filter(|saved| saved["url"] == self.url.as_str())
                .cloned();
            let Some(saved) = saved else {
                return Ok(None);
            };
            if !expiring(&saved) {
                return Ok(saved["access"].as_str().map(str::to_owned));
            }
            let still = saved["expires"]
                .as_f64()
                .is_some_and(|at| login::now_ms() < at);
            match self.renew(&saved) {
                Ok(renewed) => {
                    let token = renewed["access"].as_str().map(str::to_owned);
                    servers(all).insert(self.name.clone(), renewed);
                    Ok(token)
                }
                Err(_) if still => Ok(saved["access"].as_str().map(str::to_owned)),
                Err(why) => Err(why),
            }
        })
    }

    /// A token in place of `rejected`, which the server refused: the one saved when another
    /// request renewed it meanwhile, else one renewed now.
    pub fn renewed(&self, rejected: &str) -> Result<String, String> {
        login::update(&self.file, true, |all| {
            let saved = (all.get(SAVED).and_then(|saved| saved.get(&self.name)))
                .filter(|saved| saved["url"] == self.url.as_str())
                .cloned()
                .ok_or_else(|| self.again("its sign-in was removed"))?;
            if let Some(token) = saved["access"].as_str().filter(|token| *token != rejected) {
                return Ok(token.to_owned());
            }
            let renewed = self.renew(&saved)?;
            let token = renewed["access"].as_str().unwrap_or_default().to_owned();
            servers(all).insert(self.name.clone(), renewed);
            Ok(token)
        })
    }

    /// `saved` with its tokens renewed by its refresh token.
    fn renew(&self, saved: &Value) -> Result<Value, String> {
        let refresh = saved["refresh"].as_str().filter(|token| !token.is_empty());
        let refresh = refresh.ok_or_else(|| self.again("its token expired"))?;
        let client = Client {
            id: saved["clientId"].as_str().unwrap_or_default().to_owned(),
            secret: saved["clientSecret"].as_str().map(str::to_owned),
            method: saved["authMethod"].as_str().unwrap_or("none").to_owned(),
        };
        let resource = saved["resource"].as_str().unwrap_or(&self.url);
        let grant = [
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh),
            ("resource", resource),
        ];
        let endpoint = saved["tokenEndpoint"].as_str().unwrap_or_default();
        let answer =
            tokens(endpoint, &grant, &client, &AtomicBool::new(false)).map_err(|failure| {
                match failure.transient {
                    true => format!("renewing its token failed: {}", failure.message),
                    false => self.again(&format!(
                        "renewing its token was refused: {}",
                        failure.message
                    )),
                }
            })?;
        let mut renewed = saved.clone();
        took(&mut renewed, &answer)?;
        Ok(renewed)
    }

    fn again(&self, why: &str) -> String {
        let name = &self.name;
        format!("{why}: sign in again with /mcp login {name} (scramjet mcp login {name})")
    }
}

/// Whether `saved`'s token expires within `EARLY_MS`; one that does not say does not.
fn expiring(saved: &Value) -> bool {
    (saved["expires"].as_f64()).is_some_and(|at| login::now_ms() + EARLY_MS >= at)
}

/// Puts the tokens of a token endpoint's `answer` in `saved`, keeping its refresh token when the
/// answer has none.
fn took(saved: &mut Value, answer: &Value) -> Result<(), String> {
    let access = answer["access_token"]
        .as_str()
        .filter(|token| !token.is_empty());
    let access = access.ok_or("the token endpoint's answer has no access_token")?;
    saved["access"] = json!(access);
    if let Some(refresh) = answer["refresh_token"].as_str().filter(|t| !t.is_empty()) {
        saved["refresh"] = json!(refresh);
    }
    let object = saved.as_object_mut().expect("an object");
    match answer["expires_in"].as_f64() {
        Some(seconds) => {
            object.insert("expires".into(), json!(login::now_ms() + seconds * 1000.0));
        }
        None => {
            object.remove("expires");
        }
    }
    if let Some(scope) = answer["scope"].as_str() {
        object.insert("scope".into(), json!(scope));
    }
    Ok(())
}

/// The token endpoint's answer to `grant`, sent as `client`.
fn tokens(
    endpoint: &str,
    grant: &[(&str, &str)],
    client: &Client,
    cancel: &AtomicBool,
) -> Result<Value, client::Failure> {
    let mut pairs = grant.to_vec();
    let basic;
    let mut headers = vec![("Accept", "application/json")];
    match (client.method.as_str(), &client.secret) {
        ("client_secret_basic", Some(secret)) => {
            let pair = format!("{}:{}", codex::encode(&client.id), codex::encode(secret));
            basic = format!("Basic {}", super::super::image::base64(pair.as_bytes()));
            headers.push(("Authorization", basic.as_str()));
        }
        ("client_secret_post", Some(secret)) => {
            pairs.push(("client_id", &client.id));
            pairs.push(("client_secret", secret));
        }
        _ => pairs.push(("client_id", &client.id)),
    }
    let body = Some((
        "application/x-www-form-urlencoded",
        codex::form(&pairs).into_bytes(),
    ));
    let fetched = codex::cancellable(
        cancel,
        client::fetch(WHAT, "POST", endpoint, &headers, body),
    );
    login::renewal(fetched, "the token endpoint")
}

/// Registers Scramjet with the authorization server, as Claude Code registers itself.
fn register(
    endpoints: &Endpoints,
    name: &str,
    redirect: &str,
    cancel: &AtomicBool,
) -> Result<Client, String> {
    let Some(endpoint) = &endpoints.register else {
        return Err(format!(
            "its authorization server registers no clients itself: give the client registered \
             there as \"oauth\": {{\"clientId\": \"…\"}} in {name}'s entry"
        ));
    };
    let mut metadata = json!({
        "client_name": format!("Scramjet ({name})"),
        "redirect_uris": [redirect],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    });
    if let Some(scope) = &endpoints.scope {
        metadata["scope"] = json!(scope);
    }
    let headers = [("Accept", "application/json")];
    let body = Some(("application/json", metadata.to_string().into_bytes()));
    let fetched = codex::cancellable(
        cancel,
        client::fetch(WHAT, "POST", endpoint, &headers, body),
    )
    .map_err(|failure| failure.message)?;
    let answer = login::answer(fetched, "its client registration")?;
    let id = answer["client_id"].as_str().filter(|id| !id.is_empty());
    let id = id.ok_or("its client registration answered no client_id")?;
    let secret = answer["client_secret"].as_str().map(str::to_owned);
    let method = match (answer["token_endpoint_auth_method"].as_str(), &secret) {
        (Some(method), Some(_)) => method.to_owned(),
        (None, Some(_)) => "client_secret_post".to_owned(),
        (_, None) => "none".to_owned(),
    };
    Ok(Client {
        id: id.to_owned(),
        secret,
        method,
    })
}

/// How a client given with `secret` sends it: by the form, unless the token endpoint takes it
/// only in the header.
fn secret_method(methods: &[String], secret: bool) -> String {
    let only_basic = methods.iter().any(|m| m == "client_secret_basic")
        && !methods.iter().any(|m| m == "client_secret_post");
    match (secret, only_basic) {
        (false, _) => "none",
        (true, true) => "client_secret_basic",
        (true, false) => "client_secret_post",
    }
    .to_owned()
}

/// Where the server at `url` signs in.
fn discover(
    url: &str,
    headers: &[(String, String)],
    oauth: &OAuth,
    cancel: &AtomicBool,
) -> Result<Endpoints, String> {
    let address = url.split(['?', '#']).next().unwrap_or(url);
    let base = providers::base_url(address)?;
    let challenge = probe(url, headers, cancel)?;
    let named = challenge
        .as_deref()
        .and_then(|c| parameter(c, "resource_metadata"));
    let path = base.path.trim_end_matches('/');
    let resource = match named {
        Some(at) => Some(
            json_at(&at, cancel)?
                .ok_or_else(|| format!("its resource metadata at {at} could not be read"))?,
        ),
        None => first(
            &[
                format!(
                    "{}/.well-known/oauth-protected-resource{path}",
                    origin(&base)
                ),
                format!("{}/.well-known/oauth-protected-resource", origin(&base)),
            ],
            cancel,
        )?,
    };
    let resource = resource.unwrap_or(Value::Null);
    let issuer = (resource["authorization_servers"].as_array())
        .and_then(|servers| servers.first())
        .and_then(Value::as_str)
        .map(|issuer| issuer.trim_end_matches('/').to_owned());
    // A server without resource metadata is of the revisions before, and signs in at its origin.
    let issuer = issuer.unwrap_or_else(|| origin(&base));
    let metadata = match &oauth.metadata {
        Some(at) => Some(json_at(at, cancel)?.ok_or_else(|| {
            format!("the authorization server's metadata at {at} could not be read")
        })?),
        None => first(&metadata_urls(&issuer)?, cancel)?,
    };
    let at = |path: &str| format!("{issuer}{path}");
    let (authorize, token, register, supported, methods) = match &metadata {
        Some(metadata) => {
            let endpoint = |key: &str| metadata[key].as_str().map(str::to_owned);
            let missing = |key: &str| format!("the authorization server's metadata has no {key}");
            (
                endpoint("authorization_endpoint")
                    .ok_or_else(|| missing("authorization_endpoint"))?,
                endpoint("token_endpoint").ok_or_else(|| missing("token_endpoint"))?,
                endpoint("registration_endpoint"),
                strings(&metadata["scopes_supported"]),
                strings(&metadata["token_endpoint_auth_methods_supported"]),
            )
        }
        // As the revision of 2025-03-26 has a server without metadata answer.
        None if resource.is_null() => (
            at("/authorize"),
            at("/token"),
            Some(at("/register")),
            Vec::new(),
            Vec::new(),
        ),
        None => return Err(format!("{issuer} has no authorization server metadata")),
    };
    for endpoint in [Some(&authorize), Some(&token), register.as_ref()]
        .into_iter()
        .flatten()
    {
        let origin = providers::base_url(endpoint.split(['?', '#']).next().unwrap_or(endpoint))?;
        if !origin.tls && !providers::private_to(&origin.origin()) {
            return Err(format!(
                "its authorization server is reached over http:// at {}, which would send the \
                 sign-in unencrypted",
                origin.origin()
            ));
        }
    }
    let mut scope = (oauth.scopes.clone())
        .or_else(|| challenge.as_deref().and_then(|c| parameter(c, "scope")))
        .or_else(|| Some(strings(&resource["scopes_supported"]).join(" ")))
        .filter(|scope| !scope.trim().is_empty());
    // A refresh token, where the authorization server offers it, as Claude Code asks for one.
    if supported.iter().any(|s| s == "offline_access")
        && !scope
            .as_deref()
            .is_some_and(|s| s.split(' ').any(|s| s == "offline_access"))
    {
        scope = Some(match scope {
            Some(scope) => format!("{scope} offline_access"),
            None => "offline_access".to_owned(),
        });
    }
    // RFC 9728 §3.3: else a server could have the user sign in to another and get its token.
    let resource = match resource["resource"].as_str() {
        Some(named) if !named.is_empty() && !covers(named, &base) => {
            return Err(format!(
                "its resource metadata is for {named}, not this server, so its sign-in would \
                 give it another server's token"
            ));
        }
        Some(named) if !named.is_empty() => named.to_owned(),
        _ => url.split('#').next().unwrap_or(url).to_owned(),
    };
    Ok(Endpoints {
        authorize,
        token,
        register,
        resource,
        scope,
        methods,
    })
}

/// Where an authorization server `issuer` keeps its metadata, in the order MCP has a client
/// try them: RFC 8414's, then OpenID's, each with the issuer's path after the well-known one,
/// then OpenID's after the path.
fn metadata_urls(issuer: &str) -> Result<Vec<String>, String> {
    let base = providers::base_url(issuer)?;
    let (origin, path) = (origin(&base), base.path.trim_end_matches('/'));
    Ok(match path {
        "" => vec![
            format!("{origin}/.well-known/oauth-authorization-server"),
            format!("{origin}/.well-known/openid-configuration"),
        ],
        path => vec![
            format!("{origin}/.well-known/oauth-authorization-server{path}"),
            format!("{origin}/.well-known/openid-configuration{path}"),
            format!("{origin}{path}/.well-known/openid-configuration"),
        ],
    })
}

/// `base`'s scheme and authority, as written.
/// Whether the protected resource `named` is the server at `base` or a path above it.
fn covers(named: &str, base: &providers::BaseUrl) -> bool {
    providers::base_url(named).is_ok_and(|named| {
        named.origin() == base.origin()
            && (named.path.is_empty()
                || base.path == named.path
                || base.path.starts_with(&format!("{}/", named.path)))
    })
}

fn origin(base: &providers::BaseUrl) -> String {
    let scheme = if base.tls { "https" } else { "http" };
    format!("{scheme}://{}", base.authority)
}

fn strings(value: &Value) -> Vec<String> {
    let values = value.as_array().into_iter().flatten();
    values
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// The `WWW-Authenticate` of the server's answer to a first request, when it refused it.
fn probe(
    url: &str,
    headers: &[(String, String)],
    cancel: &AtomicBool,
) -> Result<Option<String>, String> {
    let initialize = json!({
        "jsonrpc": "2.0",
        "id": 0,
        "method": "initialize",
        "params": {
            "protocolVersion": VERSION,
            "capabilities": {},
            "clientInfo": {"name": "scramjet", "version": env!("CARGO_PKG_VERSION")},
        },
    });
    let mut sent: Vec<(&str, &str)> = (headers.iter())
        .filter(|(name, _)| !name.eq_ignore_ascii_case("authorization"))
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    sent.push(("Accept", "application/json, text/event-stream"));
    let body = Some(("application/json", initialize.to_string().into_bytes()));
    let fetched = codex::cancellable(cancel, client::fetch(WHAT, "POST", url, &sent, body))
        .map_err(|failure| failure.message)?;
    Ok(match fetched.status {
        401 => fetched.challenge,
        _ => None,
    })
}

/// The value of the parameter `name` of a `WWW-Authenticate` challenge, quoted or not.
fn parameter(challenge: &str, name: &str) -> Option<String> {
    let mut rest = challenge;
    while let Some(at) = rest.find(name) {
        let before = rest[..at].chars().next_back();
        let after = rest[at + name.len()..].trim_start();
        rest = &rest[at + name.len()..];
        if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let Some(value) = after.strip_prefix('=') else {
            continue;
        };
        let value = value.trim_start();
        return Some(match value.strip_prefix('"') {
            Some(quoted) => quoted.split('"').next().unwrap_or_default().to_owned(),
            None => value
                .split([',', ' '])
                .next()
                .unwrap_or_default()
                .to_owned(),
        });
    }
    None
}

/// The first of `urls` that answers with JSON.
fn first(urls: &[String], cancel: &AtomicBool) -> Result<Option<Value>, String> {
    for url in urls {
        if let Some(found) = json_at(url, cancel)? {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

/// The JSON object at `url`; none when it is not there.
fn json_at(url: &str, cancel: &AtomicBool) -> Result<Option<Value>, String> {
    let headers = [
        ("Accept", "application/json"),
        ("MCP-Protocol-Version", VERSION),
    ];
    let fetched = codex::cancellable(cancel, client::fetch(WHAT, "GET", url, &headers, None))
        .map_err(|failure| failure.message)?;
    if !(200..300).contains(&fetched.status) {
        return Ok(None);
    }
    match serde_json::from_slice::<Value>(&fetched.body) {
        Ok(found) if found.is_object() => Ok(Some(found)),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests;
