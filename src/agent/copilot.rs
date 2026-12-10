//! GitHub Copilot, as Scramjet logs in to it (`packages/ai/src/utils/oauth/github-copilot.ts`):
//! GitHub's device login gives a GitHub token, kept as the credential's `refresh`, which buys
//! Copilot tokens of half an hour, kept as its `access`; requests carry the Copilot token and
//! go to the host the token names. The login also saves the models Copilot lists for the
//! account (`GET /models`, as VS Code's Copilot reads them), which become the provider's.

use super::client::{self, Failure};
use super::login;
use serde_json::{Value, json};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

/// The provider's name, in `auth.json` and as a provider.
pub const PROVIDER: &str = "github-copilot";
/// VS Code's Copilot client, as Scramjet and other open clients log in.
const CLIENT_ID: &str = "Iv1.b507a08c87ecfe98";
/// What Scramjet says of itself to GitHub and to Copilot.
const USER_AGENT: (&str, &str) = (
    "User-Agent",
    concat!("scramjet/", env!("CARGO_PKG_VERSION")),
);
/// The editor Copilot's API is told it serves, since it refuses one it does not know (`unknown
/// Editor-Version header for IDE auth`) and a request without (live, 2026-11-05). GitHub sells
/// its tokens without it.
const EDITOR: (&str, &str) = ("Editor-Version", "vscode/1.107.0");
/// The version of Copilot's API asked for, as Scramjet's models ask.
const API_VERSION: (&str, &str) = ("X-GitHub-Api-Version", "2026-06-01");
/// Copilot's API for a GitHub.com account, unless its token names another host.
pub(super) const DEFAULT_HOST: &str = "api.individual.githubcopilot.com";
/// A Copilot token is taken as expired this long before it does.
const EARLY: f64 = 5.0 * 60.0 * 1000.0;
/// The least time between two asks whether the code was entered.
#[cfg(not(test))]
const MIN_INTERVAL: f64 = 1.0;
#[cfg(test)]
const MIN_INTERVAL: f64 = 0.01;

/// Where a GitHub's login goes: github.com's or an Enterprise server's.
#[derive(Clone, Debug)]
pub(super) struct Urls {
    device: String,
    token: String,
    copilot: String,
    /// Copilot's API, in place of the host its token names.
    api: Option<String>,
}

impl Urls {
    fn of(domain: &str) -> Self {
        Self {
            device: format!("https://{domain}/login/device/code"),
            token: format!("https://{domain}/login/oauth/access_token"),
            copilot: format!("https://api.{domain}/copilot_internal/v2/token"),
            api: None,
        }
    }
}

/// A device login under way: the user enters `code` at `url` while `finish` waits for it.
pub struct DeviceLogin {
    pub url: String,
    pub code: String,
    device_code: String,
    interval: Duration,
    expires: Instant,
    urls: Urls,
    /// The Enterprise server's domain; none for github.com.
    enterprise: Option<String>,
}

/// The domain an Enterprise URL or domain names, as Scramjet's `normalizeDomain`; `None` for an
/// empty text, which means github.com.
pub fn enterprise_domain(typed: &str) -> Result<Option<String>, String> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Ok(None);
    }
    let rest = typed.split_once("://").map_or(typed, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or_default();
    let host = host
        .split(':')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let valid = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '.';
    match !host.is_empty() && host.chars().all(valid) && !host.starts_with('.') {
        true => Ok(Some(host)),
        false => Err(format!("{typed} is not a GitHub Enterprise URL or domain")),
    }
}

impl DeviceLogin {
    /// Asks GitHub (github.com, or the Enterprise server `enterprise`) for a code to enter.
    pub fn start(enterprise: Option<String>) -> Result<Self, String> {
        let urls = Urls::of(enterprise.as_deref().unwrap_or("github.com"));
        Self::start_at(urls, enterprise)
    }

    pub(super) fn start_at(urls: Urls, enterprise: Option<String>) -> Result<Self, String> {
        let form = format!("client_id={CLIENT_ID}&scope=read:user");
        let answer = login::blocking(post_form(&urls.device, form))?;
        let field = |name: &str| answer[name].as_str().map(str::to_owned);
        let number = |name: &str| answer[name].as_f64().filter(|n| *n >= 0.0);
        match (
            field("device_code"),
            field("user_code"),
            field("verification_uri"),
            number("interval"),
            number("expires_in"),
        ) {
            (Some(device_code), Some(code), Some(url), Some(interval), Some(expires)) => Ok(Self {
                url,
                code,
                device_code,
                interval: Duration::from_secs_f64(interval.max(MIN_INTERVAL)),
                expires: Instant::now() + Duration::from_secs_f64(expires),
                urls,
                enterprise,
            }),
            _ => Err(format!(
                "GitHub's device code answer lacks a field: {answer}"
            )),
        }
    }

    /// Waits for the user to enter the code, as often as GitHub allows asking, then buys a Copilot
    /// token with the GitHub token, enables the models that need it and saves the login and its
    /// models in `logins`. `cancel` stops it.
    pub fn finish(self, logins: &login::Logins, cancel: &AtomicBool) -> Result<(), String> {
        let github = self.wait(cancel)?;
        let credential = buy(&self.urls.copilot, &github, self.enterprise.as_deref())?;
        save_models(&credential, self.urls.api.as_deref(), logins)?;
        login::save(&logins.auth, PROVIDER, credential)
    }

    /// The GitHub token, once the user entered the code; Scramjet's polling, a fifth slower than
    /// GitHub's interval, and two fifths slower after a `slow_down`.
    fn wait(&self, cancel: &AtomicBool) -> Result<String, String> {
        let form = format!(
            "client_id={CLIENT_ID}&device_code={}&grant_type=urn:ietf:params:oauth:grant-type:device_code",
            self.device_code
        );
        let (mut interval, mut factor, mut slowed) = (self.interval, 1.2, false);
        loop {
            let wait = interval.mul_f64(factor);
            let left = self.expires.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(match slowed {
                    true => "the code expired after GitHub asked to slow down, which a clock \
                             running behind (common in WSL and virtual machines) causes: sync it \
                             and try again"
                        .to_owned(),
                    false => "the code expired before it was entered".to_owned(),
                });
            }
            let until = Instant::now() + wait.min(left);
            while Instant::now() < until {
                if cancel.load(Ordering::Relaxed) {
                    return Err(login::CANCELLED.to_owned());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            let answer = login::blocking(async {
                tokio::select! {
                    biased;
                    () = client::cancelled(cancel) => Err(login::CANCELLED.to_owned()),
                    answer = post_form(&self.urls.token, form.clone()) => answer,
                }
            })?;
            if let Some(token) = answer["access_token"].as_str() {
                return Ok(token.to_owned());
            }
            match answer["error"].as_str() {
                Some("authorization_pending") => {}
                Some("slow_down") => {
                    slowed = true;
                    factor = 1.4;
                    interval = match answer["interval"].as_f64().filter(|n| *n > 0.0) {
                        Some(seconds) => Duration::from_secs_f64(seconds),
                        None => interval + Duration::from_secs(5),
                    };
                }
                Some(error) => {
                    let said = answer["error_description"].as_str();
                    let said = said.map_or_else(String::new, |said| format!(": {said}"));
                    return Err(format!("GitHub refused the login: {error}{said}"));
                }
                None => return Err(format!("GitHub's answer has no token: {answer}")),
            }
        }
    }
}

/// Saves the models Copilot lists for the login `credential`, read at `api` or at the host its
/// token names, in place of those listed before.
fn save_models(
    credential: &Value,
    api: Option<&str>,
    logins: &login::Logins,
) -> Result<(), String> {
    let models = models(credential, api)?;
    let list = json!({"fetched": login::now_ms(), "data": models});
    login::save_list(&logins.listed(PROVIDER), &list)
}

/// Reads again the models Copilot lists for the login saved in `logins`.
pub(super) fn relist(logins: &login::Logins) -> Result<(), String> {
    relist_at(logins, None)
}

fn relist_at(logins: &login::Logins, api: Option<&str>) -> Result<(), String> {
    login::access(&logins.auth, PROVIDER, None)?;
    let credential = login::saved(&logins.auth)?.remove(PROVIDER);
    let credential = credential.ok_or("not logged in to GitHub Copilot (/login)")?;
    save_models(&credential, api, logins)
}

/// A Copilot token bought anew with the GitHub token `credential` keeps.
pub(super) fn refresh(credential: &Value) -> Result<Value, Failure> {
    let github = credential["refresh"]
        .as_str()
        .filter(|token| !token.is_empty());
    let github = github.ok_or_else(|| {
        Failure::from("the GitHub Copilot login keeps no GitHub token: /login again".to_owned())
    })?;
    let enterprise = credential["enterpriseUrl"].as_str();
    let domain = enterprise.unwrap_or("github.com");
    buy(&Urls::of(domain).copilot, github, enterprise).map_err(|failure| Failure {
        message: format!(
            "{} (renewing the Copilot token; /login if it goes on)",
            failure.message
        ),
        ..failure
    })
}

/// The credential of a Copilot token bought with `github`, the GitHub token.
fn buy(url: &str, github: &str, enterprise: Option<&str>) -> Result<Value, Failure> {
    let authorization = format!("Bearer {github}");
    let mut headers = vec![("Accept", "application/json"), USER_AGENT];
    headers.push(("Authorization", &authorization));
    let fetched = login::blocking(client::fetch(PROVIDER, "GET", url, &headers, None));
    let answer = login::renewal(fetched, "GitHub's Copilot token")?;
    let (Some(token), Some(expires)) = (answer["token"].as_str(), answer["expires_at"].as_f64())
    else {
        let lacking = "GitHub's Copilot token answer lacks the token or its expiry";
        return Err(lacking.to_owned().into());
    };
    let mut credential = json!({
        "type": "oauth",
        "refresh": github,
        "access": token,
        "expires": expires * 1000.0 - EARLY,
    });
    if let Some(enterprise) = enterprise {
        credential["enterpriseUrl"] = json!(enterprise);
    }
    Ok(credential)
}

/// The chat models Copilot lists for the account, each enabled when it is not yet, as Scramjet
/// does after a login, which accepts the terms of those (Claude, Grok) that ask for it; but those
/// disabled, as the user or their organization can in Copilot's settings.
fn models(credential: &Value, api: Option<&str>) -> Result<Vec<Value>, String> {
    let token = credential["access"].as_str().unwrap_or_default();
    let base = match api {
        Some(api) => api.to_owned(),
        None => format!(
            "https://{}",
            host(token, credential["enterpriseUrl"].as_str())
        ),
    };
    let authorization = format!("Bearer {token}");
    let mut headers = vec![
        ("Accept", "application/json"),
        USER_AGENT,
        EDITOR,
        API_VERSION,
    ];
    headers.push(("Authorization", &authorization));
    let url = format!("{base}/models");
    let listed = login::blocking(client::fetch(PROVIDER, "GET", &url, &headers, None))?;
    let listed = login::answer(listed, "Copilot's model list")?;
    let mut models = match listed["data"].as_array() {
        Some(models) => models.clone(),
        None => return Err(format!("Copilot's model list has no data: {listed}")),
    };
    models.retain(|model| model["capabilities"]["type"] == "chat");
    let mut policy = headers.clone();
    policy.extend([
        ("openai-intent", "chat-policy"),
        ("x-interaction-type", "chat-policy"),
    ]);
    for model in &mut models {
        let state = model["policy"]["state"].as_str();
        let (Some(id), Some(state)) = (model["id"].as_str(), state) else {
            continue;
        };
        if state == "enabled" || state == "disabled" {
            continue;
        }
        let url = format!("{base}/models/{id}/policy");
        let body = Some(("application/json", br#"{"state":"enabled"}"#.to_vec()));
        let enabled = login::blocking(client::fetch(PROVIDER, "POST", &url, &policy, body));
        if enabled.is_ok_and(|enabled| (200..300).contains(&enabled.status)) {
            model["policy"]["state"] = json!("enabled");
        }
    }
    Ok(models)
}

/// The provider the models a login `listed` make, as a `models.json` entry: those that take
/// tools and are enabled, with the protocol each speaks (Messages, else Responses, else Chat
/// Completions), its limits, images and effort levels.
pub(super) fn entry(credential: &Value, listed: &Value) -> Value {
    let token = credential["access"].as_str().unwrap_or_default();
    let headers: serde_json::Map<String, Value> = ([USER_AGENT, EDITOR, API_VERSION].iter())
        .map(|(name, value)| (name.to_string(), json!(value)))
        .collect();
    let models: Vec<Value> = (listed["data"].as_array().into_iter().flatten())
        .filter_map(model)
        .collect();
    json!({
        "baseUrl": format!("https://{}", host(token, credential["enterpriseUrl"].as_str())),
        "headers": headers,
        "models": models,
    })
}

/// A model Copilot listed, as a `models.json` model; `None` for one a coding agent cannot use,
/// or that Copilot's own model picker does not offer (older versions kept for its own uses).
fn model(listed: &Value) -> Option<Value> {
    let id = listed["id"].as_str()?;
    let capabilities = &listed["capabilities"];
    let (supports, limits) = (&capabilities["supports"], &capabilities["limits"]);
    let disabled = listed["policy"]["state"]
        .as_str()
        .is_some_and(|state| state != "enabled");
    let unlisted = listed["model_picker_enabled"] == false;
    if capabilities["type"] != "chat" || supports["tool_calls"] != true || disabled || unlisted {
        return None;
    }
    let endpoints: Vec<&str> = (listed["supported_endpoints"]
        .as_array()
        .into_iter()
        .flatten())
    .filter_map(Value::as_str)
    .collect();
    let api = match () {
        _ if endpoints.contains(&"/v1/messages") => "anthropic-messages",
        _ if endpoints.contains(&"/responses") => "openai-responses",
        _ if endpoints.is_empty() || endpoints.contains(&"/chat/completions") => {
            "openai-completions"
        }
        _ => return None,
    };
    let number = |value: &Value| value.as_u64().filter(|n| *n > 0);
    let output = number(&limits["max_output_tokens"]);
    let window = number(&limits["max_context_window_tokens"]).or_else(|| {
        let prompt = number(&limits["max_prompt_tokens"])?;
        Some(prompt + output.unwrap_or(0))
    });
    let efforts: Vec<&str> = (supports["reasoning_effort"]
        .as_array()
        .into_iter()
        .flatten())
    .filter_map(Value::as_str)
    .collect();
    let thinks = supports["thinking"] == true || supports["adaptive_thinking"] == true;
    let reasoning = !efforts.is_empty() || thinks;
    let mut entry = json!({
        "id": id,
        "api": api,
        "reasoning": reasoning,
        "input": match supports["vision"] == true {
            true => json!(["text", "image"]),
            false => json!(["text"]),
        },
    });
    if let Some(name) = listed["name"].as_str() {
        entry["name"] = json!(name);
    }
    if let Some(window) = window {
        entry["contextWindow"] = json!(window);
    }
    if let Some(output) = output {
        entry["maxTokens"] = json!(output);
    }
    let prompt = number(&limits["max_prompt_tokens"]);
    if let Some(prompt) = prompt.filter(|prompt| window.is_some_and(|window| *prompt < window)) {
        entry["maxInputTokens"] = json!(prompt);
    }
    if let Some(cost) = cost(
        &listed["billing"]["token_prices"],
        api == "anthropic-messages",
    ) {
        entry["cost"] = cost;
    }
    // The levels it lists, each sent as it is; with none listed, Scramjet's ordinary ones.
    if !efforts.is_empty() {
        entry["thinkingLevelMap"] = super::providers::level_map(&efforts);
    }
    Some(entry)
}

/// Copilot's `token_prices` (cents per `batch_size` tokens; nothing to pay when that is 0) as
/// Scramjet's `cost` (dollars per million), the long context's rates above the default tier's
/// `context_max`. Messages requests ask for an hour's caching, which its own price has.
fn cost(prices: &Value, messages: bool) -> Option<Value> {
    let batch = prices["batch_size"].as_f64()?;
    let rate = |cents: &Value| {
        let cents = cents.as_f64()?;
        Some(match batch > 0.0 {
            true => cents / 100.0 * 1_000_000.0 / batch,
            false => 0.0,
        })
    };
    let rates = |tier: &Value| {
        let write = match messages {
            true => tier
                .get("cache_write_1h_price")
                .unwrap_or(&tier["cache_write_price"]),
            false => &tier["cache_write_price"],
        };
        let mut rates = serde_json::Map::new();
        for (name, cents) in [
            ("input", &tier["input_price"]),
            ("output", &tier["output_price"]),
            ("cacheRead", &tier["cache_price"]),
            ("cacheWrite", write),
        ] {
            if let Some(rate) = rate(cents) {
                rates.insert(name.into(), json!(rate));
            }
        }
        Value::Object(rates)
    };
    let default = &prices["default"];
    if !default.is_object() {
        return None;
    }
    let mut cost = rates(default);
    let long = &prices["long_context"];
    if let (Some(above), true) = (default["context_max"].as_u64(), long.is_object()) {
        let mut long = rates(long);
        long["above"] = json!(above);
        cost["longContext"] = long;
    }
    Some(cost)
}

/// The headers a request to Copilot carries besides its route's, as Scramjet's: whether the user
/// asked for it (a turn's step after a user message) or the agent did (after a tool's result, or
/// a summary's or subagent's request, as VS Code's Copilot marks those), which Copilot bills
/// differently, and whether it holds images.
pub(super) fn request_headers(request: &Value, replying: bool) -> Vec<(&'static str, String)> {
    let input = request["input"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let user = replying
        && input.last().is_some_and(|item| {
            item["role"] == "user" && (item.get("type").is_none() || item["type"] == "message")
        });
    let mut headers = vec![
        (
            "x-initiator",
            if user { "user" } else { "agent" }.to_owned(),
        ),
        ("openai-intent", "conversation-edits".to_owned()),
    ];
    if input.iter().any(|item| super::tools::item_images(item) > 0) {
        headers.push(("copilot-vision-request", "true".to_owned()));
    }
    headers
}

/// The host a Copilot token's requests go to: its `proxy-ep`'s, `proxy.` made `api.`; else an
/// Enterprise server's Copilot API, else the default.
pub(super) fn host(token: &str, enterprise: Option<&str>) -> String {
    let named = (token.split(';'))
        .find_map(|part| part.strip_prefix("proxy-ep="))
        .filter(|host| !host.is_empty());
    match (named, enterprise) {
        (Some(host), _) => match host.strip_prefix("proxy.") {
            Some(rest) => format!("api.{rest}"),
            None => host.to_owned(),
        },
        (None, Some(domain)) => format!("copilot-api.{domain}"),
        (None, None) => DEFAULT_HOST.to_owned(),
    }
}

async fn post_form(url: &str, form: String) -> Result<Value, String> {
    let headers = [("Accept", "application/json"), USER_AGENT];
    let body = Some(("application/x-www-form-urlencoded", form.into_bytes()));
    login::answer(
        client::fetch(PROVIDER, "POST", url, &headers, body).await?,
        "GitHub",
    )
}

#[cfg(test)]
mod tests;
