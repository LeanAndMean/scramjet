//! scramjet-rs's own credentials, which `/login` saves: `auth.json` in the settings' directory,
//! readable by its owner only and hidden from the agent's tools as other credential stores are
//! (`sandbox::Hidden`). It is in Scramjet's format: an object of the providers logged in to,
//! each `{"type": "oauth", "refresh", "access", "expires"}` (milliseconds since the epoch) with
//! what else its login keeps, or `{"type": "api_key", "key", "origins"}` for a provider of the
//! `models.json` files, whose requests to those servers carry that key in place of the one its
//! entry gives. A process changes it holding a lock on `auth.json.lock`, so that
//! two refreshing a token at once do not undo each other's, and reads it holding the lock shared.
//! It is written in place, as Scramjet writes its own: a sandbox hides it by mounting an empty
//! file over it, and a file renamed over that path would show in every sandbox already running.
//! A full disk leaves it as it was (`write_in_place`), and a token renewed then is held in memory
//! until there is room for it (`HELD`), so that requests go on.
//! What a login lists that is not secret, its models, is kept apart, in the state directory.
//! Besides its own, `/login` lists those packages' programs do (`program`).

mod program;

pub use program::{LoginProgram, Said};

use super::client::{Failure, Fetched};
use super::{codex, copilot};
use crate::os;
use serde_json::{Map, Value};
use std::{
    collections::BTreeMap,
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// The providers `/login` logs in to: their names, as providers and in `auth.json`, and what
/// the user knows them by, in the order Scramjet lists them.
pub const LOGINS: [(&str, &str); 2] = [
    (codex::PROVIDER, "ChatGPT Plus/Pro (Codex Subscription)"),
    (copilot::PROVIDER, "GitHub Copilot"),
];
/// What a login fails with when it was cancelled.
pub const CANCELLED: &str = "cancelled";

/// `$XDG_CONFIG_HOME/scramjet`, by default `~/.config/scramjet`: the settings, credentials, and
/// the user's agents, skills, themes and context files.
pub fn config_directory() -> Option<PathBuf> {
    crate::os::base_directory("XDG_CONFIG_HOME", ".config").map(|config| config.join("scramjet"))
}

/// Claude Code's directory, whose skills, commands and instructions are read too: its
/// `CLAUDE_CONFIG_DIR`, by default `~/.claude`.
pub fn claude_directory() -> Option<PathBuf> {
    match std::env::var_os("CLAUDE_CONFIG_DIR").filter(|directory| !directory.is_empty()) {
        Some(directory) => Some(PathBuf::from(directory)),
        None => std::env::home_dir().map(|home| crate::os::join(&home, ".claude")),
    }
}

/// The credentials file.
pub fn auth_file() -> Option<PathBuf> {
    config_directory().map(|directory| directory.join("auth.json"))
}

/// Where `/login` keeps what it saves: the credentials, and the models each login listed; and,
/// beside those lists, the models providers list themselves (`provided`).
#[derive(Clone, Debug, PartialEq)]
pub struct Logins {
    pub auth: PathBuf,
    /// A directory with each login's list, `<provider>.json`.
    pub lists: PathBuf,
}

impl Logins {
    /// The user's: `auth_file()`, and `logins` in the state directory.
    pub fn user() -> Option<Self> {
        Some(Self {
            auth: auth_file()?,
            lists: super::session::state_directory().ok()?.join("logins"),
        })
    }

    /// The models `provider`'s login listed, under a name a package's cannot lead out of.
    pub(super) fn listed(&self, provider: &str) -> PathBuf {
        let name = super::listed::file_name(provider);
        self.lists.join(format!("{name}.json"))
    }

    /// The models `provider`, a provider of the files whose entry lists none, lists itself: in
    /// `models` beside `lists`, under a name its own cannot lead out of.
    pub(super) fn provided(&self, provider: &str) -> PathBuf {
        let name = super::listed::file_name(provider);
        self.lists
            .with_file_name("models")
            .join(format!("{name}.json"))
    }
}

/// The providers with credentials saved in `path`, in `LOGINS`' order, then the others it names.
pub fn logged_in(path: &Path) -> Result<Vec<String>, String> {
    let saved = saved(path)?;
    let mut names: Vec<String> = (LOGINS.iter())
        .map(|(name, _)| name.to_string())
        .filter(|name| saved.contains_key(name))
        .collect();
    let others = (saved.keys())
        .filter(|name| !names.contains(name) && *name != super::mcp::oauth::SAVED)
        .cloned();
    names.extend(others.collect::<Vec<_>>());
    Ok(names)
}

/// What the user knows `provider` by.
pub fn shown_name(provider: &str) -> &str {
    let known = LOGINS.iter().find(|(name, _)| *name == provider);
    known.map_or(provider, |(_, shown)| shown)
}

/// The providers with an API key saved in `path`.
pub fn saved_keys(path: &Path) -> Result<Vec<String>, String> {
    let saved = saved(path)?;
    let keyed = saved.keys().filter(|name| key(&saved, name).is_some());
    Ok(keyed.cloned().collect())
}

/// The API key saved in `path` for `provider`.
pub fn saved_key(path: &Path, provider: &str) -> Option<String> {
    let saved = saved(path).ok()?;
    key(&saved, provider).map(|(key, _)| key.to_owned())
}

/// The API key saved among `saved` for `provider`, with the servers it was saved for
/// (`providers::Origin`); none for one saved before keys named them.
pub(super) fn key<'a>(
    saved: &'a Map<String, Value>,
    provider: &str,
) -> Option<(&'a str, Vec<&'a str>)> {
    let credential = saved.get(provider).filter(|c| c["type"] == "api_key")?;
    let origins = credential["origins"].as_array().into_iter().flatten();
    Some((
        credential["key"].as_str()?,
        origins.filter_map(Value::as_str).collect(),
    ))
}

/// Saves `key`, trimmed, in `path` as the API key requests to `provider` carry, to the servers
/// `origins` only: those its entry names now, none of them reached over `http://` but on this
/// machine.
pub fn save_key(path: &Path, provider: &str, key: &str, origins: &[String]) -> Result<(), String> {
    if origins.is_empty() {
        return Err(format!("{provider}'s entry names no server (baseUrl)"));
    }
    if let Some(open) = (origins.iter()).find(|origin| !super::providers::private_to(origin)) {
        return Err(format!(
            "{provider} is reached over http:// at {open}, which would send the key \
             unencrypted; a saved key goes over http:// only to this machine"
        ));
    }
    let key = key.trim();
    if key.is_empty() {
        return Err("the key is empty".to_owned());
    }
    // A space or a line break inside comes of a paste gone wrong; no provider's keys have one.
    // One starting with `!` is a command that prints the key at each request, as in Scramjet.
    if !key.starts_with('!') && !key.chars().all(|ch| ch.is_ascii_graphic()) {
        return Err("an API key is letters, digits and punctuation, without spaces".to_owned());
    }
    let credential = serde_json::json!({"type": "api_key", "key": key, "origins": origins});
    save(path, provider, credential)
}

/// Removes `provider`'s credentials, and what its login listed; returns whether there were any.
pub fn logout(logins: &Logins, provider: &str) -> Result<bool, String> {
    let removed = update::<_, String>(&logins.auth, false, |saved| {
        Ok(saved.remove(provider).is_some())
    })?;
    // What a key's provider listed is asked for again with the key it is left with.
    std::fs::remove_file(logins.listed(provider)).ok();
    if !LOGINS.iter().any(|(login, _)| *login == provider) {
        std::fs::remove_file(logins.provided(provider)).ok();
    }
    Ok(removed)
}

/// The models a login listed, as saved.
#[derive(Clone, Debug, PartialEq)]
pub struct List(pub(super) Value);

impl List {
    /// `provider`'s, unless there is none or it cannot be read.
    pub fn read(logins: &Logins, provider: &str) -> Option<Self> {
        let text = std::fs::read(logins.listed(provider)).ok()?;
        serde_json::from_slice(&text).ok().map(Self)
    }

    /// How long ago it was read; `None` when it does not say.
    pub fn age(&self) -> Option<Duration> {
        let fetched = self.0["fetched"].as_f64()?;
        Some(Duration::from_millis((now_ms() - fetched).max(0.0) as u64))
    }

    /// The models it offers as `provider`'s, as a `models.json` gives them, each with its id.
    pub fn models(&self, provider: &str) -> Vec<Value> {
        let entry = entry(provider, &Value::Null, &self.0);
        let models = entry.and_then(|mut entry| entry["models"].as_array_mut().map(std::mem::take));
        models.unwrap_or_default()
    }
}

/// The provider, as a `models.json` entry, that what `provider`'s login `listed` makes with its
/// `credential`; a package's program lists the entry itself. `None` when there is none.
pub(super) fn entry(provider: &str, credential: &Value, listed: &Value) -> Option<Value> {
    match provider {
        copilot::PROVIDER => Some(copilot::entry(credential, listed)),
        codex::PROVIDER => Some(codex::entry(listed)),
        _ => listed
            .get("provider")
            .filter(|entry| entry.is_object())
            .cloned(),
    }
}

/// Reads again the models `provider`'s login lists, in place of those saved, which stay when
/// that fails; with a warning when they are not quite current.
pub fn relist(logins: &Logins, provider: &str) -> Result<Option<String>, String> {
    match provider {
        copilot::PROVIDER => copilot::relist(logins).map(|()| None),
        codex::PROVIDER => codex::relist(logins),
        _ => Err(format!("{provider} is not a login that lists models")),
    }
}

/// Saves `credential` in `path` as `provider`'s, in place of any it had.
pub(super) fn save(path: &Path, provider: &str, credential: Value) -> Result<(), String> {
    update(path, false, |saved| {
        saved.insert(provider.to_owned(), credential);
        Ok(())
    })
}

/// Scramjet 1's logins in `from` (its `auth.json`, in the same format) that `/login` makes the
/// same way, saved in `to` where it has none of that provider's; nothing saved when `dry`.
/// Returns the logins carried over (or that would be), then those left, each with why.
pub fn import(from: &Path, to: &Path, dry: bool) -> Result<(Vec<String>, Vec<String>), String> {
    let theirs = read(from)?;
    let ours = read(to)?;
    let (mut taken, mut left) = (Map::new(), Vec::new());
    for (provider, credential) in theirs {
        let shown = shown_name(&provider).to_owned();
        let ours_already = ours.contains_key(&provider);
        match credential["type"].as_str() {
            _ if ours_already => left.push(format!("{shown}: logged in here already")),
            Some("oauth") if LOGINS.iter().any(|(name, _)| *name == provider) => {
                taken.insert(provider, credential);
            }
            Some("api_key") => left.push(format!(
                "{shown}'s API key: a key is kept here with the servers it may go to; \
                 enter it again under /login"
            )),
            _ => left.push(format!("{shown}: not a login made here; /login")),
        }
    }
    let names = taken
        .keys()
        .map(|name| shown_name(name).to_owned())
        .collect();
    if !dry && !taken.is_empty() {
        update(to, false, |saved| {
            for (provider, credential) in taken {
                saved.entry(provider).or_insert(credential);
            }
            Ok::<(), String>(())
        })?;
    }
    Ok((names, left))
}

/// What a request to `provider` authenticates with: the access token its login keeps in `path`,
/// renewed first when it has expired, by `program` when a package's does the login. A renewal
/// that failed transiently may succeed if retried.
pub(super) fn access(
    path: &Path,
    provider: &str,
    program: Option<&LoginProgram>,
) -> Result<String, Failure> {
    let shown = program.map_or(shown_name(provider), |program| &program.name);
    access_with(path, provider, shown, |credential| {
        match (program, provider) {
            (Some(program), _) => program.refresh(credential),
            (None, copilot::PROVIDER) => copilot::refresh(credential),
            (None, codex::PROVIDER) => codex::refresh(credential),
            (None, _) => Err(format!("not logged in to {shown} (/login)").into()),
        }
    })
}

/// As `access`, `refresh` buying a token for an expired credential; problems name the login
/// `shown`.
fn access_with(
    path: &Path,
    provider: &str,
    shown: &str,
    refresh: impl FnOnce(&Value) -> Result<Value, Failure>,
) -> Result<String, Failure> {
    let unusable = || Failure::from(format!("not logged in to {shown} (/login)"));
    let current = |saved: &Map<String, Value>| {
        let credential = saved.get(provider).filter(|c| c["type"] == "oauth");
        credential.cloned().ok_or_else(unusable)
    };
    let fresh = |credential: &Value| {
        let token = credential["access"]
            .as_str()
            .filter(|token| !token.is_empty());
        let expires = credential["expires"].as_f64().unwrap_or(0.0);
        token.filter(|_| now_ms() < expires).map(str::to_owned)
    };
    if let Some(token) = fresh(&current(&saved(path)?)?) {
        return Ok(token);
    }
    // Another process may have refreshed it meanwhile: it is looked at again under the lock.
    update(path, true, |saved| {
        let credential = current(saved)?;
        if let Some(token) = fresh(&credential) {
            return Ok(token);
        }
        let bought = refresh(&credential)?;
        // What else the login keeps stays.
        let mut refreshed = credential;
        for (key, value) in bought.as_object().into_iter().flatten() {
            refreshed[key] = value.clone();
        }
        let token = refreshed["access"].as_str().unwrap_or_default().to_owned();
        saved.insert(provider.to_owned(), refreshed);
        Ok(token)
    })
}

/// Makes the credentials file, with no logins, when there is none, as Scramjet does: a sandbox
/// hides only the files that exist when it starts, and a tmux server started in one keeps it.
pub(super) fn make(path: &Path) {
    let directory = path.parent().unwrap_or(Path::new("."));
    let made = os::private_directory(std::fs::DirBuilder::new().recursive(true)).create(directory);
    let file =
        os::private_file(std::fs::OpenOptions::new().write(true).create_new(true)).open(path);
    if let (Ok(()), Ok(mut file)) = (made, file) {
        let _ = file.write_all(b"{}\n");
    }
}

/// Saves what a login listed, `list`, in `path`, replacing it whole: it is no secret.
pub(super) fn save_list(path: &Path, list: &Value) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("{}: {error}", path.display());
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).map_err(failed)?;
    let written = super::tools::temporary_beside(path);
    let text = serde_json::to_string_pretty(list).unwrap_or_default() + "\n";
    let saved = std::fs::write(&written, text).and_then(|()| std::fs::rename(&written, path));
    if saved.is_err() {
        let _ = std::fs::remove_file(&written);
    }
    saved.map_err(failed)
}

/// A renewal's JSON answer from `what`, as `answer` reads it, or what failed; transiently when
/// asking again may succeed: no answer, or HTTP 408, 429 or 5xx.
pub(super) fn renewal(fetched: Result<Fetched, Failure>, what: &str) -> Result<Value, Failure> {
    let fetched = fetched?;
    let transient = matches!(fetched.status, 408 | 429 | 500..);
    answer(fetched, what).map_err(|message| Failure::new(message, transient))
}

/// A login's JSON answer from `what`, or what failed.
pub(super) fn answer(fetched: Fetched, what: &str) -> Result<Value, String> {
    if !(200..300).contains(&fetched.status) {
        let said = fetched.said();
        let said = said.trim().chars().take(400).collect::<String>();
        return Err(format!("{what} answered HTTP {}: {said}", fetched.status));
    }
    serde_json::from_slice(&fetched.body)
        .map_err(|error| format!("{what}'s answer is not JSON: {error}"))
}

/// Runs `future` to its end on a runtime of its own: logins run apart from any turn.
pub(super) fn blocking<T, E: From<String>>(
    future: impl Future<Output = Result<T, E>>,
) -> Result<T, E> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    runtime
        .map_err(|error| E::from(error.to_string()))?
        .block_on(future)
}

pub(super) fn now_ms() -> f64 {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    since.as_millis() as f64
}

/// The saved credentials, read holding the lock shared, so that a change under way is not read
/// half made; none when the file does not exist.
pub(super) fn saved(path: &Path) -> Result<Map<String, Value>, String> {
    // Without the lock, in a sandbox that cannot open it, the file is read anyway.
    let lock = std::fs::File::open(lock_file(path)).ok();
    if let Some(lock) = &lock {
        let _ = lock.lock_shared();
    }
    let mut saved = read(path)?;
    let held = held(path);
    drop(lock);
    if !held.is_empty() {
        // Written as soon as the disk has room for them.
        let _ = update(path, false, |_| Ok::<(), String>(()));
        saved.extend(held);
    }
    Ok(saved)
}

/// Credentials renewed while the disk was too full to save them, by `auth.json`'s path: used
/// in place of the file's until written, at the next read or change with room for them.
static HELD: Mutex<BTreeMap<PathBuf, Map<String, Value>>> = Mutex::new(BTreeMap::new());

fn held(path: &Path) -> Map<String, Value> {
    let held = HELD.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    held.get(path).cloned().unwrap_or_default()
}

fn lock_file(path: &Path) -> PathBuf {
    path.with_file_name("auth.json.lock")
}

/// The credentials in `path`; none when it does not exist or is empty, as it reads in a sandbox.
fn read(path: &Path) -> Result<Map<String, Value>, String> {
    let text = match std::fs::read(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    if text.trim_ascii().is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_slice(&text) {
        Ok(Value::Object(saved)) => Ok(saved),
        Ok(_) => Err(format!("{}: not a JSON object", path.display())),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

/// Runs `change` on the saved credentials holding the file's lock, and writes them when it
/// changed them or some are held. A file that cannot be read is left as it is. With `hold`, what
/// a full disk cannot take is held in memory (`HELD`) rather than failing the change.
pub(super) fn update<T, E: From<String>>(
    path: &Path,
    hold: bool,
    change: impl FnOnce(&mut Map<String, Value>) -> Result<T, E>,
) -> Result<T, E> {
    let failed = |error: std::io::Error| E::from(format!("{}: {error}", path.display()));
    let directory = path.parent().unwrap_or(Path::new("."));
    let made = os::private_directory(std::fs::DirBuilder::new().recursive(true)).create(directory);
    made.map_err(failed)?;
    // Windows locks only a handle that can read or write; one that only appends cannot.
    let lock = os::private_file(
        std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false),
    )
    .open(lock_file(path))
    .map_err(failed)?;
    lock.lock().map_err(failed)?;
    let file = read(path)?;
    let held = held(path);
    let mut saved = file.clone();
    saved.extend(held.clone());
    let before = saved.clone();
    let result = change(&mut saved)?;
    if saved == before && held.is_empty() {
        return Ok(result);
    }
    let mut text = serde_json::to_string_pretty(&Value::Object(saved.clone())).unwrap_or_default();
    text.push('\n');
    let mut all_held = HELD.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    match write_in_place(path, text.as_bytes()) {
        Ok(()) => {
            all_held.remove(path);
        }
        Err(error) if hold && super::session::full(&error) => {
            let changed = saved
                .into_iter()
                .filter(|(name, credential)| file.get(name) != Some(credential));
            all_held.insert(path.to_owned(), changed.collect());
        }
        Err(error) => return Err(failed(error)),
    }
    Ok(result)
}

/// Writes `text` over the contents of `path`, in place (the module says why), once the disk has
/// given it room (`os::overwrite`).
fn write_in_place(path: &Path, text: &[u8]) -> std::io::Result<()> {
    let mut file = os::private_file(
        std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false),
    )
    .open(path)?;
    os::make_private(&file)?;
    os::overwrite(&mut file, text)?;
    file.sync_all()
}

#[cfg(test)]
mod tests;
