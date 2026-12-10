//! Configured values of `models.json` and `auth.json` (`apiKey`, `headers`), as Scramjet resolves
//! them: `!command` runs the command when a request needs it and takes what it prints, kept for
//! `SCRAMJET_KEY_COMMAND_TTL_MS` (5 minutes, as Claude Code's `apiKeyHelper`) or until a 401;
//! another value names an environment variable when one is set, else is the text itself.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

/// Scramjet's limit on a command's run.
const LIMIT: Duration = Duration::from_secs(10);
/// Claude Code's default for its `apiKeyHelper`'s value.
const KEPT_FOR: Duration = Duration::from_mins(5);

/// How long a command's value is kept; 0 runs the command for each request.
static TTL: LazyLock<Duration> = LazyLock::new(|| {
    match std::env::var("SCRAMJET_KEY_COMMAND_TTL_MS").map(|ms| ms.trim().parse::<u64>()) {
        Ok(Ok(ms)) => Duration::from_millis(ms),
        _ => KEPT_FOR,
    }
});

/// Each command's last value and when it was printed. A command's own lock makes requests made
/// together wait for one run rather than each starting its own.
type Slot = Arc<tokio::sync::Mutex<Option<(String, Instant)>>>;
static KEPT: LazyLock<Mutex<HashMap<String, Slot>>> = LazyLock::new(Mutex::default);

fn slot(command: &str) -> Slot {
    let mut kept = KEPT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    kept.entry(command.to_owned()).or_default().clone()
}

/// Drops what `commanded`'s commands printed, so the next request runs them again.
pub(super) fn forget(commanded: &[Commanded]) {
    for Commanded { command, .. } in commanded {
        drop_value(command);
    }
}

/// Unless a request is running the command now, which gives a new value anyway.
fn drop_value(command: &str) {
    if let Ok(mut value) = slot(command).try_lock() {
        *value = None;
    }
}

pub(super) enum Configured {
    Text(String),
    /// The command after the `!`.
    Command(String),
}

pub(super) fn read(value: &str) -> Configured {
    if let Some(command) = value.strip_prefix('!') {
        return Configured::Command(command.to_owned());
    }
    match std::env::var(value) {
        Ok(set) if !set.is_empty() => Configured::Text(set),
        _ => Configured::Text(value.to_owned()),
    }
}

/// A header whose value is `prefix` and what `command` prints.
#[derive(Clone, PartialEq, Hash)]
pub(super) struct Commanded {
    pub header: String,
    pub prefix: &'static str,
    pub command: String,
    /// The value's origin in problems: `apiKey`, `the header x-name`.
    pub what: String,
}

/// The headers a request sends.
pub(super) struct Given {
    pub headers: Vec<(String, String)>,
    /// Some value is one a command printed for an earlier request.
    pub kept: bool,
}

/// `given` and the headers `commanded` gives, each command run unless its value is kept, once
/// however many headers it gives. Problems name the command, never what it printed.
pub(super) async fn headers(
    given: &[(String, String)],
    commanded: &[Commanded],
) -> Result<Given, String> {
    headers_kept_for(given, commanded, *TTL).await
}

async fn headers_kept_for(
    given: &[(String, String)],
    commanded: &[Commanded],
    ttl: Duration,
) -> Result<Given, String> {
    let mut headers = given.to_vec();
    let mut kept = false;
    let mut printed: Vec<(&str, String)> = Vec::new();
    for Commanded {
        header,
        prefix,
        command,
        what,
    } in commanded
    {
        let value = match printed.iter().find(|(run, _)| run == command) {
            Some((_, value)) => value.clone(),
            None => {
                let slot = slot(command);
                let mut last = slot.lock().await;
                let value = match &*last {
                    Some((value, at)) if at.elapsed() < ttl => {
                        kept = true;
                        value.clone()
                    }
                    _ => {
                        *last = None;
                        let value = run(command).await.map_err(|problem| {
                            format!("{what}: its command `{command}` {problem}")
                        })?;
                        if !ttl.is_zero() {
                            *last = Some((value.clone(), Instant::now()));
                        }
                        value
                    }
                };
                printed.push((command, value.clone()));
                value
            }
        };
        let value = format!("{prefix}{value}");
        if hyper::header::HeaderValue::from_str(&value).is_err() {
            drop_value(command);
            return Err(format!(
                "{what}: its command `{command}` printed a value not valid in HTTP"
            ));
        }
        headers.push((header.clone(), value));
    }
    Ok(Given { headers, kept })
}

/// What `command` prints, trimmed, run as Scramjet runs it: by `sh` (on Windows Git Bash, else
/// PowerShell, else `cmd.exe`), with no input, its errors not shown, stopped after `LIMIT`.
async fn run(command: &str) -> Result<String, String> {
    let mut shell = shell(command);
    shell
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    crate::os::own_group_async(&mut shell);
    let mut child = shell
        .spawn()
        .map_err(|error| format!("could not start: {error}"))?;
    // Ended with all it started when the request is cancelled or the limit passes. Declared after
    // `child` so it drops first: Windows finds the tree only while the shell is alive.
    let mut group = Group(child.id());
    let mut stdout = child.stdout.take().expect("stdout is piped");
    let mut printed = Vec::new();
    let finished = tokio::time::timeout(LIMIT, async {
        let (read, status) = tokio::join!(
            tokio::io::AsyncReadExt::read_to_end(&mut stdout, &mut printed),
            child.wait()
        );
        read.and(status)
    })
    .await;
    let status = match finished {
        Err(_) => return Err(format!("did not finish within {} seconds", LIMIT.as_secs())),
        Ok(status) => status.map_err(|error| format!("failed: {error}"))?,
    };
    group.0 = None;
    if !status.success() {
        return Err(match status.code() {
            Some(code) => format!("exited with {code}"),
            None => "was killed".to_owned(),
        });
    }
    let printed = String::from_utf8(printed).map_err(|_| "printed no text".to_owned())?;
    match printed.trim() {
        "" => Err("printed nothing".to_owned()),
        printed => Ok(printed.to_owned()),
    }
}

struct Group(Option<u32>);

impl Drop for Group {
    fn drop(&mut self) {
        if let Some(id) = self.0 {
            crate::os::kill_group(id);
        }
    }
}

#[cfg(not(windows))]
fn shell(command: &str) -> tokio::process::Command {
    let mut shell = tokio::process::Command::new("sh");
    shell.arg("-c").arg(command);
    shell
}

#[cfg(windows)]
fn shell(command: &str) -> tokio::process::Command {
    match crate::os::bash() {
        Ok(bash) => {
            let mut shell = tokio::process::Command::new(bash);
            shell.arg("-c").arg(command);
            shell
        }
        Err(_) if let Some(powershell) = crate::os::powershell() => {
            let mut shell = tokio::process::Command::new(powershell);
            (shell.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"]))
                .arg(super::tools::POWERSHELL_BOOTSTRAP)
                .env(super::tools::COMMAND_VARIABLE, command);
            shell
        }
        Err(_) => {
            let mut shell = tokio::process::Command::new("cmd.exe");
            shell.raw_arg(format!("/d /s /c \"{command}\""));
            shell
        }
    }
}

#[cfg(test)]
mod tests;
