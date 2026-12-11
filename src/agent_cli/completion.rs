//! The editor's completion list, as Scramjet's autocomplete: the built-in and loaded
//! slash commands, their arguments, paths and `@` file references.

use super::editor::Buffer;
use super::file_search;
use super::keymap::{self, Binding};
use super::text;
use std::{fs, path::Path};
use unicode_width::UnicodeWidthStr;

/// Scramjet's commands that this agent has, in Scramjet's order, with its descriptions, named
/// as in Claude Code or Codex where they name the same action differently.
const SLASH_COMMANDS: [(&str, &str); 33] = [
    ("settings", "Open settings menu"),
    ("model", "Select model (opens selector UI)"),
    // Shown with the key that cycles in place of "model" (`scoped_models`).
    ("scoped-models", "Enable/disable models for model cycling"),
    (
        "effort",
        "Set the thinking level, or pick it from a list: /effort [LEVEL]",
    ),
    (
        "theme",
        "Change the theme, or pick it from a list: /theme [NAME]",
    ),
    (
        "export",
        "Export session (HTML default, or specify path: .html/.jsonl)",
    ),
    ("import", "Import and resume a session from a JSONL file"),
    ("copy", "Copy last agent message to clipboard"),
    ("rename", "Set session display name"),
    ("status", "Show session info and stats"),
    (
        "usage",
        "Show quota left and what was spent, or its details (/usage details)",
    ),
    (
        "context",
        "Show what the context holds and how much of the window each part takes",
    ),
    (
        "hooks",
        "Show the hooks the session runs, and open their files",
    ),
    (
        "system-prompt",
        "Show the instructions and tools the last request sent",
    ),
    ("release-notes", "View release notes"),
    ("hotkeys", "Show all keyboard shortcuts, and change them"),
    ("keybindings", "Open your keyboard shortcuts file"),
    ("fork", "Create a new fork from a previous user message"),
    (
        "branch",
        "Duplicate the current session at the current position",
    ),
    ("tree", "Navigate session tree (switch branches)"),
    ("login", "Log in to a provider (GitHub Copilot)"),
    ("logout", "Remove a provider's saved login"),
    ("clear", "Start a new session"),
    ("compact", "Manually compact the session context"),
    (
        "goal",
        "Set a goal the agent works toward until a check finds it met: /goal [CONDITION|clear]",
    ),
    (
        "loop",
        "Send a prompt again on an interval while you are away: /loop [INTERVAL] PROMPT|stop",
    ),
    ("resume", "Resume a different session"),
    (
        "reload",
        "Reload settings, themes, command sets, agents, skills and context files",
    ),
    (
        "autopilot",
        "Toggle command auto-continuation: /autopilot on|off|status",
    ),
    (
        "mcp",
        "Show the MCP servers and their tools: /mcp [reconnect|enable|disable [SERVER|all]]",
    ),
    (
        "sandbox",
        "Show or change the sandbox in a list, or at once: /sandbox [MODE|network on|off|add DIR|remove DIR]",
    ),
    (
        "add-dir",
        "Let the sandboxed agent change another directory: /add-dir DIR",
    ),
    ("exit", "Quit Scramjet"),
];

/// Other names of the listed commands, accepted but not listed: Scramjet's, and Claude Code's
/// and Codex's for the same action.
const ALIASES: [(&str, &str); 17] = [
    ("new", "clear"),
    ("reset", "clear"),
    ("quit", "exit"),
    ("name", "rename"),
    ("session", "status"),
    ("cost", "usage"),
    ("stats", "usage"),
    ("config", "settings"),
    ("clone", "branch"),
    ("continue", "resume"),
    ("help", "hotkeys"),
    ("keymap", "hotkeys"),
    ("changelog", "release-notes"),
    ("permissions", "sandbox"),
    ("proactive", "loop"),
    // The built-in set's `scramjet:bug`, listed as `bug` (`Command::listed_name`).
    ("feedback", "bug"),
    ("report-issue", "bug"),
];

/// The listed name of the built-in command typed as `name` (without its `/`).
pub(super) fn listed(name: &str) -> &str {
    ALIASES
        .iter()
        .find(|&&(alias, _)| alias == name)
        .map_or(name, |&(_, listed)| listed)
}

/// `/scoped-models`' description, as Scramjet's, with the key that cycles now: `Enable/disable
/// models for Ctrl+P cycling`.
fn scoped_models() -> Option<String> {
    keymap::key(Binding::ModelCycleForward)
        .map(|key| format!("Enable/disable models for {key} cycling"))
}

/// What the loaded settings add to the completions: the commands and skills the `/` list shows
/// after the built-in ones (names and descriptions), and the MCP servers `/mcp reconnect`, `enable` and `disable` name.
#[derive(Default)]
pub(super) struct Completions {
    pub commands: Vec<(String, String)>,
    pub mcp_servers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Suggestion {
    /// What replaces the completed text.
    pub(super) value: String,
    pub(super) label: String,
    pub(super) description: String,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Slash,
    /// A built-in command's argument.
    Argument,
    Path,
    /// An `@` file reference.
    File,
}

/// The list under the prompt that completes a slash command or its argument, a path or an `@`
/// file reference, as Scramjet's editor does. It replaces the text from `start` to the cursor.
pub(super) struct Completion {
    pub(super) start: usize,
    pub(super) kind: Kind,
    pub(super) items: Vec<Suggestion>,
    pub(super) selected: usize,
}

/// An `@` search started for the prompt's text and cursor as they were then.
pub(super) struct Lookup {
    pub(super) search: file_search::Search,
    pub(super) text: String,
    pub(super) cursor: usize,
    /// Started by Tab, which puts in a single entry found at once.
    pub(super) tab: bool,
}

impl Lookup {
    pub(super) fn start(
        root: &Path,
        mention: file_search::Mention,
        buffer: &Buffer,
        tab: bool,
    ) -> Self {
        Self {
            search: file_search::Search::start(root, mention),
            text: buffer.text.clone(),
            cursor: buffer.cursor,
            tab,
        }
    }
}

impl Completion {
    /// The commands whose names fuzzily match what follows a `/` that begins the prompt: the
    /// built-in ones, then `loaded` (names and descriptions).
    pub(super) fn slash(before: &str, loaded: &[(String, String)]) -> Option<Self> {
        let typed = before.strip_prefix('/')?;
        if typed.contains(char::is_whitespace) {
            return None;
        }
        let scoped = scoped_models();
        let builtin = SLASH_COMMANDS
            .iter()
            .map(|&(name, description)| match name {
                "scoped-models" => (name, scoped.as_deref().unwrap_or(description)),
                _ => (name, description),
            });
        let loaded = loaded
            .iter()
            .map(|(name, description)| (&**name, &**description));
        let commands: Vec<_> = builtin.chain(loaded).collect();
        let names: Vec<_> = commands
            .iter()
            .map(|(name, _)| super::fuzzy::Haystack::new(name))
            .collect();
        let mut indices = super::fuzzy::filter(&super::fuzzy::parse(typed), &names);
        // Enter runs the first, so another name typed in full puts its command there, before
        // a set's command its letters match too.
        let aliased = listed(typed);
        if aliased != typed {
            let at = commands.iter().position(|&(name, _)| name == aliased);
            indices.retain(|&index| Some(index) != at);
            indices.splice(0..0, at);
        }
        let items = (indices.into_iter())
            .map(|index| {
                let (name, description) = commands[index];
                Suggestion {
                    value: format!("/{name} "),
                    label: format!("/{name}"),
                    description: description.to_owned(),
                }
            })
            .collect();
        Self::new(0, Kind::Slash, items)
    }

    /// The argument of a built-in command that Scramjet completes: after `/model `, the
    /// providers' `models` (references, `provider/id`) whose id and provider match it fuzzily,
    /// each shown by its id with its provider; after `/autopilot `, the words starting with it;
    /// after `/mcp reconnect `, `enable ` or `disable `, `all` and the `mcp_servers` starting
    /// with it.
    pub(super) fn argument(
        before: &str,
        models: &[String],
        mcp_servers: &[String],
    ) -> Option<Self> {
        let (name, mut typed) = before.strip_prefix('/')?.split_once(' ')?;
        if typed.contains('\n') {
            return None;
        }
        let word = |word: &str| Suggestion {
            value: word.to_owned(),
            label: word.to_owned(),
            description: String::new(),
        };
        let items = match name {
            "mcp" if typed.contains(' ') => {
                let (action, rest) = typed.split_once(' ').unwrap_or_default();
                if !["reconnect", "enable", "disable", "login", "logout"].contains(&action) {
                    return None;
                }
                typed = rest.trim_start();
                if typed.contains(char::is_whitespace) {
                    return None;
                }
                let all = ["reconnect", "enable", "disable"].contains(&action);
                (all.then_some("all")
                    .into_iter()
                    .chain(mcp_servers.iter().map(String::as_str)))
                .filter(|name| name.starts_with(typed))
                .map(word)
                .collect()
            }
            "autopilot" | "mcp" => (match name {
                "autopilot" => &["on", "off", "status"][..],
                _ => &["reconnect", "enable", "disable", "login", "logout"][..],
            })
            .iter()
            .filter(|word| word.starts_with(typed))
            .map(|&text| word(text))
            .collect(),
            "model" => {
                let parts = |reference: &'_ str| {
                    let (provider, id) = reference.split_once('/').unwrap_or(("", reference));
                    (provider.to_owned(), id.to_owned())
                };
                let texts: Vec<_> = (models.iter())
                    .map(|reference| {
                        let (provider, id) = parts(reference);
                        super::fuzzy::Haystack::new(&format!("{id} {provider}"))
                    })
                    .collect();
                (super::fuzzy::filter(&super::fuzzy::parse(typed), &texts).into_iter())
                    .map(|index| {
                        let (description, label) = parts(&models[index]);
                        let value = models[index].clone();
                        Suggestion {
                            value,
                            label,
                            description,
                        }
                    })
                    .collect()
            }
            _ => return None,
        };
        let mut list = Self::new(before.len() - typed.len(), Kind::Argument, items)?;
        list.select_best(typed);
        Some(list)
    }

    /// The entries an `@` search found for the text from `start` to the cursor.
    pub(super) fn found(start: usize, items: Vec<Suggestion>, buffer: &Buffer) -> Option<Self> {
        let mut list = Self::new(start, Kind::File, items)?;
        list.select_best(&buffer.text[start..buffer.cursor]);
        Some(list)
    }

    /// Selects the entry that is `typed` or else the first that starts with it, as Scramjet
    /// selects its best match; an argument's shown label counts too, as a model's id does.
    fn select_best(&mut self, typed: &str) {
        let labelled = matches!(self.kind, Kind::Argument);
        let any = |test: &dyn Fn(&str) -> bool| {
            (self.items.iter())
                .position(|item| test(&item.value) || (labelled && test(&item.label)))
        };
        let best = any(&|text| text == typed).or_else(|| any(&|text| text.starts_with(typed)));
        self.selected = best.unwrap_or(0);
    }

    /// The entries of the directory named by the word before the cursor whose names start with
    /// the rest of it, as Scramjet's `getFileSuggestions` lists them: relative to `root`, `~/` in
    /// the home directory, ignoring case, directories first. The word is all that follows a
    /// quote left open where a word starts, and an entry with a space or after it is quoted.
    pub(super) fn path(before: &str, root: &Path) -> Option<Self> {
        let line_start = before.rfind('\n').map_or(0, |at| at + 1);
        let line = &before[line_start..];
        let quote = file_search::open_quote(line)
            .filter(|&at| at == 0 || line[..at].ends_with(file_search::DELIMITERS));
        let start = line_start
            + quote.unwrap_or_else(|| line.rfind(file_search::DELIMITERS).map_or(0, |at| at + 1));
        let word = &before[start + usize::from(quote.is_some())..];
        let (shown, name) = match word.rfind('/') {
            Some(slash) => word.split_at(slash + 1),
            None if word == "~" => ("~/", ""),
            None => ("", word),
        };
        let directory = match shown.strip_prefix("~/") {
            Some(rest) => std::env::home_dir()?.join(rest),
            None => root.join(shown),
        };
        let name = name.to_lowercase();
        let mut items: Vec<(bool, Suggestion)> = fs::read_dir(directory)
            .ok()?
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let file = entry.file_name().into_string().ok()?;
                if !file.to_lowercase().starts_with(&name) {
                    return None;
                }
                // A link to a directory counts as one.
                let kind = entry.file_type().ok()?;
                let directory = kind.is_dir() || kind.is_symlink() && entry.path().is_dir();
                let label = if directory { format!("{file}/") } else { file };
                let value = format!("{shown}{label}");
                let value = match quote.is_some() || value.contains(' ') {
                    true => format!("\"{value}\""),
                    false => value,
                };
                Some((
                    directory,
                    Suggestion {
                        value,
                        label,
                        description: String::new(),
                    },
                ))
            })
            .collect();
        items.sort_by_cached_key(|(directory, item)| (!directory, item.label.to_lowercase()));
        Self::new(
            start,
            Kind::Path,
            items.into_iter().map(|(_, item)| item).collect(),
        )
    }

    fn new(start: usize, kind: Kind, items: Vec<Suggestion>) -> Option<Self> {
        (!items.is_empty()).then_some(Self {
            start,
            kind,
            items,
            selected: 0,
        })
    }

    pub(super) fn select(&mut self, up: bool) {
        let count = self.items.len();
        self.selected = (self.selected + if up { count - 1 } else { 1 }) % count;
    }

    pub(super) fn apply(self, buffer: &mut Buffer) {
        let item = &self.items[self.selected];
        let value = &item.value;
        if matches!(self.kind, Kind::Slash | Kind::Argument) {
            buffer.text.replace_range(self.start..buffer.cursor, value);
            buffer.cursor = self.start + value.len();
            return;
        }
        // As Scramjet: an `@` file is followed by a space, a directory not, so that its
        // entries can be completed next, inside its quotes when quoted, and the quote after the
        // cursor is the one a quoted entry closes.
        let directory = item.label.ends_with('/');
        let closed = value.ends_with('"');
        let typed = &buffer.text[self.start..buffer.cursor];
        let mut end = buffer.cursor;
        if closed
            && (typed.starts_with('"') || typed.starts_with("@\""))
            && buffer.text[end..].starts_with('"')
        {
            end += 1;
        }
        let suffix = if self.kind == Kind::File && !directory {
            " "
        } else {
            ""
        };
        buffer
            .text
            .replace_range(self.start..end, &format!("{value}{suffix}"));
        buffer.cursor = self.start + value.len() + suffix.len() - usize::from(directory && closed);
    }

    /// The rows under the prompt, as Scramjet's select list draws them: the selected one
    /// highlighted with `→ `, descriptions in a column, at most `most` entries, and the position
    /// when some are hidden.
    pub(super) fn rows(&self, width: usize, most: usize) -> Vec<String> {
        use super::style::{COMPLETION_SELECTED, MUTED, RESET};
        let width = width.saturating_sub(1);
        let count = self.items.len();
        let visible = count.min(most);
        let top = self
            .selected
            .saturating_sub(visible / 2)
            .min(count - visible);
        // Scramjet's commands' column fits their names; other lists' is 32 columns wide.
        let column = match self.kind {
            Kind::Slash => self
                .items
                .iter()
                .map(|item| text::visible(&item.label).width() + 2)
                .max(),
            _ => None,
        };
        let column = column.map_or(32, |column| column.clamp(12, 32));
        let mut rows: Vec<String> = (top..top + visible)
            .map(|index| {
                let item = &self.items[index];
                let room = width.saturating_sub(2 + column);
                let described = !item.description.is_empty() && room > 10;
                // As Scramjet's, a name before a description keeps 2 cells of its column free.
                let label_room = match described {
                    true => column - 2,
                    false => width.saturating_sub(2),
                };
                // File names and command descriptions come from the project.
                let label = text::clip(&text::visible(&item.label), label_room);
                let description = if !described {
                    String::new()
                } else {
                    let pad = " ".repeat(column.saturating_sub(label.width()));
                    format!(
                        "{pad}{}",
                        text::clip(&text::visible(&item.description), room)
                    )
                };
                if index == self.selected {
                    format!("{COMPLETION_SELECTED}→ {label}{description}{RESET}")
                } else if description.is_empty() {
                    format!("  {label}")
                } else {
                    format!("  {label}{MUTED}{description}{RESET}")
                }
            })
            .collect();
        if visible < count {
            let position = format!("  ({}/{count})", self.selected + 1);
            rows.push(format!("{MUTED}{}{RESET}", text::clip(&position, width)));
        }
        rows
    }
}

#[cfg(test)]
mod tests;
