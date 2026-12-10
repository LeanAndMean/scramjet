//! What saved sessions spent: each response's model, tokens, cost and timing, read back from the
//! session files, for `/usage`.

use super::{PRODUCER, SUBAGENTS, TIMING, TYPED, USAGE};
use serde_json::Value;
use std::{
    collections::HashSet,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    path::{Path, PathBuf},
};

/// Days since 1970-01-01 of a date (Howard Hinnant's `days_from_civil`).
pub fn civil_days(year: i32, month: i32, day: i32) -> i64 {
    let year = i64::from(year) - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let month = i64::from(month);
    let of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let of_era = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    era * 146_097 + of_era - 719_468
}

/// One response, the main agent's or a subagent's.
#[derive(Clone, Debug, PartialEq)]
pub struct Response {
    /// When it started, in milliseconds since 1970, or its session's start when it was saved
    /// without its timing (before 0.47.0).
    pub at: u64,
    /// `provider/id`, or empty when it was saved without its model.
    pub model: String,
    /// Input tokens neither read from the cache nor written to it.
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    /// Dollars, when known.
    pub cost: Option<f64>,
    pub first_output_ms: Option<u64>,
    pub duration_ms: Option<u64>,
    /// Its session file's index in `History::files`.
    pub session: usize,
}

/// A session file's project and title.
#[derive(Debug, Default, PartialEq)]
pub struct Summary {
    /// The project directory it ran in, as its header says.
    pub root: Option<PathBuf>,
    /// Its name, else the first line of its first prompt as typed.
    pub title: Option<String>,
}

#[derive(Debug, Default)]
pub struct History {
    pub responses: Vec<Response>,
    /// The session files read, oldest first.
    pub files: Vec<PathBuf>,
    /// What each of `files` is, by its index there.
    pub summaries: Vec<Summary>,
    /// The files that could not be read, with why.
    pub unreadable: Vec<(PathBuf, String)>,
    /// Each provider's latest quota, as its responses reported it (`quota::read`).
    pub quotas: Vec<(String, super::quota::Quota)>,
}

impl History {
    /// The responses of every session under `sessions` (one directory per project) and of those
    /// beside `current`, wherever it is (`--session-dir`). A line a fork, `/clone` or `/import`
    /// copied into another session counts once, for the session it was first written in.
    pub fn read(sessions: &Path, current: &Path) -> Self {
        let mut directories: Vec<PathBuf> = match std::fs::read_dir(sessions) {
            Ok(projects) => projects.flatten().map(|project| project.path()).collect(),
            Err(_) => Vec::new(),
        };
        if let Some(beside) = current.parent()
            && !directories.iter().any(|directory| directory == beside)
        {
            directories.push(beside.to_owned());
        }
        let mut files = Vec::new();
        for directory in directories {
            let Ok(entries) = std::fs::read_dir(directory) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path
                    .extension()
                    .is_some_and(|extension| extension == "jsonl")
                {
                    files.push(path);
                }
            }
        }
        if !files.iter().any(|file| file == current) {
            files.push(current.to_owned());
        }
        // Named by the millisecond they were made in, so an original comes before its copies.
        files.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
        let mut history = Self {
            quotas: super::quota::read(),
            ..Self::default()
        };
        let mut seen = HashSet::new();
        for path in files {
            match std::fs::read(&path) {
                Ok(bytes) => {
                    let session = history.files.len();
                    let summary = history.add(&bytes, session, &mut seen);
                    history.files.push(path);
                    history.summaries.push(summary);
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => history.unreadable.push((path, error.to_string())),
            }
        }
        history
    }

    /// The index of `path` in `files`.
    pub fn session(&self, path: &Path) -> Option<usize> {
        self.files.iter().position(|file| file == path)
    }

    /// Adds the session's responses.
    fn add(&mut self, bytes: &[u8], session: usize, seen: &mut HashSet<u64>) -> Summary {
        let mut lines = bytes.split(|&byte| byte == b'\n');
        let header: Value = (lines.next())
            .and_then(|line| serde_json::from_slice(line).ok())
            .unwrap_or_default();
        if header["type"] != "session" {
            return Summary::default();
        }
        let created = header["created"].as_u64().unwrap_or(0);
        let (usage, subagents) = (format!("\"{USAGE}\""), format!("\"{SUBAGENTS}\""));
        let (mut name, mut prompt) = (None, None);
        for line in lines {
            let Ok(text) = std::str::from_utf8(line) else {
                continue;
            };
            let titled = |value: &Value, key: &str| {
                (value[key].as_str())
                    .map(|text| text.lines().next().unwrap_or("").trim().to_owned())
            };
            if text.contains("\"session_info\"")
                && let Ok(item) = serde_json::from_str::<Value>(text)
                && item["type"] == "session_info"
            {
                name = titled(&item, "name").filter(|name| !name.is_empty());
                continue;
            }
            if prompt.is_none()
                && text.contains("\"role\":\"user\"")
                && let Ok(item) = serde_json::from_str::<Value>(text)
                && super::session::is_prompt(&item)
            {
                prompt = titled(&item, TYPED).or_else(|| titled(&item, "content"));
            }
            if !text.contains(&usage) && !text.contains(&subagents) {
                continue;
            }
            let mut hasher = DefaultHasher::new();
            line.hash(&mut hasher);
            if !seen.insert(hasher.finish()) {
                continue;
            }
            let Ok(item) = serde_json::from_str::<Value>(text) else {
                continue;
            };
            // A compaction's, branch summary's or goal check's requests name their model in `model`.
            let model = (item[PRODUCER].as_str())
                .or_else(|| item["model"].as_str())
                .unwrap_or("");
            if let Some(response) = response(&item[USAGE], &item[TIMING], model, created) {
                self.responses.push(Response {
                    session,
                    ..response
                });
            }
            for run in item[SUBAGENTS]["runs"].as_array().into_iter().flatten() {
                self.add_run(run, created, session);
            }
        }
        Summary {
            root: header["root"].as_str().map(PathBuf::from),
            title: name.or(prompt).filter(|title| !title.is_empty()),
        }
    }

    /// A subagent's responses, or, saved before each response was (0.47.0), its total as one.
    fn add_run(&mut self, run: &Value, created: u64, session: usize) {
        let model = run["model"].as_str().unwrap_or("");
        let responses = run["responses"].as_array().filter(|list| !list.is_empty());
        if let Some(responses) = responses {
            for saved in responses {
                if let Some(response) = response(&saved["usage"], &saved["timing"], model, created)
                {
                    self.responses.push(Response {
                        session,
                        ..response
                    });
                }
            }
            return;
        }
        let usage = &run["usage"];
        if usage["turns"].as_u64().unwrap_or(0) == 0 {
            return;
        }
        let count = |key: &str| usage[key].as_u64().unwrap_or(0);
        let (read, written) = (count("cached_input_tokens"), count("cache_write_tokens"));
        self.responses.push(Response {
            at: created,
            model: model.to_owned(),
            input: count("input_tokens").saturating_sub(read + written),
            output: count("output_tokens"),
            cache_read: read,
            cache_write: written,
            cost: usage["cost"].as_f64(),
            first_output_ms: None,
            duration_ms: None,
            session,
        });
    }
}

/// A response saved as `usage` and `timing`, as a response's last item and a subagent's
/// `responses` save them.
fn response(usage: &Value, timing: &Value, model: &str, created: u64) -> Option<Response> {
    if !usage.is_object() {
        return None;
    }
    let count = |key: &str| usage[key].as_u64().unwrap_or(0);
    Some(Response {
        at: timing["started"].as_u64().unwrap_or(created),
        model: model.to_owned(),
        input: count("input"),
        output: count("output"),
        cache_read: count("cache_read"),
        cache_write: count("cache_write"),
        cost: usage["cost"].as_f64(),
        first_output_ms: timing["first_output_ms"].as_u64(),
        duration_ms: timing["duration_ms"].as_u64(),
        session: 0,
    })
}

#[cfg(test)]
mod tests;
