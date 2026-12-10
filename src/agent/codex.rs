//! ChatGPT's Codex subscription, as Scramjet logs in to it
//! (`packages/ai/src/utils/oauth/openai-codex.ts`) and sends it requests
//! (`packages/ai/src/providers/openai-codex-responses.ts`). OpenAI's browser login, with PKCE,
//! comes back to a server on 127.0.0.1:1455, or the user pastes the address the browser ended
//! on; it gives an access token, which names the ChatGPT account, and a refresh token. Requests
//! go to ChatGPT's Codex backend. The login also saves the models the backend lists for the
//! account (`GET /codex/models`), which become the provider's. The backend lists them for a
//! release of Codex's own client, and none for others: that request is Codex's current release's
//! (user decision, 2026-11-05: providers' own lists, never lists kept here), while the login and
//! the model requests say they are scramjet-rs's.

use super::client::{self, Failure};
use super::image::decode_base64;
use super::login;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

/// The provider's name, in `auth.json` and as a provider.
pub const PROVIDER: &str = "openai-codex";
/// Codex's own client, as Scramjet and other open clients log in.
const CLIENT_ID: &str = "app_EMoamEEZ73f0CkXaXp7hrann";
/// Where OpenAI sends the browser back: to the server on `CALLBACK`.
const REDIRECT_URI: &str = "http://localhost:1455/auth/callback";
const CALLBACK: &str = "127.0.0.1:1455";
const SCOPE: &str = "openid profile email offline_access";
/// The access token's claim that names the ChatGPT account.
const CLAIM: &str = "https://api.openai.com/auth";
/// ChatGPT's backend; Codex's requests go to `/codex/responses` under it.
pub(super) const BASE_URL: &str = "https://chatgpt.com/backend-api";
/// What the login and the model requests say of their client.
const ORIGINATOR: &str = "scramjet";
/// What Codex's own client says of itself, as the model list's request says it.
const CODEX: &str = "codex_cli_rs";
/// What a listed model keeps of what the backend says of it (each also has its instructions).
const LISTED_FIELDS: [&str; 7] = [
    "slug",
    "display_name",
    "visibility",
    "context_window",
    "max_context_window",
    "supported_reasoning_levels",
    "input_modalities",
];

/// Where the login and the list go.
#[derive(Clone, Debug)]
pub(super) struct Urls {
    /// OpenAI's sign-in, where the device login's pages and endpoints are.
    issuer: String,
    authorize: String,
    token: String,
    /// ChatGPT's backend.
    api: String,
    /// npm's record of Codex's current release.
    release: String,
}

#[cfg(not(test))]
impl Default for Urls {
    fn default() -> Self {
        Self {
            issuer: "https://auth.openai.com".to_owned(),
            authorize: "https://auth.openai.com/oauth/authorize".to_owned(),
            token: "https://auth.openai.com/oauth/token".to_owned(),
            api: BASE_URL.to_owned(),
            release: "https://registry.npmjs.org/%40openai%2Fcodex/latest".to_owned(),
        }
    }
}

/// A test renewing a token, as a request does, reaches none of them.
#[cfg(test)]
impl Default for Urls {
    fn default() -> Self {
        tests::closed()
    }
}

/// A browser login under way: the user opens `url` while `finish` waits for OpenAI's answer.
pub struct BrowserLogin {
    pub url: String,
    verifier: String,
    callback: Callback,
    urls: Urls,
}

impl BrowserLogin {
    pub fn start() -> Result<Self, String> {
        Self::start_at(Urls::default(), CALLBACK)
    }

    pub(super) fn start_at(urls: Urls, callback: &str) -> Result<Self, String> {
        let verifier = base64url(&random(32)?);
        let challenge = base64url(&Sha256::digest(verifier.as_bytes()));
        let state: String = random(16)?.iter().map(|b| format!("{b:02x}")).collect();
        // Taken, as by another login under way, the answer is to be pasted, as in Scramjet.
        let listener = TcpListener::bind(callback).ok();
        let query = form(&[
            ("response_type", "code"),
            ("client_id", CLIENT_ID),
            ("redirect_uri", REDIRECT_URI),
            ("scope", SCOPE),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("state", &state),
            ("id_token_add_organizations", "true"),
            ("codex_cli_simplified_flow", "true"),
            ("originator", ORIGINATOR),
        ]);
        Ok(Self {
            url: format!("{}?{query}", urls.authorize),
            verifier,
            callback: Callback::new(
                listener,
                "/auth/callback",
                state,
                "OpenAI authentication completed. You can close this window.",
            ),
            urls,
        })
    }

    /// Whether the browser comes back by itself; else the address it ends on is to be pasted.
    pub fn listening(&self) -> bool {
        self.callback.listener.is_some()
    }

    /// Waits for OpenAI's answer, from the browser or as `pasted`, then sets `answered`, takes
    /// the tokens, lists the account's models and saves the login and its models in `logins`;
    /// with a warning when the list was asked for as Codex's last release known, npm being out
    /// of reach. `cancel` stops it.
    pub fn finish(
        self,
        pasted: &mpsc::Receiver<String>,
        answered: &AtomicBool,
        logins: &login::Logins,
        cancel: &AtomicBool,
    ) -> Result<Option<String>, String> {
        let code = self.callback.code(pasted, cancel)?;
        answered.store(true, Ordering::Relaxed);
        let form = form(&[
            ("grant_type", "authorization_code"),
            ("client_id", CLIENT_ID),
            ("code", &code),
            ("code_verifier", &self.verifier),
            ("redirect_uri", REDIRECT_URI),
        ]);
        signed_in(&self.urls, form, logins, cancel)
    }
}

/// Where a browser sign-in's answer comes from, whichever comes first: the browser coming back to
/// the server on 127.0.0.1, or the address it ended on, pasted by the user. MCP servers' sign-ins
/// take it too.
pub(super) struct Callback {
    /// None when its port is taken: the answer is to be pasted.
    pub(super) listener: Option<TcpListener>,
    path: &'static str,
    pub(super) state: String,
    /// What the page says once the code came.
    done: String,
}

impl Callback {
    pub(super) fn new(
        listener: Option<TcpListener>,
        path: &'static str,
        state: String,
        done: &str,
    ) -> Self {
        let listener = listener.filter(|listener| listener.set_nonblocking(true).is_ok());
        Self {
            listener,
            path,
            state,
            done: done.to_owned(),
        }
    }

    /// The authorization code, from whichever comes first: the browser or the user; what the
    /// authorization server said when it refused.
    pub(super) fn code(
        &self,
        pasted: &mpsc::Receiver<String>,
        cancel: &AtomicBool,
    ) -> Result<String, String> {
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(login::CANCELLED.to_owned());
            }
            if let Ok(text) = pasted.try_recv() {
                return self.pasted(&text);
            }
            if let Some(Ok((connection, _))) = self.listener.as_ref().map(TcpListener::accept)
                && let Some(answer) = self.answer(connection)
            {
                return answer;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The code in what the user pasted, as Scramjet reads it: the address the browser ended
    /// on, its query, `code#state` or the code alone.
    pub(super) fn pasted(&self, text: &str) -> Result<String, String> {
        let (code, state) = parse_pasted(text);
        if state.is_some_and(|state| state != self.state) {
            return Err("the pasted address is another login's (its state differs)".to_owned());
        }
        let code = code.filter(|code| !code.is_empty());
        code.ok_or_else(|| "the pasted text holds no authorization code".to_owned())
    }

    /// Answers a request to the server; the code, or the refusal, when it is the answer to this
    /// sign-in.
    fn answer(&self, mut connection: TcpStream) -> Option<Result<String, String>> {
        let _ = connection.set_nonblocking(false);
        let _ = connection.set_read_timeout(Some(Duration::from_secs(2)));
        let mut head = Vec::new();
        let mut buffer = [0; 2048];
        while !head.windows(4).any(|window| window == b"\r\n\r\n") && head.len() < 16 << 10 {
            match connection.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(read) => head.extend_from_slice(&buffer[..read]),
            }
        }
        let head = String::from_utf8_lossy(&head);
        let line = head.lines().next().unwrap_or_default();
        let target = line.split(' ').nth(1).unwrap_or_default();
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let refused = query_value(query, "error").map(|error| {
            match query_value(query, "error_description").filter(|said| !said.is_empty()) {
                Some(said) => format!("the sign-in was refused: {error} ({said})"),
                None => format!("the sign-in was refused: {error}"),
            }
        });
        let (status, said, answer) = match (query_value(query, "code"), refused) {
            _ if path != self.path => ("404 Not Found", "Callback route not found.".into(), None),
            _ if query_value(query, "state").as_deref() != Some(&self.state) => {
                ("400 Bad Request", "State mismatch.".into(), None)
            }
            (_, Some(refused)) => {
                let said = format!("Scramjet: {refused}.");
                ("200 OK", said, Some(Err(refused)))
            }
            (Some(code), None) if !code.is_empty() => ("200 OK", self.done.clone(), Some(Ok(code))),
            _ => (
                "400 Bad Request",
                "Missing authorization code.".into(),
                None,
            ),
        };
        let said = said.replace('&', "&amp;").replace('<', "&lt;");
        let page = format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><title>Scramjet</title></head>\
             <body><p>{said}</p></body></html>"
        );
        let answer_page = format!(
            "HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\n\
             connection: close\r\n\r\n{page}",
            page.len()
        );
        let _ = connection.write_all(answer_page.as_bytes());
        answer
    }
}

/// Takes the tokens OpenAI's token endpoint answers `form` with, then lists the account's models
/// and saves the login and its models in `logins`, as `BrowserLogin::finish`.
fn signed_in(
    urls: &Urls,
    form: String,
    logins: &login::Logins,
    cancel: &AtomicBool,
) -> Result<Option<String>, String> {
    let credential = tokens(&urls.token, form, cancel)?;
    // Kept even when the list fails, which needs no new login to be read again.
    login::save(&logins.auth, PROVIDER, credential.clone())?;
    let kept = |error: String| match error == login::CANCELLED {
        true => "logged in, but the model list was cancelled: /login again for it".to_owned(),
        false => format!("logged in, but {error}"),
    };
    save_models(&credential, urls, logins, cancel).map_err(kept)
}

/// A device login under way, as `codex login --device-auth`
/// (`codex-rs/login/src/device_code_auth.rs`): the user enters `code` at `url`, on any machine,
/// while `finish` asks OpenAI whether it was entered. No local port is needed.
pub struct DeviceLogin {
    pub url: String,
    pub code: String,
    device_auth_id: String,
    interval: Duration,
    urls: Urls,
}

/// How long a device code lasts, as Codex waits for it.
const DEVICE_WAIT: Duration = Duration::from_secs(15 * 60);

impl DeviceLogin {
    pub fn start() -> Result<Self, String> {
        Self::start_at(Urls::default())
    }

    pub(super) fn start_at(urls: Urls) -> Result<Self, String> {
        let url = format!("{}/api/accounts/deviceauth/usercode", urls.issuer);
        let body = json!({"client_id": CLIENT_ID}).to_string().into_bytes();
        let headers = [("Accept", "application/json")];
        let fetched = login::blocking(client::fetch(
            PROVIDER,
            "POST",
            &url,
            &headers,
            Some(("application/json", body)),
        ))
        .map_err(|failure| failure.message)?;
        if fetched.status == 404 {
            return Err("OpenAI offers no device code sign-in here (HTTP 404)".to_owned());
        }
        let answer = login::answer(fetched, "OpenAI's device code endpoint")?;
        let code = answer["user_code"].as_str().or(answer["usercode"].as_str());
        let (Some(id), Some(code)) = (answer["device_auth_id"].as_str(), code) else {
            return Err(format!(
                "OpenAI's device code answer lacks a field: {answer}"
            ));
        };
        // Codex reads the interval as a number in a string.
        let interval = match &answer["interval"] {
            Value::String(text) => text.trim().parse::<f64>().ok(),
            other => other.as_f64(),
        };
        Ok(Self {
            url: format!("{}/codex/device", urls.issuer),
            code: code.to_owned(),
            device_auth_id: id.to_owned(),
            interval: Duration::from_secs_f64(interval.unwrap_or(5.0).clamp(1.0, 60.0)),
            urls,
        })
    }

    /// Waits for the user to enter the code, then takes the tokens and saves the login and its
    /// models as `BrowserLogin::finish`. `cancel` stops it.
    pub fn finish(
        self,
        logins: &login::Logins,
        cancel: &AtomicBool,
    ) -> Result<Option<String>, String> {
        let answer = self.wait(cancel)?;
        let field = |name: &str| answer[name].as_str().filter(|text| !text.is_empty());
        let (Some(code), Some(verifier)) = (field("authorization_code"), field("code_verifier"))
        else {
            return Err("OpenAI's device sign-in answer lacks its code or verifier".to_owned());
        };
        let redirect = format!("{}/deviceauth/callback", self.urls.issuer);
        let form = form(&[
            ("grant_type", "authorization_code"),
            ("client_id", CLIENT_ID),
            ("code", code),
            ("code_verifier", verifier),
            ("redirect_uri", &redirect),
        ]);
        signed_in(&self.urls, form, logins, cancel)
    }

    /// OpenAI's answer once the code is entered: it says 403 or 404 until then.
    fn wait(&self, cancel: &AtomicBool) -> Result<Value, String> {
        let url = format!("{}/api/accounts/deviceauth/token", self.urls.issuer);
        let body = json!({"device_auth_id": self.device_auth_id, "user_code": self.code});
        let body = body.to_string().into_bytes();
        let headers = [("Accept", "application/json")];
        let until = std::time::Instant::now() + DEVICE_WAIT;
        loop {
            let asked = client::fetch(
                PROVIDER,
                "POST",
                &url,
                &headers,
                Some(("application/json", body.clone())),
            );
            let fetched = cancellable(cancel, asked).map_err(|failure: Failure| failure.message)?;
            if !matches!(fetched.status, 403 | 404) {
                return login::answer(fetched, "OpenAI's device sign-in");
            }
            let wake = std::time::Instant::now() + self.interval;
            if wake > until {
                return Err("the code expired before it was entered".to_owned());
            }
            while std::time::Instant::now() < wake {
                if cancel.load(Ordering::Relaxed) {
                    return Err(login::CANCELLED.to_owned());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

/// Saves the models ChatGPT lists for the login `credential`, in place of those listed before,
/// asked for as Codex's current release asks; with a warning when npm, out of reach, left them
/// asked for as the release known last.
fn save_models(
    credential: &Value,
    urls: &Urls,
    logins: &login::Logins,
    cancel: &AtomicBool,
) -> Result<Option<String>, String> {
    let path = logins.listed(PROVIDER);
    let before = std::fs::read(&path).ok();
    let before = before.and_then(|text| serde_json::from_slice::<Value>(&text).ok());
    let (release, warning) = match codex_release(&urls.release, cancel) {
        Ok(release) => (release, None),
        Err(error) if error == login::CANCELLED => return Err(error),
        Err(error) => match before.as_ref().and_then(|list| list["release"].as_str()) {
            Some(known) => {
                let warning = format!(
                    "{error}; ChatGPT's models are those it lists for Codex {known}, the release \
                     known last"
                );
                (known.to_owned(), Some(warning))
            }
            None => return Err(error),
        },
    };
    let models = models(credential, &urls.api, &release, cancel)?;
    let list = json!({"fetched": login::now_ms(), "release": release, "models": models});
    login::save_list(&path, &list)?;
    Ok(warning)
}

/// Reads again the models ChatGPT lists for the login saved in `logins`, as `save_models`.
pub(super) fn relist(logins: &login::Logins) -> Result<Option<String>, String> {
    relist_at(logins, &Urls::default())
}

fn relist_at(logins: &login::Logins, urls: &Urls) -> Result<Option<String>, String> {
    login::access(&logins.auth, PROVIDER, None)?;
    let credential = login::saved(&logins.auth)?.remove(PROVIDER);
    let credential = credential.ok_or("not logged in to ChatGPT (/login)")?;
    save_models(&credential, urls, logins, &AtomicBool::new(false))
}

/// The access token renewed with the refresh token `credential` keeps.
pub(super) fn refresh(credential: &Value) -> Result<Value, Failure> {
    refresh_at(&Urls::default().token, credential)
}

fn refresh_at(url: &str, credential: &Value) -> Result<Value, Failure> {
    let refresh = credential["refresh"]
        .as_str()
        .filter(|token| !token.is_empty());
    let refresh = refresh.ok_or_else(|| {
        Failure::from("the ChatGPT login keeps no refresh token: /login again".to_owned())
    })?;
    let form = form(&[
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh),
        ("client_id", CLIENT_ID),
    ]);
    tokens(url, form, &AtomicBool::new(false)).map_err(|failure| Failure {
        message: format!(
            "{} (renewing the ChatGPT token; /login if it goes on)",
            failure.message
        ),
        ..failure
    })
}

/// The credential OpenAI's token endpoint at `url` answers `form` with, in Scramjet's format.
fn tokens(url: &str, form: String, cancel: &AtomicBool) -> Result<Value, Failure> {
    let headers = [("Accept", "application/json")];
    let body = Some(("application/x-www-form-urlencoded", form.into_bytes()));
    let fetched = cancellable(cancel, client::fetch(PROVIDER, "POST", url, &headers, body));
    let answer = login::renewal(fetched, "OpenAI's token endpoint")?;
    let access = answer["access_token"].as_str();
    let (Some(access), Some(refresh), Some(seconds)) = (
        access,
        answer["refresh_token"].as_str(),
        answer["expires_in"].as_f64(),
    ) else {
        return Err("OpenAI's token answer lacks a token or its expiry"
            .to_owned()
            .into());
    };
    let account = account_id(access).ok_or_else(|| {
        Failure::from("OpenAI's access token names no ChatGPT account".to_owned())
    })?;
    Ok(json!({
        "type": "oauth",
        "access": access,
        "refresh": refresh,
        "expires": login::now_ms() + seconds * 1000.0,
        "accountId": account,
    }))
}

/// The models ChatGPT's backend at `api` lists for the account, asked for as Codex's `release`
/// asks, with what is used of each.
fn models(
    credential: &Value,
    api: &str,
    release: &str,
    cancel: &AtomicBool,
) -> Result<Vec<Value>, String> {
    let token = credential["access"].as_str().unwrap_or_default();
    let account = credential["accountId"].as_str().unwrap_or_default();
    let (authorization, agent) = (format!("Bearer {token}"), user_agent(CODEX, release));
    let headers = [
        ("Accept", "application/json"),
        ("Authorization", authorization.as_str()),
        ("chatgpt-account-id", account),
        ("originator", CODEX),
        ("User-Agent", agent.as_str()),
    ];
    let url = format!("{api}/codex/models?client_version={release}");
    let fetched = cancellable(cancel, client::fetch(PROVIDER, "GET", &url, &headers, None))?;
    let listed = login::answer(fetched, "ChatGPT's model list")?;
    let models = listed["models"].as_array();
    let models = models.ok_or("ChatGPT's model list has no models field")?;
    let kept = models.iter().map(|model| {
        let fields = LISTED_FIELDS.iter().filter_map(|field| {
            let value = model.get(*field)?;
            Some((field.to_string(), value.clone()))
        });
        Value::Object(fields.collect())
    });
    Ok(kept.collect())
}

/// Codex's current release (`0.166.0`), as npm's record at `url` names it.
fn codex_release(url: &str, cancel: &AtomicBool) -> Result<String, String> {
    let headers = [("Accept", "application/json")];
    let fetched = cancellable(cancel, client::fetch(PROVIDER, "GET", url, &headers, None))?;
    let record = login::answer(fetched, "npm's record of Codex")?;
    let version = record["version"].as_str().unwrap_or_default();
    let parts: Vec<&str> = version.split('.').collect();
    match parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    {
        true => Ok(version.to_owned()),
        false => Err(format!("npm names no release of Codex: {version:?}")),
    }
}

/// The provider the models a login `listed` make, as a `models.json` entry: Codex's backend with
/// the headers Scramjet's requests carry, and the models Codex's own picker offers.
pub(super) fn entry(listed: &Value) -> Value {
    let models: Vec<Value> = (listed["models"].as_array().into_iter().flatten())
        .filter_map(model)
        .collect();
    json!({
        "baseUrl": BASE_URL,
        "api": "openai-codex-responses",
        "headers": {
            "originator": ORIGINATOR,
            "User-Agent": user_agent("scramjet", env!("CARGO_PKG_VERSION")),
            "OpenAI-Beta": "responses=experimental",
        },
        "models": models,
    })
}

/// A model the backend listed, as a `models.json` model; `None` for one Codex's picker hides
/// (its reviews' model, models held back). Its window is the most the backend allows, as
/// Scramjet's catalog gives it, rather than Codex's default.
fn model(listed: &Value) -> Option<Value> {
    let id = listed["slug"].as_str().filter(|id| !id.is_empty())?;
    if listed["visibility"]
        .as_str()
        .is_some_and(|shown| shown != "list")
    {
        return None;
    }
    let efforts: Vec<&str> = (listed["supported_reasoning_levels"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|level| level["effort"].as_str())
        .collect();
    // Codex takes a model that says nothing of its input to take images.
    let images = (listed["input_modalities"].as_array())
        .is_none_or(|kinds| kinds.iter().any(|kind| kind == "image"));
    let number = |value: &Value| value.as_u64().filter(|n| *n > 0);
    let window =
        number(&listed["max_context_window"]).or_else(|| number(&listed["context_window"]));
    let mut entry = json!({
        "id": id,
        "reasoning": !efforts.is_empty(),
        "input": match images {
            true => json!(["text", "image"]),
            false => json!(["text"]),
        },
    });
    if let Some(name) = listed["display_name"].as_str() {
        entry["name"] = json!(name);
    }
    if let Some(window) = window {
        entry["contextWindow"] = json!(window);
    }
    if !efforts.is_empty() {
        entry["thinkingLevelMap"] = super::providers::level_map(&efforts);
    }
    Some(entry)
}

/// Where a request to Codex's backend at `base` (a base URL's path) goes, as Scramjet's
/// client resolves it: `{base}/codex/responses`, unless `base` ends with either part.
pub(super) fn path(base: &str) -> String {
    let base = base.trim_end_matches('/');
    match () {
        _ if base.ends_with("/codex/responses") => base.to_owned(),
        _ if base.ends_with("/codex") => format!("{base}/responses"),
        _ => format!("{base}/codex/responses"),
    }
}

/// `request` as Codex's backend takes it, as Scramjet's client sends it: without an output
/// limit, which Codex's own client never sets, and asking for short text.
pub(super) fn body(request: &Value) -> Value {
    let mut body = request.clone();
    if let Some(object) = body.as_object_mut() {
        object.remove("max_output_tokens");
    }
    body["text"] = json!({"verbosity": "low"});
    body
}

/// The headers a request to Codex's backend carries besides its route's, as Scramjet's: the
/// account its token `token` names, and the session.
pub(super) fn request_headers(
    token: &str,
    request: &Value,
) -> Result<Vec<(&'static str, String)>, String> {
    let account = account_id(token).ok_or("the ChatGPT token names no account: /login again")?;
    let mut headers = vec![("chatgpt-account-id", account)];
    if let Some(session) = request["prompt_cache_key"].as_str() {
        headers.push(("session_id", session.to_owned()));
        headers.push(("x-client-request-id", session.to_owned()));
    }
    Ok(headers)
}

/// What an error answer says of a ChatGPT usage limit, as Scramjet words it; `None` for any
/// other answer. Waiting a few seconds does not lift it.
pub(super) fn usage_limit(text: &str) -> Option<String> {
    let answer: Value = serde_json::from_str(text).ok()?;
    let error = &answer["error"];
    let code = error["code"].as_str().or(error["type"].as_str())?;
    let limits = [
        "usage_limit_reached",
        "usage_not_included",
        "insufficient_quota",
        "billing_hard_limit_reached",
    ];
    if !limits.contains(&code) {
        return None;
    }
    let plan = (error["plan_type"].as_str()).map_or_else(String::new, |plan| {
        format!(" ({} plan)", plan.to_lowercase())
    });
    let when = error["resets_at"].as_f64().map_or_else(String::new, |at| {
        let minutes = ((at * 1000.0 - login::now_ms()) / 60_000.0)
            .round()
            .max(0.0);
        format!(" Try again in ~{minutes} min.")
    });
    Some(format!(
        "You have hit your ChatGPT usage limit{plan}.{when}"
    ))
}

/// The ChatGPT account an access token names, from its claims.
pub(super) fn account_id(token: &str) -> Option<String> {
    let parts: Vec<&str> = token.split('.').collect();
    let [_, payload, _] = parts[..] else {
        return None;
    };
    let claims: Value = serde_json::from_slice(&decode_base64(payload)?).ok()?;
    let account = claims[CLAIM]["chatgpt_account_id"].as_str();
    account.filter(|id| !id.is_empty()).map(str::to_owned)
}

/// What client `name` at `version` says it is, as Codex's own says it.
fn user_agent(name: &str, version: &str) -> String {
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease");
    let release = release.map_or_else(|_| String::new(), |release| format!(" {}", release.trim()));
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    format!("{name}/{version} ({os}{release}; {arch})")
}

/// `future`, unless `cancel` is set first.
pub(super) fn cancellable<T, E: From<String>>(
    cancel: &AtomicBool,
    future: impl Future<Output = Result<T, E>>,
) -> Result<T, E> {
    login::blocking(async {
        tokio::select! {
            biased;
            () = client::cancelled(cancel) => Err(E::from(login::CANCELLED.to_owned())),
            done = future => done,
        }
    })
}

/// The code and state in what the user pasted.
pub(super) fn parse_pasted(text: &str) -> (Option<String>, Option<String>) {
    let text = text.trim();
    if text.is_empty() {
        return (None, None);
    }
    // An address, also without its scheme (`localhost:1455/…`), or its query (`?code=…`).
    if text.contains("://") || text.contains('?') {
        let query = text.split_once('?').map_or("", |(_, query)| query);
        let query = query.split('#').next().unwrap_or_default();
        return (query_value(query, "code"), query_value(query, "state"));
    }
    if let Some((code, state)) = text.split_once('#') {
        return (Some(code.to_owned()), Some(state.to_owned()));
    }
    if text.contains("code=") {
        return (query_value(text, "code"), query_value(text, "state"));
    }
    (Some(text.to_owned()), None)
}

/// The value of `name` in a URL's query.
pub(super) fn query_value(query: &str, name: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (decode(key) == name).then(|| decode(value))
    })
}

/// `pairs` as a form encodes them (`application/x-www-form-urlencoded`).
pub(super) fn form(pairs: &[(&str, &str)]) -> String {
    let pairs = pairs
        .iter()
        .map(|(key, value)| format!("{}={}", encode(key), encode(value)));
    pairs.collect::<Vec<_>>().join("&")
}

pub(super) fn encode(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => {
                encoded.push(byte as char)
            }
            b' ' => encoded.push('+'),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

pub(super) fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let hex = text
            .get(at + 1..at + 3)
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match (bytes[at], hex) {
            (b'%', Some(byte)) => {
                decoded.push(byte);
                at += 3;
                continue;
            }
            (b'+', _) => decoded.push(b' '),
            (byte, _) => decoded.push(byte),
        }
        at += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

pub(super) fn random(count: usize) -> Result<Vec<u8>, String> {
    let mut bytes = vec![0; count];
    getrandom::getrandom(&mut bytes)
        .map_err(|error| format!("cannot get random bytes: {error}"))?;
    Ok(bytes)
}

const BASE64URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// `bytes` in base64url without padding, as PKCE takes them.
pub(super) fn base64url(bytes: &[u8]) -> String {
    let mut text = String::new();
    for chunk in bytes.chunks(3) {
        let bits = chunk
            .iter()
            .fold(0u32, |bits, byte| bits << 8 | u32::from(*byte));
        let bits = bits << (8 * (3 - chunk.len()));
        for index in 0..=chunk.len() {
            text.push(BASE64URL[(bits >> (18 - 6 * index) & 63) as usize] as char);
        }
    }
    text
}

#[cfg(test)]
mod tests;
