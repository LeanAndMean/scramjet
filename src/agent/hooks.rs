//! Claude Code's hooks: the user's commands that its `hooks` setting runs before and after the
//! agent's tools and its subagents', as a prompt is sent and as a turn ends, given what happens as
//! JSON on their input, and able to block it, change it, ask the user or tell the model more.

use super::tools::{self, Call, Output};
use super::{Agent, AgentError, AgentUi, Answer, PROBE, Usage, mcp, subagent};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// The events run, as Claude Code names them.
pub const EVENTS: [&str; 15] = [
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "UserPromptSubmit",
    "Stop",
    "StopFailure",
    "SubagentStart",
    "SubagentStop",
    "SessionStart",
    "SessionEnd",
    "PreCompact",
    "PostCompact",
    "Interrupt",
    "Notification",
    "PermissionRequest",
];

/// Claude Code's other events (2.1.336), whose hooks are read and skipped.
const NOT_RUN: [&str; 20] = [
    "Setup",
    "InstructionsLoaded",
    "UserPromptExpansion",
    "PreSkillShellCommand",
    "MessageDisplay",
    "PostToolBatch",
    "PermissionDenied",
    "TaskCreated",
    "TaskCompleted",
    "TeammateIdle",
    "ConfigChange",
    "CwdChanged",
    "DirectoryAdded",
    "FileChanged",
    "WorktreeCreate",
    "WorktreeRemove",
    "PreModelSwitch",
    "PostModelSwitch",
    "Elicitation",
    "ElicitationResult",
];

/// Claude Code's time limit for a command hook.
const TIMEOUT: Duration = Duration::from_secs(600);

/// Claude Code's time limit for a `UserPromptSubmit` or `Interrupt` hook.
const PROMPT_TIMEOUT: Duration = Duration::from_secs(30);

/// The most of each `PreCompact` hook's output given to the summary, as Claude Code cuts it.
const INSTRUCTIONS_CHARS: usize = 10_000;

/// Claude Code's budget for `SessionEnd` hooks, and the most a hook's own timeout raises it to.
const SESSION_END_TIMEOUT: Duration = Duration::from_millis(1500);
const SESSION_END_MOST: Duration = Duration::from_secs(60);

/// How many times in a row `Stop` hooks may keep a turn going, as Claude Code caps them.
pub(super) const STOP_BLOCKS: usize = 8;

/// Set once the front end exits: a turn it stops then runs no `Interrupt` hooks, as Claude Code's.
static EXITING: AtomicBool = AtomicBool::new(false);

/// Marks the process as exiting, for the turns stopped from now on.
pub fn exiting() {
    EXITING.store(true, Ordering::SeqCst);
}

/// The most of a hook's output that is read.
const OUTPUT_BYTES: u64 = 64 * 1024;

/// What writes hooks' `terminalSequence`s to the terminal: the full screen's, while it is shown.
type Writer = Box<dyn Fn(String) + Send>;
static TERMINAL: Mutex<Option<Writer>> = Mutex::new(None);

/// Sets where hooks' `terminalSequence`s go from now on; none drops them, as Claude Code does
/// outside its interactive interface.
pub fn write_sequences(writer: Option<Writer>) {
    *TERMINAL.lock().unwrap_or_else(PoisonError::into_inner) = writer;
}

/// Claude Code's limit on a `terminalSequence`, in bytes.
const SEQUENCE_BYTES: usize = 4096;

/// `sequence` as Claude Code writes it, or `None` when anything in it is outside its allowlist:
/// bare BELs and OSC 0, 1, 2, 9, 99 and 777, each ended by BEL or ST, their text stripped of
/// control characters and written again, inside tmux's or screen's passthrough when `var` says
/// one is between. An OSC 9 that is not 9;4's progress may not start with a digit, which some
/// terminals read as another command.
fn terminal_sequence(sequence: &str, var: impl Fn(&str) -> Option<String>) -> Option<String> {
    if sequence.is_empty() || sequence.len() > SEQUENCE_BYTES {
        return None;
    }
    let set = |name| var(name).is_some_and(|value| !value.is_empty());
    let mux = match () {
        _ if set("TMUX") => Some("\x1bPtmux;"),
        _ if set("STY") => Some("\x1bP"),
        _ => None,
    };
    let kitty = var("TERM").as_deref() == Some("xterm-kitty") || set("KITTY_WINDOW_ID");
    let mut written = String::new();
    let mut rest = sequence;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('\x07') {
            written.push('\x07');
            rest = after;
            continue;
        }
        let body = rest.strip_prefix("\x1b]")?;
        let end = body.find(['\x07', '\x1b'])?;
        rest = match &body[end..] {
            after if after.starts_with('\x07') => &after[1..],
            after => after.strip_prefix("\x1b\\")?,
        };
        let (number, text) = body[..end].split_once(';').unwrap_or((&body[..end], ""));
        if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let number: u32 = number.parse().ok()?;
        if ![0, 1, 2, 9, 99, 777].contains(&number) {
            return None;
        }
        let text: String = (text.chars())
            .filter(|&c| c >= ' ' && c != '\x7f' && !('\u{80}'..='\u{9f}').contains(&c))
            .collect();
        if number == 9 && !progress(&text) && starts_with_digit(&text) {
            return None;
        }
        let ending = match kitty || (number == 99 && mux != Some("\x1bP")) {
            true => "\x1b\\",
            false => "\x07",
        };
        let osc = format!("\x1b]{number};{text}{ending}");
        match mux {
            Some(start) => {
                written += start;
                written += &osc.replace('\x1b', "\x1b\x1b");
                written += "\x1b\\";
            }
            None => written += &osc,
        }
    }
    Some(written)
}

/// Whether `text` is OSC 9;4's progress, as Claude Code's `4;[0-4](;(100|\d{1,2})?)?`.
fn progress(text: &str) -> bool {
    let Some(rest) = text
        .strip_prefix('4')
        .and_then(|rest| rest.strip_prefix(';'))
    else {
        return false;
    };
    let (state, value) = rest
        .split_once(';')
        .map_or((rest, None), |(s, v)| (s, Some(v)));
    let state_ok = matches!(state, "0" | "1" | "2" | "3" | "4");
    let value_ok = value.is_none_or(|value| {
        value.is_empty()
            || value == "100"
            || (value.len() <= 2 && value.bytes().all(|byte| byte.is_ascii_digit()))
    });
    state_ok && value_ok
}

/// Whether `text` starts with a number, after spaces and an optional sign.
fn starts_with_digit(text: &str) -> bool {
    let text =
        text.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{180e}' || c == '\u{200b}');
    let text = text.strip_prefix(['+', '-']).unwrap_or(text);
    text.chars().next().is_some_and(char::is_numeric)
}

/// Writes the `terminalSequence` of what a hook printed, if it is a JSON object with one in the
/// allowlist, to the terminal, whatever its exit code and its event, as Claude Code does.
fn write_sequence(ran: &Result<Exited, String>) {
    let Ok(exited) = ran else {
        return;
    };
    let stdout = exited.stdout.trim();
    if !(stdout.starts_with('{') && stdout.ends_with('}')) {
        return;
    }
    let Ok(answer) = serde_json::from_str::<Map<String, Value>>(stdout) else {
        return;
    };
    let Some(sequence) = answer.get("terminalSequence").and_then(Value::as_str) else {
        return;
    };
    let terminal = TERMINAL.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(write) = terminal.as_ref()
        && let Some(sequence) = terminal_sequence(sequence, |name| std::env::var(name).ok())
    {
        write(sequence);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    PreToolUse,
    PostToolUse,
    PostToolUseFailure,
    UserPromptSubmit,
    Stop,
    StopFailure,
    SubagentStart,
    SubagentStop,
    /// Its matcher names the source: `startup`, `resume`, `clear`, `compact` or `fork`.
    SessionStart,
    /// Its matcher names the reason: `clear`, `resume`, `prompt_input_exit` or `other`.
    SessionEnd,
    /// Its matcher names the trigger: `manual` (`/compact`) or `auto`.
    PreCompact,
    /// Its matcher names the trigger, as `PreCompact`'s.
    PostCompact,
    /// Its matcher names the source: `user` for the user's stop.
    Interrupt,
    /// Its matcher names the notification's type: `permission_prompt` or `idle_prompt`.
    Notification,
    /// Matched on the tool's name, as the tools' events are.
    PermissionRequest,
}

impl Event {
    const ALL: [Self; 15] = [
        Self::PreToolUse,
        Self::PostToolUse,
        Self::PostToolUseFailure,
        Self::UserPromptSubmit,
        Self::Stop,
        Self::StopFailure,
        Self::SubagentStart,
        Self::SubagentStop,
        Self::SessionStart,
        Self::SessionEnd,
        Self::PreCompact,
        Self::PostCompact,
        Self::Interrupt,
        Self::Notification,
        Self::PermissionRequest,
    ];

    fn name(self) -> &'static str {
        EVENTS[self as usize]
    }

    /// Whether its matcher is read: Claude Code runs every hook of an event without one.
    fn matched(self) -> bool {
        !matches!(self, Self::UserPromptSubmit | Self::Stop)
    }

    /// How long `command` may run: its own `timeout`, else the event's. `SessionEnd` hooks,
    /// which hold up leaving, share Claude Code's budget: 1.5 s, raised by a hook's own timeout
    /// up to a minute, or `CLAUDE_CODE_SESSIONEND_HOOKS_TIMEOUT_MS` in place of both.
    fn limit(self, command: &Command) -> Duration {
        match self {
            Self::UserPromptSubmit | Self::Interrupt => command.timeout.unwrap_or(PROMPT_TIMEOUT),
            Self::SessionEnd => {
                let budget = (std::env::var("CLAUDE_CODE_SESSIONEND_HOOKS_TIMEOUT_MS").ok())
                    .and_then(|ms| ms.trim().parse().ok())
                    .map(Duration::from_millis);
                match budget {
                    Some(budget) => command.timeout.unwrap_or(budget).min(budget),
                    None => (command.timeout)
                        .map_or(SESSION_END_TIMEOUT, |given| given.min(SESSION_END_MOST)),
                }
            }
            _ => command.timeout.unwrap_or(TIMEOUT),
        }
    }
}

#[derive(Clone, Debug)]
enum Matcher {
    All,
    /// `Bash|Edit`: names compared whole.
    Names(Vec<String>),
    Pattern(regex::Regex),
}

impl Matcher {
    /// As Claude Code reads one: none, `""` or `*` matches every tool, names (letters, digits,
    /// `_`, `-` and spaces) between `|` or `,` are names, anything else a regular expression
    /// found anywhere in the name. `narrow`, as for `StopFailure`, takes only letters, digits,
    /// `_` and `|` as names.
    fn read(matcher: &str, narrow: bool) -> Result<Self, String> {
        let names = |c: char| match narrow {
            true => c.is_ascii_alphanumeric() || "_|".contains(c),
            false => c.is_ascii_alphanumeric() || "_|, -".contains(c),
        };
        match matcher.trim() {
            "" | "*" => Ok(Self::All),
            names_only if names_only.chars().all(names) => Ok(Self::Names(
                (names_only.split(['|', ',']).map(str::trim))
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned)
                    .collect(),
            )),
            _ => regex::Regex::new(matcher)
                .map(Self::Pattern)
                .map_err(|_| "is not a regular expression".to_owned()),
        }
    }

    fn matches(&self, names: &[String]) -> bool {
        match self {
            Self::All => true,
            Self::Names(given) => given.iter().any(|name| names.contains(name)),
            Self::Pattern(pattern) => names.iter().any(|name| pattern.is_match(name)),
        }
    }
}

/// A hook's `if`: a permission rule, `Tool` or `Tool(pattern)`, that the call must match.
#[derive(Clone, Debug, PartialEq)]
struct Rule {
    tool: String,
    pattern: Option<String>,
}

impl Rule {
    fn read(rule: &str) -> Option<Self> {
        let rule = rule.trim();
        let (tool, pattern) = match rule.split_once('(') {
            Some((tool, rest)) => (tool, Some(rest.strip_suffix(')')?)),
            None => (rule, None),
        };
        let tool = tool.trim();
        (!tool.is_empty() && !tool.contains(char::is_whitespace)).then(|| Self {
            tool: tool.to_owned(),
            pattern: pattern
                .map(str::trim)
                .filter(|pattern| !pattern.is_empty() && *pattern != "*")
                .map(str::to_owned),
        })
    }

    /// Whether `call`, whose tool has `names`, matches: a shell command when any of its parts
    /// matches the pattern (or it has a part that cannot be read, `$(…)` or backticks), a file
    /// tool's path as `.gitignore` reads the pattern from `cwd`. A pattern on another tool is not
    /// read, as Claude Code runs a hook whose `if` it cannot apply.
    fn matches(&self, call: &Call, names: &[String], cwd: &Path) -> bool {
        if !names.contains(&self.tool) {
            return false;
        }
        let Some(pattern) = &self.pattern else {
            return true;
        };
        if tools::is_shell(call.name) {
            let command = call.arguments["command"].as_str().unwrap_or_default();
            return command.contains("$(")
                || command.contains('`')
                || commands(command).any(|part| wildcard(pattern, part));
        }
        match file_path(call, cwd) {
            Some(path) => path_matches(pattern, &path, cwd),
            None => true,
        }
    }
}

/// A shell command's simple commands, without the variables set before each.
fn commands(command: &str) -> impl Iterator<Item = &str> {
    (command.split(['\n', ';', '|', '&']))
        .map(|part| {
            let mut part = part.trim();
            while let Some((first, rest)) = part.split_once(char::is_whitespace)
                && first.contains('=')
                && !first.starts_with('=')
            {
                part = rest.trim_start();
            }
            part
        })
        .filter(|part| !part.is_empty())
}

/// Whether `text` matches the permission pattern `pattern`: `*` any text, `prefix:*` the
/// prefix's words, `word *` the word alone too.
fn wildcard(pattern: &str, text: &str) -> bool {
    if let Some(prefix) = pattern.strip_suffix(":*") {
        return text == prefix || text.starts_with(&format!("{prefix} "));
    }
    if let Some(word) = pattern.strip_suffix(" *")
        && !word.contains('*')
        && text == word
    {
        return true;
    }
    let escaped: Vec<String> = pattern.split('*').map(regex::escape).collect();
    regex::Regex::new(&format!("^{}$", escaped.join(".*"))).is_ok_and(|regex| regex.is_match(text))
}

/// Whether the file `path` matches a file rule's `pattern`: `//` from the filesystem's root,
/// `~/` from the home directory, else from `cwd`, read as a `.gitignore` line.
fn path_matches(pattern: &str, path: &Path, cwd: &Path) -> bool {
    let home = std::env::home_dir();
    let (base, line) = if let Some(rest) = pattern.strip_prefix("//") {
        (PathBuf::from("/"), format!("/{rest}"))
    } else if let (Some(rest), Some(home)) = (pattern.strip_prefix("~/"), home) {
        (home, format!("/{rest}"))
    } else {
        (cwd.to_owned(), pattern.to_owned())
    };
    let Ok(relative) = path.strip_prefix(&base) else {
        return false;
    };
    let mut builder = ignore::gitignore::GitignoreBuilder::new(&base);
    if builder.add_line(None, &line).is_err() {
        return false;
    }
    (builder.build()).is_ok_and(|ignore| {
        ignore
            .matched_path_or_any_parents(relative, false)
            .is_ignore()
    })
}

#[derive(Clone, Debug)]
struct Group {
    event: Event,
    matcher: Matcher,
    /// The matcher as the file gives it, empty for none.
    given: String,
    /// The `hooks/hooks.json` that gives it, none for the settings'.
    file: Option<PathBuf>,
    commands: Vec<Command>,
}

/// A hook as `/hooks` lists it.
#[derive(Clone, Debug)]
pub struct Listed {
    pub event: &'static str,
    /// As the file gives it, empty for none; not read for `UserPromptSubmit` and `Stop`.
    pub matcher: String,
    /// Whether the event reads its matcher.
    pub matched: bool,
    pub command: Command,
    /// How long it may run.
    pub limit: Duration,
    /// The `hooks/hooks.json` that gives it, none for the settings'.
    pub file: Option<PathBuf>,
    /// Whether the user's approval covers it, for a project's own.
    pub approval: Option<super::ProjectApproval>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    /// The shell command, or with `args` the program.
    pub command: String,
    /// Claude Code's exec form: the program's arguments, run with no shell.
    pub args: Option<Vec<String>>,
    /// The hook's own `timeout`, if it gives one.
    pub timeout: Option<Duration>,
    /// `if`.
    rule: Option<Rule>,
    /// `onFailure: "block"`: a hook that fails, or runs out of time, blocks what it was for.
    blocks: bool,
    /// `async`: run without waiting for it, what it says not read.
    background: bool,
    /// The command set or Claude Code plugin whose `hooks/hooks.json` gives it.
    plugin: Option<Arc<Plugin>>,
}

/// A command set's or a Claude Code plugin's directories, as its hooks see them.
#[derive(Clone, Debug, PartialEq)]
pub struct Plugin {
    /// `CLAUDE_PLUGIN_ROOT`.
    pub root: PathBuf,
    /// `CLAUDE_PLUGIN_DATA`, made when a hook names it.
    pub data: Option<PathBuf>,
}

impl Command {
    /// Whether it is the same handler as `other`, which runs once for both. A plugin's copy
    /// stays separate, as in Claude Code.
    fn same(&self, other: &Self) -> bool {
        (self.command == other.command && self.args == other.args)
            && (self.rule == other.rule && self.plugin == other.plugin)
    }

    /// As the user sees it in what is said of its run.
    pub fn shown(&self) -> String {
        match &self.args {
            Some(args) => std::iter::once(self.command.as_str())
                .chain(args.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join(" "),
            None => self.command.clone(),
        }
    }
}

/// The settings' hooks, in the order the files and their lists give them.
#[derive(Clone, Debug, Default)]
pub struct Hooks {
    groups: Vec<Group>,
}

impl Hooks {
    /// Reads Claude Code's `hooks` setting from the file `path`, warning of what it leaves out:
    /// what is wrong, each in a warning, and what Scramjet does not run, all in one.
    pub fn read(value: &Value, path: &str, warnings: &mut Vec<String>) -> Self {
        let mut hooks = Self::default();
        let events = match value {
            Value::Null => return hooks,
            Value::Object(events) => events,
            _ => {
                warnings.push(format!(
                    "{path}: hooks must be an object of events, each a list of matchers with \
                     their hooks; ignored"
                ));
                return hooks;
            }
        };
        let mut skipped = Skipped::default();
        for (name, groups) in events {
            let Some(event) = EVENTS.iter().position(|known| known == name) else {
                match NOT_RUN.contains(&name.as_str()) {
                    true => skipped.events.push(name.clone()),
                    false => warnings.push(format!(
                        "{path}: hooks.{name} is not one of Claude Code's events; ignored"
                    )),
                }
                continue;
            };
            let event = Event::ALL[event];
            let Some(groups) = groups.as_array() else {
                warnings.push(format!(
                    "{path}: hooks.{name} must be a list of matchers with their hooks; ignored"
                ));
                continue;
            };
            for (at, group) in groups.iter().enumerate() {
                let place = format!("{path}: hooks.{name}[{at}]");
                if let Some(group) = read_group(event, group, &place, &mut skipped, warnings) {
                    hooks.groups.push(group);
                }
            }
        }
        if let Some(said) = skipped.said() {
            warnings.push(format!("{path}: Scramjet does not run {said}; skipped"));
        }
        hooks
    }

    /// The hooks of the command set or Claude Code plugin `plugin`, from its `hooks/hooks.json`
    /// (`{"hooks": …}`), none without one.
    pub fn of_plugin(plugin: Plugin, warnings: &mut Vec<String>) -> Self {
        let path = plugin.root.join("hooks").join("hooks.json");
        Self::of_file(&path, Some(plugin), false, warnings)
            .map_or_else(Self::default, |(hooks, _)| hooks)
    }

    /// The hooks of the file `path` (`{"hooks": …}`), with the digest approvals record of it:
    /// of its text, or with `settings`, a settings file of Claude Code's that it also rewrites for
    /// other reasons, of its `hooks` alone. None without the file; none in a file that says
    /// `disableAllHooks`. `plugin`'s directories are those its hooks see.
    fn of_file(
        path: &Path,
        plugin: Option<Plugin>,
        settings: bool,
        warnings: &mut Vec<String>,
    ) -> Option<(Self, String)> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
            Err(error) => {
                warnings.push(format!("could not read {}: {error}", path.display()));
                return None;
            }
        };
        let mut digest = super::approvals::digest(&text);
        let shown = path.display().to_string();
        let value = match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(file)) if file.get("disableAllHooks") == Some(&Value::Bool(true)) => {
                return Some((Self::default(), digest));
            }
            Ok(Value::Object(file)) => file.get("hooks").cloned().unwrap_or_default(),
            Ok(_) => {
                warnings.push(format!(
                    "{shown}: must be an object with \"hooks\"; ignored"
                ));
                return Some((Self::default(), digest));
            }
            Err(error) => {
                warnings.push(format!("{shown}: {error}; ignored"));
                return Some((Self::default(), digest));
            }
        };
        let mut hooks = Self::read(&value, &shown, warnings);
        if settings {
            digest = super::approvals::digest(&value.to_string());
        }
        let plugin = plugin.map(Arc::new);
        for group in &mut hooks.groups {
            group.file = Some(path.to_path_buf());
            for command in &mut group.commands {
                command.plugin = plugin.clone();
            }
        }
        Some((hooks, digest))
    }

    pub fn extend(&mut self, other: Self) {
        self.groups.extend(other.groups);
    }

    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// Every hook, by event in `EVENTS`' order, each event's in the order they are read.
    pub fn listed(&self) -> Vec<Listed> {
        let mut groups: Vec<&Group> = self.groups.iter().collect();
        groups.sort_by_key(|group| group.event as usize);
        (groups.into_iter())
            .flat_map(|group| {
                (group.commands.iter()).map(|command| Listed {
                    event: group.event.name(),
                    matcher: group.given.clone(),
                    matched: group.event.matched(),
                    command: command.clone(),
                    limit: group.event.limit(command),
                    file: group.file.clone(),
                    approval: None,
                })
            })
            .collect()
    }

    /// The commands run for `event` on `call`, whose tool has `names`, each handler once.
    fn matching(&self, event: Event, call: &Call, names: &[String], cwd: &Path) -> Vec<&Command> {
        self.found(event, names, |rule| rule.matches(call, names, cwd))
    }

    /// The commands run for `event`, an event not of a tool, on `value`, what its matcher is
    /// read against (none when it reads none). A hook with an `if` does not run there, as in
    /// Claude Code.
    fn matching_on(&self, event: Event, value: Option<&str>) -> Vec<&Command> {
        let values: Vec<String> = value.into_iter().map(str::to_owned).collect();
        self.found(event, &values, |_| false)
    }

    fn found(&self, event: Event, names: &[String], rule: impl Fn(&Rule) -> bool) -> Vec<&Command> {
        let mut found: Vec<&Command> = Vec::new();
        for group in self.groups.iter().filter(|group| group.event == event) {
            if event.matched() && !group.matcher.matches(names) {
                continue;
            }
            for command in &group.commands {
                let applies = command.rule.as_ref().is_none_or(&rule);
                if applies && !found.iter().any(|seen| seen.same(command)) {
                    found.push(command);
                }
            }
        }
        found
    }
}

/// What a file's hooks have that Scramjet does not run.
#[derive(Default)]
struct Skipped {
    events: Vec<String>,
    /// Handler types, and fields that change what a handler is.
    kinds: Vec<String>,
}

impl Skipped {
    fn said(&self) -> Option<String> {
        let list = |names: &[String]| match names {
            [one] => one.clone(),
            [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
            [] => String::new(),
        };
        let mut kinds: Vec<String> = Vec::new();
        for kind in &self.kinds {
            if !kinds.contains(kind) {
                kinds.push(kind.clone());
            }
        }
        match (self.events.is_empty(), kinds.is_empty()) {
            (true, true) => None,
            (false, true) => Some(format!("{} hooks", list(&self.events))),
            (true, false) => Some(format!("{} hooks", list(&kinds))),
            (false, false) => Some(format!(
                "{} hooks, nor {} hooks",
                list(&self.events),
                list(&kinds)
            )),
        }
    }
}

fn read_group(
    event: Event,
    group: &Value,
    place: &str,
    skipped: &mut Skipped,
    warnings: &mut Vec<String>,
) -> Option<Group> {
    let Some(group) = group.as_object() else {
        warnings.push(format!(
            "{place} must be an object with \"matcher\" and \"hooks\"; ignored"
        ));
        return None;
    };
    let matcher = match group.get("matcher") {
        None | Some(Value::Null) => Matcher::All,
        Some(_) if !event.matched() => Matcher::All,
        Some(Value::String(matcher)) => match Matcher::read(matcher, event == Event::StopFailure) {
            Ok(matcher) => matcher,
            Err(why) => {
                warnings.push(format!("{place}.matcher {why}; ignored"));
                return None;
            }
        },
        Some(_) => {
            warnings.push(format!(
                "{place}.matcher must be a tool's name or a pattern; ignored"
            ));
            return None;
        }
    };
    let Some(listed) = group.get("hooks").and_then(Value::as_array) else {
        warnings.push(format!("{place}.hooks must be a list of hooks; ignored"));
        return None;
    };
    let commands: Vec<Command> = (listed.iter().enumerate())
        .filter_map(|(at, hook)| {
            read_command(hook, &format!("{place}.hooks[{at}]"), skipped, warnings)
        })
        .collect();
    let given = group.get("matcher").and_then(Value::as_str).unwrap_or("");
    (!commands.is_empty()).then_some(Group {
        event,
        matcher,
        given: given.trim().to_owned(),
        file: None,
        commands,
    })
}

fn read_command(
    hook: &Value,
    place: &str,
    skipped: &mut Skipped,
    warnings: &mut Vec<String>,
) -> Option<Command> {
    let Some(hook) = hook.as_object() else {
        warnings.push(format!("{place} must be an object; ignored"));
        return None;
    };
    match hook.get("type").and_then(Value::as_str) {
        Some("command") => {}
        Some(kind @ ("prompt" | "agent" | "http" | "mcp_tool")) => {
            skipped.kinds.push(format!("\"{kind}\""));
            return None;
        }
        _ => {
            warnings.push(format!("{place}.type must be \"command\"; ignored"));
            return None;
        }
    }
    if hook.get("asyncRewake").and_then(Value::as_bool) == Some(true) {
        skipped.kinds.push("asyncRewake".to_owned());
        return None;
    }
    if let Some(shell) = hook.get("shell").and_then(Value::as_str)
        && shell != "bash"
    {
        skipped.kinds.push(format!("\"{shell}\" shell"));
        return None;
    }
    let Some(command) =
        (hook.get("command").and_then(Value::as_str)).filter(|command| !command.trim().is_empty())
    else {
        warnings.push(format!("{place}.command must be a command; ignored"));
        return None;
    };
    let args = match hook.get("args") {
        None | Some(Value::Null) => None,
        Some(Value::Array(args)) if args.iter().all(Value::is_string) => Some(
            (args.iter())
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
        ),
        Some(_) => {
            warnings.push(format!("{place}.args must be a list of strings; ignored"));
            return None;
        }
    };
    let timeout = match hook.get("timeout") {
        None | Some(Value::Null) => None,
        Some(seconds) => match seconds.as_f64().filter(|seconds| *seconds > 0.0) {
            Some(seconds) => Some(Duration::from_secs_f64(seconds.min(86_400.0))),
            None => {
                warnings.push(format!("{place}.timeout must be seconds, above 0; ignored"));
                return None;
            }
        },
    };
    let rule = match hook.get("if") {
        None | Some(Value::Null) => None,
        Some(Value::String(rule)) => match Rule::read(rule) {
            Some(rule) => Some(rule),
            None => {
                warnings.push(format!(
                    "{place}.if must be a permission rule, such as \"Bash(git *)\"; ignored"
                ));
                return None;
            }
        },
        Some(_) => {
            warnings.push(format!("{place}.if must be a permission rule; ignored"));
            return None;
        }
    };
    let blocks = match hook.get("onFailure").and_then(Value::as_str) {
        None | Some("continue") => false,
        Some("block") => true,
        Some(_) => {
            warnings.push(format!(
                "{place}.onFailure must be \"continue\" or \"block\"; ignored"
            ));
            return None;
        }
    };
    Some(Command {
        command: command.to_owned(),
        args,
        timeout,
        rule,
        blocks,
        background: hook.get("async").and_then(Value::as_bool) == Some(true),
        plugin: None,
    })
}

/// The hooks of the installed `sets` and Claude Code's plugins on among them, in their order, and
/// what is wrong in them. A project's own sets' are not run.
pub(super) fn of_sets(sets: &[super::Set]) -> (Hooks, Vec<super::Problem>) {
    let (mut hooks, mut problems) = (Hooks::default(), Vec::new());
    for set in sets
        .iter()
        .filter(|set| set.origin != super::Origin::Project)
    {
        let mut warnings = Vec::new();
        let plugin = Plugin {
            root: set.directory.clone(),
            data: set.data.clone(),
        };
        hooks.extend(Hooks::of_plugin(plugin, &mut warnings));
        let file = set.directory.join("hooks").join("hooks.json");
        problems.extend((warnings.into_iter()).map(|text| super::Problem::in_file(text, &file)));
    }
    (hooks, problems)
}

/// The hooks of Claude Code's user settings, `settings.json` in its directory `claude` (none
/// without one), run as the user's own, and what is wrong in them.
pub(super) fn of_claude_user(claude: Option<&Path>) -> (Hooks, Vec<super::Problem>) {
    let Some(path) = claude.map(|claude| claude.join("settings.json")) else {
        return Default::default();
    };
    let mut warnings = Vec::new();
    let hooks = Hooks::of_file(&path, None, true, &mut warnings);
    let problems = (warnings.into_iter()).map(|text| super::Problem::in_file(text, &path));
    (
        hooks.map(|(hooks, _)| hooks).unwrap_or_default(),
        problems.collect(),
    )
}

/// A project's settings files of Claude Code's, which give it hooks; not the user's own, when
/// the project is the home directory.
fn claude_project_files(root: &Path) -> Vec<PathBuf> {
    let user = super::login::claude_directory().map(|claude| claude.join("settings.json"));
    ["settings.json", "settings.local.json"]
        .map(|name| root.join(".claude").join(name))
        .into_iter()
        .filter(|path| Some(path) != user.as_ref())
        .collect()
}

/// How many hooks Claude Code's settings files give, the user's and the project `root`'s.
pub(super) fn claude_found(root: &Path) -> usize {
    if super::bare() {
        return 0;
    }
    let user = super::login::claude_directory().map(|claude| claude.join("settings.json"));
    (user.into_iter().chain(claude_project_files(root)))
        .filter_map(|path| Hooks::of_file(&path, None, true, &mut Vec::new()))
        .map(|(hooks, _)| hooks.listed().len())
        .sum()
}

/// A file of a project's own hooks, which run only once the user approves them as they are.
#[derive(Clone, Debug)]
pub(super) struct ProjectFile {
    pub path: PathBuf,
    /// Of the text read, as approvals record it.
    pub digest: String,
    pub approval: super::ProjectApproval,
    pub hooks: Hooks,
}

/// The hooks a project gives itself, each file's with whether `approvals` covers it as it is:
/// the project's `.scramjet/hooks.json` (`{"hooks": …}`, as Codex's `.codex/hooks.json`), with
/// `claude` Claude Code's `.claude/settings.json` and `.claude/settings.local.json`, then the
/// `hooks/hooks.json` of its own sets in `sets`; and what is wrong in them. A file with no hook
/// is left out.
pub(super) fn of_project(
    root: &Path,
    sets: &[super::Set],
    claude: bool,
    approvals: &super::approvals::Approvals,
) -> (Vec<ProjectFile>, Vec<super::Problem>) {
    let own = (sets.iter())
        .filter(|set| set.origin == super::Origin::Project)
        .map(|set| {
            let plugin = Plugin {
                root: set.directory.clone(),
                data: set.data.clone(),
            };
            (
                set.directory.join("hooks").join("hooks.json"),
                Some(plugin),
                false,
            )
        });
    let claude = match claude {
        true => claude_project_files(root),
        false => Vec::new(),
    };
    let files = std::iter::once((root.join(".scramjet").join("hooks.json"), None, false))
        .chain(claude.into_iter().map(|path| (path, None, true)))
        .chain(own);
    let (mut found, mut problems) = (Vec::new(), Vec::new());
    for (path, plugin, settings) in files {
        let mut warnings = Vec::new();
        let read = Hooks::of_file(&path, plugin, settings, &mut warnings);
        problems.extend((warnings.into_iter()).map(|text| super::Problem::in_file(text, &path)));
        let Some((hooks, digest)) = read.filter(|(hooks, _)| !hooks.is_empty()) else {
            continue;
        };
        let approval = match approvals.file_approved(&path, &digest) {
            true => super::ProjectApproval::Approved,
            false if approvals.file_known(&path) => super::ProjectApproval::Changed,
            false => super::ProjectApproval::NotApproved,
        };
        found.push(ProjectFile {
            path,
            digest,
            approval,
            hooks,
        });
    }
    (found, problems)
}

/// What needs the user in a project's own hooks: each file whose hooks do not run until they
/// approve them.
pub(super) fn unapproved(files: &[ProjectFile]) -> Vec<super::Problem> {
    (files.iter())
        .filter_map(|file| {
            let why = match file.approval {
                super::ProjectApproval::Approved => return None,
                super::ProjectApproval::Changed => {
                    "changed since you approved this project's hooks"
                }
                super::ProjectApproval::NotApproved => "this project's hooks are not approved",
            };
            let text = format!(
                "{}: {why}, so they do not run; /hooks approves them",
                file.path.display()
            );
            Some(super::Problem::in_file(text, &file.path))
        })
        .collect()
}

/// The hooks with what their input says of the session.
#[derive(Clone, Debug)]
pub(super) struct Bound {
    pub hooks: Arc<Hooks>,
    pub session_id: String,
    pub transcript: PathBuf,
    /// Claude Code's `permission_mode`: `default` asking, else `bypassPermissions`.
    pub mode: &'static str,
    /// `CLAUDE_PROJECT_DIR`.
    pub project: PathBuf,
    /// The subagent the calls are of, if any: its `agent_id` and `agent_type`.
    pub agent: Option<(String, String)>,
    /// Set by a tool's hook saying `continue: false`, with its `stopReason`: the turn (or the
    /// subagent) ends after the calls.
    pub stopped: Stopped,
    /// Claude Code's `session_crons` for `Stop` and `SubagentStop`: the session's `/loop`.
    pub crons: Vec<Value>,
}

/// Where a tool's hook leaves `continue: false`'s reason for the loop running the calls.
#[derive(Clone, Debug, Default)]
pub(super) struct Stopped(Arc<std::sync::Mutex<Option<String>>>);

impl Stopped {
    fn set(&self, reason: String) {
        let mut stopped = self.0.lock().unwrap_or_else(|e| e.into_inner());
        stopped.get_or_insert(reason);
    }

    pub fn is_set(&self) -> bool {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    /// The reason a hook stopped the calls with, if one did, leaving none.
    pub fn take(&self) -> Option<String> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

/// What one hook's run says, as Claude Code reads its exit code and output.
#[derive(Default)]
struct Said {
    /// For the model: exit code 2's error output, a `deny` or `block` with its reason.
    blocking: Option<String>,
    decision: Option<&'static str>,
    reason: Option<String>,
    updated: Option<Value>,
    output: Option<Value>,
    context: Option<String>,
    /// That error output or reason alone, for the user.
    why: Option<String>,
    /// What it printed on exit 0, when not JSON: for the model after `UserPromptSubmit`.
    plain: Option<String>,
    /// `continue: false`, with its `stopReason`: the turn ends.
    stop: Option<String>,
    /// `UserPromptSubmit`'s `suppressOriginalPrompt`.
    suppress: bool,
    /// `PermissionRequest`'s `interrupt` with its `deny`: the turn ends.
    interrupt: bool,
}

/// What `PermissionRequest` hooks decide of a call the user is about to be asked of.
pub(super) enum Permission {
    /// None decided: the user is asked.
    Ask,
    /// One allowed it, with the call's arguments from its `updatedInput` if it gave them.
    Allow(Option<Value>),
    /// One denied it: the call's result.
    Deny(Output),
}

impl Bound {
    /// The hooks for `agent`'s calls, a subagent's `agent_type` (its name).
    pub fn for_agent(&self, agent: &str) -> Self {
        static AGENTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let number = AGENTS.fetch_add(1, Ordering::Relaxed);
        let id = format!("{}-{number}", std::process::id());
        Self {
            agent: Some((id, agent.to_owned())),
            stopped: Stopped::default(),
            ..self.clone()
        }
    }

    /// Runs `call` in `cwd` with `run` between the hooks matching it: `PreToolUse` before, which
    /// may block it, change its arguments or ask the user; `PostToolUse` after, or
    /// `PostToolUseFailure` for a failed result, which may tell the model more or replace it.
    /// Either may say `continue: false`, which does not block the call but ends the turn after
    /// it (`stopped`), its `stopReason` told to the user and kept in the result.
    pub fn around(
        &self,
        call: &Call,
        cwd: &Path,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
        run: impl FnOnce(&Call, &mut dyn AgentUi) -> (Output, Usage),
    ) -> (Output, Usage) {
        let names = names(call);
        let mut told: Vec<String> = Vec::new();
        let mut stops: Vec<String> = Vec::new();
        let (changed, permitted);
        let mut call = call;
        let before = self.hooks.matching(Event::PreToolUse, call, &names, cwd);
        if !before.is_empty() {
            let event = Event::PreToolUse;
            let label = format!("{}:{}", event.name(), names[0]);
            let input = self.tool_event(call, &names, cwd);
            let said = self.run(
                event,
                &label,
                &before,
                input,
                cwd,
                &mut |text| ui.notice(text),
                cancel,
            );
            stops.extend(stop_of(&label, &said));
            let blocked: Vec<&str> = (said.iter())
                .filter_map(|said| said.blocking.as_deref())
                .collect();
            if !blocked.is_empty() {
                let output = Output::failure(blocked.join("\n"));
                return (self.stopping_with(output, stops, ui), Usage::default());
            }
            if let Some(updated) = said.iter().find_map(|said| said.updated.clone()) {
                changed = Call {
                    name: call.name,
                    arguments: arguments(call, updated, cwd),
                };
                call = &changed;
            }
            let decided = |decision| said.iter().find(|said| said.decision == Some(decision));
            if let Some(asking) = decided("ask") {
                let reason = asking.reason.clone().unwrap_or_default();
                match self.permission(call, cwd, ui, cancel) {
                    Permission::Deny(output) => {
                        return (self.stopping_with(output, stops, ui), Usage::default());
                    }
                    Permission::Allow(Some(arguments)) => {
                        permitted = Call {
                            name: call.name,
                            arguments,
                        };
                        call = &permitted;
                    }
                    Permission::Allow(None) => {}
                    Permission::Ask if ask(call, &reason, cwd, ui, cancel) => {}
                    Permission::Ask => {
                        let output = Output::failure("The user denied this tool call.".to_owned());
                        return (self.stopping_with(output, stops, ui), Usage::default());
                    }
                }
            }
            told.extend(
                (said.into_iter())
                    .filter_map(|said| said.context.map(|context| additional(&label, &context))),
            );
        }
        let started = Instant::now();
        let (mut output, usage) = run(call, ui);
        let took = started.elapsed();
        let event = match output.failed {
            true => Event::PostToolUseFailure,
            false => Event::PostToolUse,
        };
        let after = self.hooks.matching(event, call, &names, cwd);
        if !after.is_empty() && !cancel.load(Ordering::Relaxed) {
            let label = format!("{}:{}", event.name(), names[0]);
            let mut input = self.tool_event(call, &names, cwd);
            match event {
                Event::PostToolUseFailure => {
                    input["error"] = json!(output.text);
                    input["is_interrupt"] = json!(false);
                }
                _ => input["tool_response"] = tool_response(call, &output, cwd),
            }
            input["duration_ms"] = json!(took.as_millis() as u64);
            let said = self.run(
                event,
                &label,
                &after,
                input,
                cwd,
                &mut |text| ui.notice(text),
                cancel,
            );
            stops.extend(stop_of(&label, &said));
            for said in said {
                if let Some(replaced) = said.output.as_ref().and_then(output_text) {
                    output.text = replaced;
                }
                told.extend(said.blocking);
                told.extend(said.context.map(|context| additional(&label, &context)));
            }
        }
        if !told.is_empty() {
            output.text = format!("{}\n\n{}", output.text.trim_end(), told.join("\n"));
        }
        (self.stopping_with(output, stops, ui), usage)
    }

    /// Runs the `PermissionRequest` hooks matching `call`, as the user is about to be asked
    /// whether it may run, and reads their `decision`: a `deny` wins over an `allow`, and a hook
    /// failing with `onFailure: "block"` denies it. Their `continue: false`, or a `deny`'s
    /// `interrupt`, ends the turn after the call.
    pub fn permission(
        &self,
        call: &Call,
        cwd: &Path,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Permission {
        let event = Event::PermissionRequest;
        let names = names(call);
        let commands = self.hooks.matching(event, call, &names, cwd);
        if commands.is_empty() {
            return Permission::Ask;
        }
        let label = format!("{}:{}", event.name(), names[0]);
        let input = self.tool_event(call, &names, cwd);
        let said = self.run(
            event,
            &label,
            &commands,
            input,
            cwd,
            &mut |text| ui.notice(text),
            cancel,
        );
        let mut stops: Vec<String> = stop_of(&label, &said).into_iter().collect();
        let denied: Vec<&Said> = said.iter().filter(|said| said.blocking.is_some()).collect();
        if !denied.is_empty() {
            if let Some(interrupting) = denied.iter().find(|said| said.interrupt) {
                stops.push(match interrupting.why.as_deref().unwrap_or_default() {
                    "" => format!("A {label} hook stopped the turn."),
                    why => format!("A {label} hook stopped the turn: {why}"),
                });
            }
            let why: Vec<&str> = (denied.iter())
                .filter_map(|said| said.blocking.as_deref())
                .collect();
            let output = Output::failure(why.join("\n"));
            return Permission::Deny(self.stopping_with(output, stops, ui));
        }
        if let Some(first) = stops.first() {
            for stop in &stops {
                ui.notice(stop);
            }
            self.stopped.set(first.clone());
        }
        let Some(allowed) = said.iter().find(|said| said.decision == Some("allow")) else {
            return Permission::Ask;
        };
        let updated = (allowed.updated.clone()).map(|updated| arguments(call, updated, cwd));
        Permission::Allow(updated)
    }

    /// `output` with what `stops`, the tools' hooks' `continue: false`, say: told to the user
    /// and the model, the first one's reason left in `stopped` for the turn to end on.
    fn stopping_with(
        &self,
        mut output: Output,
        stops: Vec<String>,
        ui: &mut dyn AgentUi,
    ) -> Output {
        let Some(first) = stops.first() else {
            return output;
        };
        for stop in &stops {
            ui.notice(stop);
        }
        output.text = format!("{}\n\n{}", output.text.trim_end(), stops.join("\n"));
        self.stopped.set(first.clone());
        output
    }

    /// Runs the `UserPromptSubmit` hooks on `prompt`, as typed: what they tell the model, or
    /// `Err` with what the user is told when one blocks it, so that it is not sent.
    pub fn prompt_submitted(
        &self,
        prompt: &str,
        cwd: &Path,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Result<Vec<String>, String> {
        let event = Event::UserPromptSubmit;
        let commands = self.hooks.matching_on(event, None);
        if commands.is_empty() {
            return Ok(Vec::new());
        }
        let label = event.name();
        let input = json!({"prompt": prompt});
        let said = self.run(
            event,
            label,
            &commands,
            input,
            cwd,
            &mut |text| ui.notice(text),
            cancel,
        );
        let stopped = said.iter().any(|said| said.stop.is_some());
        if stopped || said.iter().any(|said| said.blocking.is_some()) {
            let why: Vec<&str> = (said.iter())
                .flat_map(|said| [said.why.as_deref(), said.stop.as_deref()])
                .flatten()
                .filter(|why| !why.is_empty())
                .collect();
            let mut text = match why.is_empty() {
                true => {
                    "A UserPromptSubmit hook blocked the prompt, which was not sent.".to_owned()
                }
                false => format!(
                    "A UserPromptSubmit hook blocked the prompt, which was not sent: {}",
                    why.join("\n")
                ),
            };
            if !said.iter().any(|said| said.suppress) {
                text.push_str(&format!("\nOriginal prompt: {prompt}"));
            }
            return Err(text);
        }
        Ok(told(label, said))
    }

    /// Runs the `Stop` hooks as the turn would end after `last`, the model's last text; `active`
    /// when they kept this turn going before. If any keeps it going, what for the model and for
    /// the user; none ends it when one says `continue: false`, its reason told to the user.
    pub fn stopping(
        &self,
        active: bool,
        last: Option<String>,
        cwd: &Path,
        notice: &mut dyn FnMut(&str),
        cancel: &AtomicBool,
    ) -> Option<(String, String)> {
        self.ending(Event::Stop, "the turn", active, last, cwd, notice, cancel)
    }

    /// Runs the `SubagentStart` hooks matching this subagent as it starts: what they tell it, at
    /// the start of its conversation.
    pub fn subagent_started(
        &self,
        cwd: &Path,
        notice: &mut dyn FnMut(&str),
        cancel: &AtomicBool,
    ) -> Vec<String> {
        let event = Event::SubagentStart;
        let Some((_, agent)) = &self.agent else {
            return Vec::new();
        };
        let commands = self.hooks.matching_on(event, Some(agent));
        if commands.is_empty() {
            return Vec::new();
        }
        let label = format!("{}:{agent}", event.name());
        let said = self.run(event, &label, &commands, json!({}), cwd, notice, cancel);
        (said.into_iter())
            .filter_map(|said| said.context.map(|context| additional(&label, &context)))
            .collect()
    }

    /// Runs the `SubagentStop` hooks matching this subagent as it would finish after `last`, its
    /// last text, as `Stop` hooks run where a turn would end.
    pub fn subagent_stopping(
        &self,
        active: bool,
        last: String,
        cwd: &Path,
        notice: &mut dyn FnMut(&str),
        cancel: &AtomicBool,
    ) -> Option<(String, String)> {
        let agent = self.agent.as_ref().map_or("", |(_, agent)| agent);
        let ending = format!("{agent}'s run");
        let event = Event::SubagentStop;
        self.ending(event, &ending, active, Some(last), cwd, notice, cancel)
    }

    /// `Stop` or `SubagentStop` hooks, which may keep `ending`, what would end, going.
    #[allow(clippy::too_many_arguments)]
    fn ending(
        &self,
        event: Event,
        ending: &str,
        active: bool,
        last: Option<String>,
        cwd: &Path,
        notice: &mut dyn FnMut(&str),
        cancel: &AtomicBool,
    ) -> Option<(String, String)> {
        let agent = self.agent.as_ref().map(|(_, agent)| agent.as_str());
        let commands = self.hooks.matching_on(event, agent);
        if commands.is_empty() {
            return None;
        }
        // Nothing Scramjet starts outlives the turn it ran in, so no task is in flight here.
        let mut input = json!({"stop_hook_active": active, "background_tasks": [],
            "session_crons": self.crons});
        if let Some(last) = last {
            input["last_assistant_message"] = json!(last);
        }
        let label = event.name();
        let said = self.run(event, label, &commands, input, cwd, notice, cancel);
        if let Some(reason) = said.iter().find_map(|said| said.stop.as_deref()) {
            if !reason.is_empty() {
                notice(&format!("A {label} hook ended {ending}: {reason}"));
            }
            return None;
        }
        let (mut told, mut shown) = (Vec::new(), Vec::new());
        for said in said {
            if let (Some(blocking), Some(why)) = (said.blocking, said.why) {
                told.push(blocking);
                shown.push(format!("{label} hook feedback: {why}"));
            }
            if let Some(context) = said.context {
                shown.push(format!("{label} hook says: {}", context.trim()));
                told.push(additional(label, &context));
            }
        }
        (!told.is_empty()).then(|| (told.join("\n"), shown.join("\n")))
    }

    /// Runs the `StopFailure` hooks matching `kind`, Claude Code's name for the provider's error
    /// that ended the turn, with its `details`; what they say is not read, as in Claude Code.
    pub fn stop_failed(
        &self,
        kind: &str,
        details: &str,
        cwd: &Path,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) {
        let event = Event::StopFailure;
        let commands = self.hooks.matching_on(event, Some(kind));
        if commands.is_empty() {
            return;
        }
        let input = json!({"error": kind, "error_details": details,
            "last_assistant_message": format!("API Error: {details}")});
        let label = format!("{}:{kind}", event.name());
        self.run(
            event,
            &label,
            &commands,
            input,
            cwd,
            &mut |text| ui.notice(text),
            cancel,
        );
    }

    /// Runs the `SessionStart` hooks matching `source` for a session on `model`, named `title`:
    /// what they tell the model.
    pub fn session_started(
        &self,
        source: &str,
        model: &str,
        title: Option<&str>,
        cwd: &Path,
        notice: &mut dyn FnMut(&str),
        cancel: &AtomicBool,
    ) -> Vec<String> {
        let event = Event::SessionStart;
        let commands = self.hooks.matching_on(event, Some(source));
        if commands.is_empty() {
            return Vec::new();
        }
        let mut input = json!({"source": source, "model": model});
        if let Some(title) = title {
            input["session_title"] = json!(title);
        }
        let label = format!("{}:{source}", event.name());
        told(
            &label,
            self.run(event, &label, &commands, input, cwd, notice, cancel),
        )
    }

    /// Runs the `SessionEnd` hooks matching `reason` as the session ends, waiting for them; what
    /// they say goes nowhere, as nothing follows.
    pub fn session_ended(&self, reason: &str, cwd: &Path) {
        let event = Event::SessionEnd;
        let commands = self.hooks.matching_on(event, Some(reason));
        if !commands.is_empty() {
            let input = json!({"reason": reason});
            let label = format!("{}:{reason}", event.name());
            let cancel = AtomicBool::new(false);
            self.run(event, &label, &commands, input, cwd, &mut |_| {}, &cancel);
        }
    }

    /// Runs the `PreCompact` hooks matching `trigger`, `manual` or `auto`, given the user's
    /// `instructions` for the summary: what they print, for the summary's instructions, or `Err`
    /// with why the compaction is not to run.
    pub fn compacting(
        &self,
        trigger: &str,
        instructions: &str,
        cwd: &Path,
        notice: &mut dyn FnMut(&str),
        cancel: &AtomicBool,
    ) -> Result<Vec<String>, String> {
        let event = Event::PreCompact;
        let commands = self.hooks.matching_on(event, Some(trigger));
        if commands.is_empty() {
            return Ok(Vec::new());
        }
        let instructions = Some(instructions.trim()).filter(|given| !given.is_empty());
        let input = json!({"trigger": trigger, "custom_instructions": instructions});
        let label = format!("{}:{trigger}", event.name());
        let said = self.run(event, &label, &commands, input, cwd, notice, cancel);
        let blocked: Vec<&str> = said.iter().filter_map(|said| said.why.as_deref()).collect();
        if !blocked.is_empty() {
            return Err(blocked.join("\n"));
        }
        Ok((said.into_iter())
            .filter_map(|said| said.plain)
            .map(|plain| match plain.char_indices().nth(INSTRUCTIONS_CHARS) {
                Some((at, _)) => {
                    format!("{}\n[cut at {INSTRUCTIONS_CHARS} characters]", &plain[..at])
                }
                None => plain,
            })
            .collect())
    }

    /// Runs the `PostCompact` hooks matching `trigger` once a compaction wrote `summary`.
    pub fn compacted(
        &self,
        trigger: &str,
        summary: &str,
        cwd: &Path,
        notice: &mut dyn FnMut(&str),
        cancel: &AtomicBool,
    ) {
        let event = Event::PostCompact;
        let commands = self.hooks.matching_on(event, Some(trigger));
        if !commands.is_empty() {
            let input = json!({"trigger": trigger, "compact_summary": summary});
            let label = format!("{}:{trigger}", event.name());
            self.run(event, &label, &commands, input, cwd, notice, cancel);
        }
    }

    /// Runs the `Interrupt` hooks matching `user` once the user stopped the turn, without
    /// waiting for them, as the next prompt need not; what they say is not read.
    pub fn interrupted(&self, cwd: &Path) {
        let event = Event::Interrupt;
        let source = "user";
        if EXITING.load(Ordering::SeqCst) || self.hooks.matching_on(event, Some(source)).is_empty()
        {
            return;
        }
        let (bound, cwd) = (self.clone(), cwd.to_owned());
        let spawned = std::thread::Builder::new()
            .name("interrupt hooks".into())
            .spawn(move || {
                let commands = bound.hooks.matching_on(event, Some(source));
                let input = json!({"source": source, "reason": "stop"});
                let label = format!("{}:{source}", event.name());
                let cancel = AtomicBool::new(false);
                bound.run(event, &label, &commands, input, &cwd, &mut |_| {}, &cancel);
            });
        drop(spawned);
    }

    /// The `Notification` hooks of this session, if there are any, for the screen to run as it
    /// waits for the user.
    pub fn notifier(self, cwd: &Path) -> Option<Notifier> {
        (self.hooks.groups.iter())
            .any(|group| group.event == Event::Notification)
            .then(|| Notifier {
                bound: self,
                cwd: cwd.to_owned(),
            })
    }

    /// A tool event's input but the session's fields.
    fn tool_event(&self, call: &Call, names: &[String], cwd: &Path) -> Value {
        let mut input = json!({"tool_name": names[0], "tool_input": tool_input(call, cwd)});
        if call.name == mcp::CALL {
            input["mcp_server"] = json!({"name": call.arguments["server"]});
        }
        input
    }

    /// Runs `commands` together, each given `input` with the session's fields; what each said.
    /// Those run in the background are not waited for.
    #[allow(clippy::too_many_arguments)]
    fn run(
        &self,
        event: Event,
        label: &str,
        commands: &[&Command],
        mut input: Value,
        cwd: &Path,
        notice: &mut dyn FnMut(&str),
        cancel: &AtomicBool,
    ) -> Vec<Said> {
        input["session_id"] = json!(self.session_id);
        input["transcript_path"] = json!(self.transcript.to_string_lossy());
        input["cwd"] = json!(cwd.to_string_lossy());
        input["permission_mode"] = json!(self.mode);
        input["hook_event_name"] = json!(event.name());
        if let Some((id, agent)) = &self.agent {
            input["agent_id"] = json!(id);
            input["agent_type"] = json!(agent);
        }
        let input = input.to_string().into_bytes();
        let project = self.project.as_path();
        let (background, waited): (Vec<&Command>, Vec<&Command>) =
            commands.iter().partition(|command| command.background);
        for command in background {
            let (command, input) = (command.clone(), input.clone());
            let (cwd, project) = (cwd.to_owned(), project.to_owned());
            let spawned = std::thread::Builder::new()
                .name("background hook".into())
                .spawn(move || {
                    let cancel = AtomicBool::new(false);
                    let limit = event.limit(&command);
                    let _ = run_hook(&command, &input, &cwd, &project, limit, &cancel);
                });
            drop(spawned);
        }
        let ran: Vec<_> = std::thread::scope(|scope| {
            let running: Vec<_> = (waited.iter())
                .map(|command| {
                    let input = &input;
                    scope.spawn(move || {
                        let limit = event.limit(command);
                        (
                            *command,
                            run_hook(command, input, cwd, project, limit, cancel),
                        )
                    })
                })
                .collect();
            (running.into_iter())
                .filter_map(|running| running.join().ok())
                .collect()
        });
        (ran.into_iter())
            .map(|(command, ran)| said(event, label, command, ran, notice))
            .collect()
    }
}

/// A session's `Notification` hooks, which the screen runs as it waits for the user.
#[derive(Clone, Debug)]
pub struct Notifier {
    bound: Bound,
    cwd: PathBuf,
}

impl PartialEq for Notifier {
    fn eq(&self, other: &Self) -> bool {
        let (one, other_bound) = (&self.bound, &other.bound);
        Arc::ptr_eq(&one.hooks, &other_bound.hooks)
            && one.session_id == other_bound.session_id
            && one.transcript == other_bound.transcript
            && one.mode == other_bound.mode
            && self.cwd == other.cwd
    }
}

impl Notifier {
    /// Runs the hooks matching `kind`, Claude Code's `notification_type`, on `message` in a
    /// thread of their own, so that nothing waits for them; what they say is not read.
    pub fn notify(&self, kind: &'static str, message: &str) {
        let event = Event::Notification;
        let notifier = self.clone();
        let input = json!({"message": message, "notification_type": kind});
        let spawned = std::thread::Builder::new()
            .name("notification hooks".into())
            .spawn(move || {
                let bound = &notifier.bound;
                let commands = bound.hooks.matching_on(event, Some(kind));
                if commands.is_empty() {
                    return;
                }
                let label = format!("{}:{kind}", event.name());
                let cancel = AtomicBool::new(false);
                bound.run(
                    event,
                    &label,
                    &commands,
                    input,
                    &notifier.cwd,
                    &mut |_| {},
                    &cancel,
                );
            });
        drop(spawned);
    }
}

/// How a hook ended: its exit code (`None` when a signal ended it) and the first
/// `OUTPUT_BYTES` of each output.
struct Exited {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

/// Runs `command` in `cwd`, as the user and outside any sandbox, as Claude Code runs its hooks:
/// with `input` on its standard input and `CLAUDE_PROJECT_DIR` set, in a session of its own.
/// How it exits within `timeout`, else why not. What it started is killed with it when the time
/// runs out or `cancel` is set.
fn run_hook(
    command: &Command,
    input: &[u8],
    cwd: &Path,
    project: &Path,
    timeout: Duration,
    cancel: &AtomicBool,
) -> Result<Exited, String> {
    use std::io::Read;
    use std::process::Stdio;
    let mut places = vec![("CLAUDE_PROJECT_DIR", project.to_owned())];
    if let Some(plugin) = &command.plugin {
        places.push(("CLAUDE_PLUGIN_ROOT", plugin.root.clone()));
        if let Some(data) = &plugin.data {
            let named = |text: &str| text.contains("CLAUDE_PLUGIN_DATA");
            if named(&command.command) || command.args.iter().flatten().any(|arg| named(arg)) {
                let _ = std::fs::create_dir_all(data);
            }
            places.push(("CLAUDE_PLUGIN_DATA", data.clone()));
        }
    }
    let mut process = match &command.args {
        Some(args) => {
            let placed = |text: &str| {
                (places.iter()).fold(text.to_owned(), |text, (name, path)| {
                    text.replace(&format!("${{{name}}}"), &path.to_string_lossy())
                })
            };
            let mut process = std::process::Command::new(placed(&command.command));
            process.args(args.iter().map(|arg| placed(arg)));
            process
        }
        None => {
            let mut process = std::process::Command::new(tools::shell_program()?);
            tools::bash_runs(&mut process, &command.command);
            process
        }
    };
    process.current_dir(cwd);
    for (name, path) in &places {
        process.env(name, path);
    }
    let mut process = crate::os::own_session(process)
        .map_err(|e| format!("cannot start {}: {e}", command.command))?;
    process
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let (mut child, group) = tools::Group::spawn(&mut process)
        .map_err(|e| format!("cannot start {}: {e}", command.command))?;
    drop(process);
    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        group.kill();
        let _ = child.wait();
        return Err("cannot reach the command".to_owned());
    };
    let input = input.to_vec();
    // A command that never reads its input must not hold it up.
    std::thread::spawn(move || {
        let _ = std::io::Write::write_all(&mut stdin, &input);
    });
    let read = |output: Box<dyn Read + Send>| {
        let (sent, read) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut kept = Vec::new();
            let mut output = output.take(OUTPUT_BYTES);
            let _ = output.read_to_end(&mut kept);
            // The rest is read and dropped, for the command not to block on a full pipe.
            let _ = std::io::copy(&mut output.into_inner(), &mut std::io::sink());
            let _ = sent.send(kept);
        });
        read
    };
    let (out, err) = (read(Box::new(stdout)), read(Box::new(stderr)));
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) if cancel.load(Ordering::Relaxed) => break Err("cancelled".to_owned()),
            Ok(None) if started.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(None) => break Err(format!("timed out after {} s", timeout.as_secs())),
            Err(error) => break Err(error.to_string()),
        }
    };
    let status = match status {
        Ok(status) => status,
        Err(why) => {
            group.kill();
            let _ = child.wait();
            return Err(why);
        }
    };
    // What it left running may hold the outputs open: Claude Code reads on for a little while.
    let ended = |read: std::sync::mpsc::Receiver<Vec<u8>>| {
        (read.recv_timeout(Duration::from_secs(10)))
            .map(|output| String::from_utf8_lossy(&output).into_owned())
            .map_err(|_| "its output did not end".to_owned())
    };
    Ok(Exited {
        code: status.code(),
        stdout: ended(out)?,
        stderr: ended(err).unwrap_or_default(),
    })
}

/// What hooks that ran as a prompt was sent tell the model: what they printed, and their
/// `additionalContext`.
/// What a tool's hooks' `continue: false` says, if one said it.
fn stop_of(label: &str, said: &[Said]) -> Option<String> {
    let reason = said.iter().find_map(|said| said.stop.as_deref())?;
    Some(match reason {
        "" => format!("A {label} hook stopped the turn."),
        reason => format!("A {label} hook stopped the turn: {reason}"),
    })
}

fn told(label: &str, said: Vec<Said>) -> Vec<String> {
    let mut told = Vec::new();
    for said in said {
        told.extend(
            said.plain
                .map(|plain| format!("{label} hook success: {plain}")),
        );
        told.extend(said.context.map(|context| additional(label, &context)));
    }
    told
}

/// Claude Code's name for the kind of provider error that ended a turn, which `StopFailure`
/// hooks are given and matched on; `None` for an end that is not the provider's.
fn failure_kind(error: &AgentError) -> Option<&'static str> {
    match error {
        AgentError::OutputLimit(_) => Some("max_output_tokens"),
        AgentError::ContextOverflow(_) => Some("invalid_request"),
        AgentError::CompactionFailed(error) => failure_kind(error),
        AgentError::Refusal(_) => Some("unknown"),
        AgentError::Provider(message) => {
            let status = (message.strip_prefix("HTTP "))
                .and_then(|rest| rest.get(..3))
                .and_then(|code| code.parse::<u16>().ok());
            Some(match status {
                Some(401 | 403) => "authentication_failed",
                Some(402) => "billing_error",
                Some(404) => "model_not_found",
                Some(429) => "rate_limit",
                Some(500..) => "server_error",
                Some(400..) => "invalid_request",
                _ => "unknown",
            })
        }
        _ => None,
    }
}

impl Agent {
    /// What `UserPromptSubmit` hooks tell the model of `prompt`; `None`, the user told why, when
    /// one blocks it, so that it is not sent.
    pub(super) fn prompt_hooks(
        &self,
        prompt: &str,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Option<Vec<String>> {
        let Some(hooks) = self.bound_hooks() else {
            return Some(Vec::new());
        };
        match hooks.prompt_submitted(prompt, &self.config.root, ui, cancel) {
            Ok(told) => Some(told),
            Err(why) => {
                ui.notice(&why);
                None
            }
        }
    }

    /// Adds what hooks `told` the model, as a message the user never typed.
    pub(super) fn add_hook_context(&mut self, told: Vec<String>) -> Result<(), AgentError> {
        if told.is_empty() {
            return Ok(());
        }
        self.add(json!({"role": "user", "content": reminder(&told), PROBE: true}))
    }

    /// Where the turn would end: whether `Stop` hooks have it go on, with what they said added
    /// for the model. Past `STOP_BLOCKS` times in a row it ends anyway, the user told so.
    pub(super) fn stop_hooks_go_on(
        &mut self,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Result<bool, AgentError> {
        let Some(hooks) = self.bound_hooks() else {
            return Ok(false);
        };
        if cancel.load(Ordering::Relaxed) {
            return Ok(false);
        }
        let active = self.stop_active;
        let root = self.config.root.clone();
        let last = self.last_text();
        let notice = &mut |text: &str| ui.notice(text);
        let Some((why, shown)) = hooks.stopping(active, last, &root, notice, cancel) else {
            return Ok(false);
        };
        self.stop_blocks += 1;
        if self.stop_blocks > STOP_BLOCKS {
            ui.notice(&format!(
                "A Stop hook kept the turn going {STOP_BLOCKS} times in a row; it ends now. A Stop \
                 hook can read stop_hook_active in its input and let the turn end while it is \
                 true."
            ));
            return Ok(false);
        }
        self.stop_active = true;
        ui.notice(&shown);
        self.add(json!({"role": "user", "content": why, PROBE: true}))?;
        Ok(true)
    }

    /// Runs the `StopFailure` hooks once the turn ended on `error`, if the provider's.
    pub(super) fn stop_failure_hooks(
        &self,
        error: &AgentError,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) {
        if let (Some(kind), Some(hooks)) = (failure_kind(error), self.bound_hooks()) {
            hooks.stop_failed(kind, &error.to_string(), &self.config.root, ui, cancel);
        }
    }

    /// Runs the `Interrupt` hooks once the user stopped the turn.
    pub(super) fn interrupt_hooks(&self) {
        if let Some(hooks) = self.bound_hooks() {
            hooks.interrupted(&self.config.root);
        }
    }

    /// Runs the `SessionStart` hooks for the start, resume, fork, clear or compaction since they
    /// last ran, adding what they tell the model.
    pub(super) fn session_start_hooks(
        &mut self,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Result<(), AgentError> {
        let (Some(source), Some(hooks)) = (self.session_start.take(), self.bound_hooks()) else {
            return Ok(());
        };
        self.hooks_began = true;
        let title = self.session_name().map(str::to_owned);
        let notice = &mut |text: &str| ui.notice(text);
        let root = self.config.root.clone();
        let model = self.model_id().to_owned();
        let told = hooks.session_started(source, &model, title.as_deref(), &root, notice, cancel);
        self.add_hook_context(told)
    }

    /// The instructions for a compaction's summary: `focus` with what `PreCompact` hooks add to
    /// it; `Err` when one blocks the compaction.
    pub(super) fn pre_compact_hooks(
        &self,
        focus: &str,
        automatic: bool,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Result<String, AgentError> {
        let Some(hooks) = self.bound_hooks() else {
            return Ok(focus.to_owned());
        };
        let trigger = if automatic { "auto" } else { "manual" };
        let notice = &mut |text: &str| ui.notice(text);
        match hooks.compacting(trigger, focus, &self.config.root, notice, cancel) {
            Ok(added) if added.is_empty() => Ok(focus.to_owned()),
            Ok(added) => Ok(([focus.trim()].into_iter())
                .chain(added.iter().map(String::as_str))
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join("\n")),
            Err(why) => Err(AgentError::Hook(format!(
                "compaction blocked by PreCompact hook: {why}"
            ))),
        }
    }

    /// Runs the `PostCompact` hooks once a compaction wrote `summary`.
    pub(super) fn post_compact_hooks(
        &self,
        summary: &str,
        automatic: bool,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) {
        if let Some(hooks) = self.bound_hooks() {
            let trigger = if automatic { "auto" } else { "manual" };
            let notice = &mut |text: &str| ui.notice(text);
            hooks.compacted(trigger, summary, &self.config.root, notice, cancel);
        }
    }

    /// Runs the `SessionEnd` hooks for `reason` once a session whose `SessionStart` hooks ran
    /// ends: `clear`, `resume` (another session continues), `prompt_input_exit` (the user
    /// quit) or `other`.
    pub fn end_session(&mut self, reason: &str) {
        if !std::mem::take(&mut self.hooks_began) {
            return;
        }
        if let Some(hooks) = self.bound_hooks() {
            hooks.session_ended(reason, &self.config.root);
        }
    }

    /// The `Notification` hooks, if the settings have any, for the screen to run.
    pub fn notifier(&self) -> Option<Notifier> {
        self.bound_hooks()?.notifier(&self.config.root)
    }

    /// The model's last text in the conversation.
    fn last_text(&self) -> Option<String> {
        (self.conversation.iter().rev())
            .find(|item| item["type"] == "message" && item["role"] == "assistant")
            .map(super::message_text)
    }
}

impl Drop for Agent {
    fn drop(&mut self) {
        self.end_session("other");
    }
}

/// What hooks `told` the model, as a system reminder their text cannot close.
/// `text` capped as Claude Code caps a cron's prompt in hooks' input: 1000 characters, then
/// `… [+N chars]`.
pub(super) fn capped(text: &str) -> String {
    const CAP: usize = 1000;
    match text.char_indices().nth(CAP) {
        None => text.to_owned(),
        Some((at, _)) => {
            let left = text[at..].chars().count();
            format!("{}… [+{left} chars]", &text[..at])
        }
    }
}

pub(super) fn reminder(told: &[String]) -> String {
    let told = told
        .join("\n")
        .replace("<system-reminder>", "&lt;system-reminder>");
    let told = told.replace("</system-reminder>", "&lt;/system-reminder>");
    format!("<system-reminder>\n{told}\n</system-reminder>")
}

fn additional(label: &str, context: &str) -> String {
    format!("{label} hook additional context: {}", context.trim())
}

/// What the model is told of a hook that blocked, as Claude Code words it.
fn blocking(label: &str, command: &Command, why: &str) -> String {
    format!("{label} hook error: [{}]: {}", command.shown(), why.trim())
}

/// What a hook's exit says: 0 with JSON read as Claude Code reads it, 2 blocking with its error
/// output, anything else an error the user is told of, what it was for going on unless the hook
/// blocks on failure.
fn said(
    event: Event,
    label: &str,
    command: &Command,
    ran: Result<Exited, String>,
    notice: &mut dyn FnMut(&str),
) -> Said {
    let mut said = Said::default();
    write_sequence(&ran);
    // As Claude Code, which reads nothing of what they say.
    if matches!(
        event,
        Event::StopFailure | Event::SessionEnd | Event::Interrupt | Event::Notification
    ) {
        return said;
    }
    let failed = |said: &mut Said, why: &str, notice: &mut dyn FnMut(&str)| {
        notice(&format!(
            "{label} hook failed: [{}]: {why}",
            command.shown()
        ));
        let blocks = matches!(
            event,
            Event::PreToolUse
                | Event::UserPromptSubmit
                | Event::PreCompact
                | Event::PermissionRequest
        );
        if command.blocks && blocks {
            said.blocking = Some(blocking(label, command, why));
            said.why = Some(why.to_owned());
        }
    };
    let exited = match ran {
        Ok(exited) => exited,
        Err(why) if why == "cancelled" => return said,
        Err(why) => {
            failed(&mut said, &why, notice);
            return said;
        }
    };
    let stderr = match exited.stderr.trim() {
        "" => "No stderr output",
        stderr => stderr,
    };
    let stdout = exited.stdout.trim();
    let answer = match stdout.starts_with('{') && stdout.ends_with('}') {
        true => match serde_json::from_str::<Map<String, Value>>(stdout) {
            Ok(answer) => Some(answer),
            Err(error) if exited.code != Some(2) => {
                failed(&mut said, &format!("its JSON output: {error}"), notice);
                return said;
            }
            Err(_) => None,
        },
        false => None,
    };
    // A script that is not there, as Claude Code reads a `Stop` hook's exit 2.
    let missing = matches!(event, Event::Stop | Event::SubagentStop) && stdout.is_empty() && {
        let stderr = stderr.to_lowercase();
        stderr.contains("no such file") || stderr.contains("can't open")
    };
    match (exited.code, &answer) {
        // As Claude Code, where the session or subagent goes on and the user sees why.
        (Some(2), _)
            if matches!(
                event,
                Event::SubagentStart | Event::SessionStart | Event::PostCompact
            ) =>
        {
            failed(&mut said, stderr, notice);
            return said;
        }
        // As Claude Code, which reads no decision in it.
        (Some(2), _) if event == Event::PermissionRequest => {
            notice(&format!(
                "{label} hook error: [{}]: {stderr}",
                command.shown()
            ));
            return said;
        }
        (Some(2), _) if !missing => {
            said.blocking = Some(blocking(label, command, stderr));
            said.why = Some(stderr.to_owned());
        }
        (Some(0), None) if !stdout.is_empty() => said.plain = Some(stdout.to_owned()),
        (Some(0), _) | (_, Some(_)) => {}
        (code, None) => {
            let code = code.map_or("a signal".to_owned(), |code| code.to_string());
            failed(&mut said, &format!("exit code {code}: {stderr}"), notice);
            return said;
        }
    }
    let Some(answer) = answer else {
        return said;
    };
    // As Claude Code, which drops it for compactions.
    let compacting = matches!(event, Event::PreCompact | Event::PostCompact);
    if let Some(message) = answer.get("systemMessage").and_then(Value::as_str)
        && !compacting
    {
        notice(message);
    }
    let specific = answer.get("hookSpecificOutput").and_then(Value::as_object);
    let field = |name: &str| {
        (specific.and_then(|specific| specific.get(name)))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    said.context = field("additionalContext").filter(|context| !context.trim().is_empty());
    if answer.get("continue").and_then(Value::as_bool) == Some(false) {
        let reason = answer.get("stopReason").and_then(Value::as_str);
        said.stop = Some(reason.unwrap_or_default().trim().to_owned());
    }
    let reason = answer.get("reason").and_then(Value::as_str);
    let blocked = answer.get("decision").and_then(Value::as_str) == Some("block");
    match event {
        Event::PreToolUse => {
            said.decision = match (
                field("permissionDecision").as_deref(),
                answer.get("decision").and_then(Value::as_str),
            ) {
                (Some("allow"), _) | (None, Some("approve")) => Some("allow"),
                (Some("deny"), _) | (None, Some("block")) => Some("deny"),
                (Some("ask"), _) => Some("ask"),
                _ => None,
            };
            said.reason = field("permissionDecisionReason").or(reason.map(str::to_owned));
            said.updated = (specific.and_then(|specific| specific.get("updatedInput")))
                .filter(|updated| updated.is_object())
                .cloned();
            if said.decision == Some("deny") {
                let why = said.reason.as_deref().unwrap_or("Blocked by hook");
                said.blocking = Some(blocking(label, command, why));
            }
        }
        Event::PermissionRequest => {
            let decision =
                (specific.and_then(|specific| specific.get("decision"))).and_then(Value::as_object);
            let part = |name: &str| decision.and_then(|decision| decision.get(name));
            match part("behavior").and_then(Value::as_str) {
                Some("allow") => {
                    said.decision = Some("allow");
                    said.updated = part("updatedInput")
                        .filter(|updated| updated.is_object())
                        .cloned();
                }
                Some("deny") => {
                    said.decision = Some("deny");
                    let why = part("message").and_then(Value::as_str).unwrap_or_default();
                    said.why = Some(why.trim().to_owned());
                    let why = match why.trim() {
                        "" => "Denied by hook",
                        why => why,
                    };
                    said.blocking = Some(blocking(label, command, why));
                    said.interrupt = part("interrupt").and_then(Value::as_bool) == Some(true);
                }
                _ => {}
            }
        }
        Event::UserPromptSubmit | Event::Stop | Event::SubagentStop | Event::PreCompact => {
            if blocked {
                let why = reason.unwrap_or("Blocked by hook");
                said.blocking = Some(blocking(label, command, why));
                said.why = Some(why.trim().to_owned());
            }
            said.suppress = (specific.and_then(|specific| specific.get("suppressOriginalPrompt")))
                .and_then(Value::as_bool)
                == Some(true);
        }
        Event::StopFailure
        | Event::SubagentStart
        | Event::SessionStart
        | Event::SessionEnd
        | Event::PostCompact
        | Event::Interrupt
        | Event::Notification => {}
        Event::PostToolUse | Event::PostToolUseFailure => {
            if blocked {
                let why = reason.unwrap_or("Blocked by hook");
                said.blocking = Some(blocking(label, command, why));
            }
            said.output = (specific.and_then(|specific| {
                (specific.get("updatedToolOutput")).or(specific.get("updatedMCPToolOutput"))
            }))
            .cloned();
        }
    }
    said
}

/// The text of a `PostToolUse` hook's `updatedToolOutput`: a string, Claude Code's `Bash` result
/// (`stdout` and `stderr`), MCP's content blocks, or any other value as JSON.
fn output_text(value: &Value) -> Option<String> {
    Some(match value {
        Value::Null => return None,
        Value::String(text) => text.clone(),
        Value::Object(fields) if fields.contains_key("stdout") => {
            let part = |name: &str| fields.get(name).and_then(Value::as_str).unwrap_or_default();
            [part("stdout"), part("stderr")]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        }
        Value::Array(blocks) if blocks.iter().all(|block| block["text"].is_string()) => (blocks
            .iter())
        .filter_map(|block| block["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n"),
        value => value.to_string(),
    })
}

/// The names a matcher may give `call`'s tool: Claude Code's first, as the hook's `tool_name`,
/// then Codex's and Scramjet's.
fn names(call: &Call) -> Vec<String> {
    let claude = match call.name {
        "bash" => "Bash",
        "powershell" => "PowerShell",
        "read" => "Read",
        "write" => "Write",
        "edit" => "Edit",
        "grep" => "Grep",
        "find" => "Glob",
        "ls" => "LS",
        subagent::NAME => "Agent",
        mcp::CALL => {
            let part = |field: &str| call.arguments[field].as_str().unwrap_or_default();
            let name = format!("mcp__{}__{}", part("server"), part("tool"));
            return vec![name, call.name.to_owned()];
        }
        name => name,
    };
    let mut names = vec![claude.to_owned()];
    match call.name {
        subagent::NAME => names.push("Task".to_owned()),
        "write" | "edit" => names.push("apply_patch".to_owned()),
        _ => {}
    }
    if claude != call.name {
        names.push(call.name.to_owned());
    }
    names
}

/// The absolute path a file tool's call is for.
fn file_path(call: &Call, cwd: &Path) -> Option<PathBuf> {
    matches!(call.name, "read" | "write" | "edit")
        .then(|| call.arguments["path"].as_str())
        .flatten()
        .map(|path| tools::resolve(cwd, path))
}

/// The call's arguments as a hook is given them: an MCP tool's own; a file tool's with Claude
/// Code's absolute `file_path` beside its `path`, and an edit of one replacement with its
/// `old_string`, `new_string` and `replace_all`.
fn tool_input(call: &Call, cwd: &Path) -> Value {
    let mut input = match call.name {
        mcp::CALL => call.arguments["arguments"].clone(),
        _ => call.arguments.clone(),
    };
    if !input.is_object() {
        input = json!({});
    }
    if let Some(path) = file_path(call, cwd) {
        input["file_path"] = json!(path.to_string_lossy());
    }
    if call.name == "edit"
        && let Some([edit]) = call.arguments["edits"].as_array().map(Vec::as_slice)
    {
        input["old_string"] = edit["oldText"].clone();
        input["new_string"] = edit["newText"].clone();
        input["replace_all"] = json!(edit["replaceAll"] == true);
    }
    input
}

/// The call's arguments from a hook's `updatedInput`, read back as `tool_input` gave them:
/// Claude Code's fields where the hook changed them, else Scramjet's.
fn arguments(call: &Call, mut updated: Value, cwd: &Path) -> Value {
    let given = tool_input(call, cwd);
    if let Some(input) = updated.as_object_mut() {
        let changed = |input: &Map<String, Value>, field: &str| {
            input.get(field).is_some_and(|value| *value != given[field])
        };
        if changed(input, "file_path") {
            input.insert("path".into(), input["file_path"].clone());
        }
        if ["old_string", "new_string", "replace_all"]
            .iter()
            .any(|field| changed(input, field))
        {
            let field = |name: &str| {
                input
                    .get(name)
                    .cloned()
                    .unwrap_or_else(|| given[name].clone())
            };
            let edit = json!({"oldText": field("old_string"), "newText": field("new_string"),
                "replaceAll": field("replace_all") == true});
            input.insert("edits".into(), json!([edit]));
        }
        for field in ["file_path", "old_string", "new_string", "replace_all"] {
            if given.get(field).is_some() {
                input.remove(field);
            }
        }
    }
    match call.name {
        mcp::CALL => {
            let mut arguments = call.arguments.clone();
            arguments["arguments"] = updated;
            arguments
        }
        _ => updated,
    }
}

/// What a `PostToolUse` hook is given of the result: its text, with Claude Code's `stdout` for
/// a shell and `filePath` for a file tool.
fn tool_response(call: &Call, output: &Output, cwd: &Path) -> Value {
    let mut response = json!({"output": output.text, "success": !output.failed});
    if let Some(path) = file_path(call, cwd) {
        response["filePath"] = json!(path.to_string_lossy());
    }
    if tools::is_shell(call.name) {
        response["stdout"] = json!(output.text);
        response["stderr"] = json!("");
        response["interrupted"] = json!(false);
    }
    response
}

/// Asks the user whether `call` may run, as a `PreToolUse` hook's `ask` wants, with its reason.
fn ask(call: &Call, reason: &str, cwd: &Path, ui: &mut dyn AgentUi, cancel: &AtomicBool) -> bool {
    if !reason.trim().is_empty() {
        ui.question(&format!("[settings] {}", reason.trim()));
    }
    let question = match call.approval(cwd) {
        tools::Approval::Ask(question) => question,
        tools::Approval::None => format!("Run {} (a PreToolUse hook asks)", call.name),
    };
    ui.approve(&question, cancel) != Answer::Deny
}

#[cfg(test)]
mod tests;
