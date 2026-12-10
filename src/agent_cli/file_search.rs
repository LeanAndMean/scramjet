//! `@` file references in the prompt, as Scramjet's editor completes them: a walk as Scramjet's
//! `fd` call makes it lists the entries under the project (or a directory the word names) whose names match what follows the
//! `@`, and the best matches are offered. The text is sent as typed; the model reads the files.

use super::completion::Suggestion;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, TryRecvError},
    },
};

/// Characters that end a word, as Scramjet's autocomplete counts them.
pub(super) const DELIMITERS: [char; 5] = [' ', '\t', '"', '\'', '='];
/// How many entries the walk may list, and how many of the best are offered, as in Scramjet.
const FOUND: usize = 100;
const OFFERED: usize = 20;

/// An `@` word that ends at the cursor.
#[derive(Debug, PartialEq)]
pub(super) struct Mention {
    /// Where its `@` is in the text.
    pub(super) start: usize,
    /// What follows the `@` and the quote it may open.
    query: String,
    /// Whether it opens a quote: `@"my fi`.
    quoted: bool,
}

impl Mention {
    /// The `@` word before the cursor on its line, as Scramjet's `extractAtPrefix` finds it.
    pub(super) fn find(before: &str) -> Option<Self> {
        let line_start = before.rfind('\n').map_or(0, |at| at + 1);
        let line = &before[line_start..];
        if let Some(quote) = open_quote(line) {
            let opened = line[..quote]
                .strip_suffix('@')
                .filter(|word| word.is_empty() || word.ends_with(DELIMITERS));
            if let Some(word) = opened {
                return Some(Self {
                    start: line_start + word.len(),
                    query: line[quote + 1..].to_owned(),
                    quoted: true,
                });
            }
        }
        let start = line.rfind(DELIMITERS).map_or(0, |at| at + 1);
        let query = line[start..].strip_prefix('@')?;
        Some(Self {
            start: line_start + start,
            query: query.to_owned(),
            quoted: false,
        })
    }

    /// The `@` word that Scramjet offers entries for as it is typed: one whose `@` starts a line
    /// or follows a space or tab.
    pub(super) fn typed(before: &str) -> Option<Self> {
        Self::find(before).filter(|mention| {
            matches!(
                before[..mention.start].chars().next_back(),
                None | Some(' ' | '\t' | '\n')
            )
        })
    }
}

/// Where the quote that `line` leaves open is, as Scramjet's `findUnclosedQuoteStart` finds it.
pub(super) fn open_quote(line: &str) -> Option<usize> {
    (line.matches('"').count() % 2 == 1).then(|| line.rfind('"').expect("counted"))
}

/// A walk looking for a mention's entries, until it ends or this is dropped.
pub(super) struct Search {
    pub(super) mention: Mention,
    /// What the walk looks for: the query, or its last part in the directory the rest names.
    query: String,
    /// That directory as typed, ending with `/`.
    directory: Option<String>,
    stop: Arc<AtomicBool>,
    output: mpsc::Receiver<String>,
}

impl Search {
    /// Starts looking in `root`, or in the directory the mention's query names, as Scramjet's
    /// `getFuzzyFileSuggestions` runs `fd`.
    pub(super) fn start(root: &Path, mention: Mention) -> Self {
        let (base, query, directory) = scope(root, &mention.query);
        let stop = Arc::new(AtomicBool::new(false));
        let (send, output) = mpsc::channel();
        let (walking, wanted) = (stop.clone(), query.clone());
        std::thread::spawn(move || {
            let _ = send.send(entries(&base, &wanted, &walking));
        });
        Self {
            mention,
            query,
            directory,
            stop,
            output,
        }
    }

    /// The entries offered once the walk has ended, best first; none when it failed.
    pub(super) fn poll(&mut self) -> Option<Vec<Suggestion>> {
        let output = match self.output.try_recv() {
            Ok(output) => output,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => String::new(),
        };
        Some(offered(
            &output,
            &self.query,
            self.directory.as_deref(),
            self.mention.quoted,
        ))
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The entries offered for what follows an `@` (and the quote it may open), found as the
/// editor finds them, waiting for the walk.
pub(super) fn lookup(root: &Path, query: &str, quoted: bool) -> Vec<Suggestion> {
    let (base, query, directory) = scope(root, query);
    let output = entries(&base, &query, &AtomicBool::new(false));
    offered(&output, &query, directory.as_deref(), quoted)
}

/// Where a query looks: `root`, or the directory its part up to a last `/` names (`~/` the home
/// directory), with what is left to match and that directory as typed.
fn scope(root: &Path, query: &str) -> (PathBuf, String, Option<String>) {
    let typed = query.replace('\\', "/");
    let scoped = typed.rfind('/').and_then(|slash| {
        let (shown, query) = typed.split_at(slash + 1);
        let base = match shown.strip_prefix("~/") {
            Some(rest) => std::env::home_dir()?.join(rest),
            None => root.join(shown),
        };
        base.is_dir()
            .then(|| (base, query.to_owned(), shown.to_owned()))
    });
    match scoped {
        Some((base, query, shown)) => (base, query, Some(shown)),
        None => (root.to_path_buf(), typed, None),
    }
}

/// The files and directories under `base` matching `query`, one a line relative to `base`,
/// directories ending with `/`, as `fd --follow --hidden --type f --type d --exclude .git` lists
/// them: the ignore files honored, the name matched (the whole path for a query with a `/`) by
/// `pattern`, ignoring case unless the query has a capital. Empty for a pattern that is not a
/// regular expression.
fn entries(base: &Path, query: &str, stop: &AtomicBool) -> String {
    let regex = regex::RegexBuilder::new(&pattern(query))
        .case_insensitive(!query.chars().any(char::is_uppercase))
        .build();
    let Ok(regex) = regex else {
        return String::new();
    };
    let mut walk = ignore::WalkBuilder::new(base);
    walk.hidden(false)
        .follow_links(true)
        .add_custom_ignore_filename(".fdignore")
        .sort_by_file_name(Ord::cmp)
        .filter_entry(|entry| entry.file_name() != ".git");
    let (mut found, mut listed) = (String::new(), 0);
    for entry in walk.build().flatten() {
        if stop.load(Ordering::Relaxed) || listed == FOUND {
            break;
        }
        let Some(kind) = entry.file_type().filter(|_| entry.depth() > 0) else {
            continue;
        };
        if !kind.is_file() && !kind.is_dir() {
            continue;
        }
        let matched: PathBuf = match query.contains('/') {
            true => entry.path().to_owned(),
            false => entry.file_name().into(),
        };
        if !query.is_empty() && !regex.is_match(&matched.to_string_lossy()) {
            continue;
        }
        let relative = entry.path().strip_prefix(base).unwrap_or(entry.path());
        found += &relative.to_string_lossy();
        found += if kind.is_dir() { "/\n" } else { "\n" };
        listed += 1;
    }
    found
}

/// The pattern for `query`, as Scramjet's `buildFdPathQuery` makes it: as typed, or for a
/// path, its parts escaped and joined by a separator.
fn pattern(query: &str) -> String {
    if !query.contains('/') {
        return query.to_owned();
    }
    let parts: Vec<String> = query
        .split('/')
        .filter(|part| !part.is_empty())
        .map(|part| {
            part.chars().fold(String::new(), |mut escaped, c| {
                if ".*+?^${}()|[]\\".contains(c) {
                    escaped.push('\\');
                }
                escaped.push(c);
                escaped
            })
        })
        .collect();
    if parts.is_empty() {
        return query.to_owned();
    }
    let mut pattern = parts.join("[\\\\/]");
    if query.ends_with('/') {
        pattern += "[\\\\/]";
    }
    pattern
}

/// The best of the walk's `output` for `query`, as Scramjet ranks them: by `score`, at most 20, each
/// shown under `directory` when the query named one, and quoted when it has a space or the
/// mention opened a quote. Windows' `\` are shown as `/`, as Scramjet shows them.
fn offered(output: &str, query: &str, directory: Option<&str>, quoted: bool) -> Vec<Suggestion> {
    let output = output.replace('\\', "/");
    let mut found: Vec<(u32, &str, bool)> = output
        .lines()
        .filter(|line| !line.is_empty())
        .filter_map(|line| {
            let is_directory = line.ends_with('/');
            let path = line.strip_suffix('/').unwrap_or(line);
            if path == ".git" || path.starts_with(".git/") || path.contains("/.git/") {
                return None;
            }
            let score = match query.is_empty() {
                true => 1,
                false => score(path, query, is_directory),
            };
            (score > 0).then_some((score, path, is_directory))
        })
        .collect();
    found.sort_by_key(|&(score, ..)| std::cmp::Reverse(score));
    found
        .into_iter()
        .take(OFFERED)
        .map(|(_, path, is_directory)| {
            let shown = format!("{}{path}", directory.unwrap_or(""));
            let slash = if is_directory { "/" } else { "" };
            let name = path.rsplit('/').next().unwrap_or(path);
            let value = match quoted || shown.contains(' ') {
                true => format!("@\"{shown}{slash}\""),
                false => format!("@{shown}{slash}"),
            };
            Suggestion {
                value,
                label: format!("{name}{slash}"),
                description: shown,
            }
        })
        .collect()
}

/// How well `path` matches `query`, as Scramjet's `scoreEntry` rates it: its name equal to the
/// query, starting with it, containing it, or the path containing it; directories first.
fn score(path: &str, query: &str, is_directory: bool) -> u32 {
    let query = query.to_lowercase();
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    let score = if name == query {
        100
    } else if name.starts_with(&query) {
        80
    } else if name.contains(&query) {
        50
    } else if path.to_lowercase().contains(&query) {
        30
    } else {
        0
    };
    score + if is_directory && score > 0 { 10 } else { 0 }
}

#[cfg(test)]
mod tests;
