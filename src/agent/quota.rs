//! What is left of a subscription's quota, as its responses' headers report it, kept for each
//! provider's latest response across sessions in `$XDG_STATE_HOME/scramjet/quota.json`, for
//! `/usage`. ChatGPT's (Codex) backend sends `x-codex-primary-*` and `x-codex-secondary-*`, a
//! model's own limits under other names (`x-<id>-primary-*`) and `x-codex-credits-*`, read as
//! Codex reads them (`codex-rs/codex-api/src/rate_limits.rs`); GitHub Copilot's sends
//! `x-quota-snapshot-*` and `x-usage-ratelimit-*`, read as VS Code's Copilot extension (0.66.0)
//! reads them.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    fs::File,
    io,
    path::{Path, PathBuf},
};

/// One limit's window: the share of it used, how long it is and when it starts again.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Window {
    /// The limit it belongs to where a provider has several (Codex's for a model).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<String>,
    /// What the limit is called where its length does not say (Copilot's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub used_percent: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_minutes: Option<i64>,
    /// In seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<i64>,
    /// The requests it allows (Copilot's premium requests).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed: Option<u64>,
    /// The requests made past them, billed apart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub over: Option<f64>,
}

/// A provider's quota as one response reported it, its shorter windows first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Quota {
    /// When the response came, in milliseconds since 1970.
    pub observed_at: u64,
    pub windows: Vec<Window>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credits: Option<Credits>,
}

/// The credits an account has besides its windows (ChatGPT's).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Credits {
    pub unlimited: bool,
    /// As the provider wrote it; Codex shows it rounded, or `Available` without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub balance: Option<String>,
}

/// The quota a response's headers report, as `(name, value)` pairs with lower-case names; none
/// when they report none.
pub(super) fn from_headers(headers: &[(&str, &str)], observed_at: u64) -> Option<Quota> {
    let header =
        |name: &str| (headers.iter()).find_map(|(n, value)| (*n == name).then_some(*value));
    let credits = codex_credits(header);
    let mut windows = codex_windows(headers, header);
    if windows.is_empty() && credits.is_none() {
        windows = copilot_windows(header);
    }
    (!windows.is_empty() || credits.is_some()).then_some(Quota {
        observed_at,
        windows,
        credits,
    })
}

/// ChatGPT's shorter window (five hours) and its weekly one, then those of each other limit the
/// headers name (`x-<id>-primary-used-percent`), by id.
fn codex_windows<'a>(
    headers: &[(&str, &str)],
    header: impl Fn(&str) -> Option<&'a str>,
) -> Vec<Window> {
    let window = |prefix: &str, which: &str, limit: Option<&str>| {
        let value = |part: &str| header(&format!("{prefix}-{which}-{part}")).map(str::trim);
        let used_percent =
            (value("used-percent")?.parse::<f64>().ok()).filter(|percent| percent.is_finite())?;
        let window_minutes = value("window-minutes").and_then(|text| text.parse().ok());
        let resets_at = value("reset-at").and_then(|text| text.parse().ok());
        // Codex takes all three empty for no window.
        let some =
            used_percent != 0.0 || window_minutes.is_some_and(|m| m != 0) || resets_at.is_some();
        some.then(|| Window {
            limit: limit.map(str::to_owned),
            used_percent,
            window_minutes,
            resets_at,
            ..Window::default()
        })
    };
    let mut prefixes: Vec<&str> = (headers.iter())
        .filter_map(|(name, _)| name.strip_suffix("-primary-used-percent"))
        .filter(|prefix| prefix.starts_with("x-") && *prefix != "x-codex")
        .collect();
    prefixes.sort_unstable();
    prefixes.dedup();
    let mut windows: Vec<Window> = ["primary", "secondary"]
        .into_iter()
        .filter_map(|which| window("x-codex", which, None))
        .collect();
    for prefix in prefixes {
        let name = (header(&format!("{prefix}-limit-name")).map(str::trim))
            .filter(|name| !name.is_empty())
            .unwrap_or(&prefix[2..]);
        windows.extend(
            ["primary", "secondary"]
                .map(|which| window(prefix, which, Some(name)))
                .into_iter()
                .flatten(),
        );
    }
    windows
}

/// ChatGPT's credits, when the account has some or no limit to them.
fn codex_credits<'a>(header: impl Fn(&str) -> Option<&'a str>) -> Option<Credits> {
    let flag = |name: &str| match header(name)?.trim() {
        "1" => Some(true),
        "0" => Some(false),
        text if text.eq_ignore_ascii_case("true") => Some(true),
        text if text.eq_ignore_ascii_case("false") => Some(false),
        _ => None,
    };
    let has = flag("x-codex-credits-has-credits")?;
    let unlimited = flag("x-codex-credits-unlimited")?;
    let balance = (header("x-codex-credits-balance").map(str::trim))
        .filter(|balance| !balance.is_empty())
        .map(str::to_owned);
    (has || unlimited).then_some(Credits { unlimited, balance })
}

/// Copilot's session and weekly rate limits, then its monthly premium requests (a free plan's
/// chat requests where it has none).
fn copilot_windows<'a>(header: impl Fn(&str) -> Option<&'a str>) -> Vec<Window> {
    let window = |name: &str, header_name: &str| copilot_window(name, header(header_name)?);
    let premium = (window("Premium", "x-quota-snapshot-premium_models"))
        .or_else(|| window("Premium", "x-quota-snapshot-premium_interactions"));
    let premium = match premium {
        Some(premium) if premium.allowed.is_some() => Some(premium),
        premium => window("Chat", "x-quota-snapshot-chat").or(premium),
    };
    [
        window("Session", "x-usage-ratelimit-session"),
        window("Weekly", "x-usage-ratelimit-weekly"),
        premium,
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// One of Copilot's quota headers, a query string: `ent` the requests allowed (`-1` for no
/// limit), `rem` the share left in percent, `ov` the requests past them and `rst` when it starts
/// again. None for no limit.
fn copilot_window(name: &str, value: &str) -> Option<Window> {
    let fields: Vec<(String, String)> = (value.trim().split('&'))
        .filter_map(|field| {
            let (key, value) = field.split_once('=').unwrap_or((field, ""));
            Some((decoded(key)?, decoded(value)?))
        })
        .collect();
    let field = |key: &str| (fields.iter()).find_map(|(k, v)| (k == key).then_some(v.as_str()));
    let allowed: i64 = field("ent").map_or(Some(0), |text| text.parse().ok())?;
    if allowed == -1 {
        return None;
    }
    let left = (field("rem")?.parse::<f64>().ok()).filter(|left| left.is_finite())?;
    let over = (field("ov").and_then(|text| text.parse::<f64>().ok()))
        .filter(|over| over.is_finite() && *over > 0.0);
    Some(Window {
        name: Some(name.to_owned()),
        used_percent: 100.0 - left,
        resets_at: field("rst").and_then(utc_seconds),
        allowed: u64::try_from(allowed).ok().filter(|allowed| *allowed > 0),
        over,
        ..Window::default()
    })
}

/// A query string's part, with its `%XX` escapes and `+` for a space; none if not UTF-8.
fn decoded(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&byte, after)) = rest.split_first() {
        let hex = after
            .get(..2)
            .and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        match (byte, hex) {
            (b'%', Some(value)) => {
                bytes.push(value);
                rest = &after[2..];
                continue;
            }
            (b'+', _) => bytes.push(b' '),
            _ => bytes.push(byte),
        }
        rest = after;
    }
    String::from_utf8(bytes).ok()
}

/// Seconds since 1970 of an ISO 8601 date (`2026-12-01`, taken as UTC) or time
/// (`2026-12-01T00:00:00Z`, with fractions and an offset).
fn utc_seconds(text: &str) -> Option<i64> {
    let text = text.trim();
    let number = |range: std::ops::Range<usize>| -> Option<i64> {
        let part = text.get(range)?;
        part.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let dashes = text.get(4..5) == Some("-") && text.get(7..8) == Some("-");
    if !dashes || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let days = super::usage::civil_days(year as i32, month as i32, day as i32);
    let mut rest = &text[10..];
    let mut seconds = 0;
    if let Some(time) = rest.strip_prefix(['T', 't', ' ']) {
        let field = |range: std::ops::Range<usize>| -> Option<i64> {
            let part = time.get(range)?;
            part.bytes()
                .all(|b| b.is_ascii_digit())
                .then(|| part.parse().ok())?
        };
        let (hour, minute) = (field(0..2)?, field(3..5)?);
        if time.get(2..3) != Some(":") || hour > 23 || minute > 59 {
            return None;
        }
        let (second, mut after) = match time.get(5..6) {
            Some(":") => (field(6..8)?, &time[8..]),
            _ => (0, &time[5..]),
        };
        if let Some(fraction) = after.strip_prefix('.') {
            after = fraction.trim_start_matches(|c: char| c.is_ascii_digit());
        }
        seconds = hour * 3600 + minute * 60 + second;
        rest = after;
    }
    let offset = match rest {
        "" | "Z" | "z" => 0,
        _ => {
            let sign = match rest.get(..1)? {
                "+" => 1,
                "-" => -1,
                _ => return None,
            };
            let digits = rest[1..].replace(':', "");
            if digits.len() != 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let (hours, minutes): (i64, i64) =
                (digits[..2].parse().ok()?, digits[2..].parse().ok()?);
            sign * (hours * 3600 + minutes * 60)
        }
    };
    Some(days * 86_400 + seconds - offset)
}

/// Where the quotas are kept; nowhere in unit tests, which must leave the user's alone.
pub(super) fn path() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    Some(super::session::records_directory().ok()?.join("quota.json"))
}

/// Keeps the quota a response from `provider` reported, if any, as that provider's.
pub(super) fn keep(provider: &str, quota: Option<&Quota>) {
    let (Some(quota), Some(path)) = (quota, path()) else {
        return;
    };
    // The quota is only shown; a session goes on without it.
    let _ = record(&path, provider, quota);
}

/// The quotas a file keeps, by provider; none when it cannot be read.
fn kept(text: &[u8]) -> Map<String, Value> {
    match serde_json::from_slice::<Value>(text) {
        Ok(Value::Object(mut document)) => match document.remove("providers") {
            Some(Value::Object(providers)) => providers,
            _ => Map::new(),
        },
        _ => Map::new(),
    }
}

/// Keeps `quota` as `provider`'s in `path`, with the other providers' there, unless the file
/// keeps a later one.
pub(super) fn record(path: &Path, provider: &str, quota: &Quota) -> io::Result<()> {
    let directory = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(directory)?;
    // Another session's record between the read and the rename would be lost without it.
    let lock = File::create(path.with_extension("lock"))?;
    lock.lock()?;
    let mut providers = match std::fs::read(path) {
        Ok(text) => kept(&text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Map::new(),
        Err(error) => return Err(error),
    };
    let later = (providers.get(provider))
        .and_then(|kept| serde_json::from_value::<Quota>(kept.clone()).ok())
        .is_some_and(|kept| kept.observed_at > quota.observed_at);
    if later {
        return Ok(());
    }
    providers.insert(provider.to_owned(), serde_json::to_value(quota)?);
    let temporary = directory.join(format!(".quota.{}.tmp", std::process::id()));
    let text = serde_json::to_vec_pretty(&json!({"version": 1, "providers": providers}))?;
    std::fs::write(&temporary, text)
        .and_then(|()| std::fs::rename(&temporary, path))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&temporary);
        })
}

/// The quotas kept in the state directory, by provider: none when there are none, or the file
/// cannot be read.
pub fn read() -> Vec<(String, Quota)> {
    let text = path().and_then(|path| std::fs::read(path).ok());
    read_from(text.as_deref().unwrap_or_default())
}

fn read_from(text: &[u8]) -> Vec<(String, Quota)> {
    (kept(text).into_iter())
        .filter_map(|(provider, quota)| Some((provider, serde_json::from_value(quota).ok()?)))
        .collect()
}

#[cfg(test)]
mod tests;
