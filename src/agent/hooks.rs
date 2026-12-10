//! Claude Code's hooks: the user's commands that its `hooks` setting runs before and after the
//! agent's tools and its subagents', given the call as JSON on their input, and able to block it,
//! change its input, ask the user, replace its result or tell the model more.

use super::tools::{self, Call, Output};
use super::{AgentUi, Answer, Usage, mcp, subagent};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The events run, as Claude Code names them.
pub const EVENTS: [&str; 3] = ["PreToolUse", "PostToolUse", "PostToolUseFailure"];

/// Claude Code's other events (2.1.336), whose hooks are read and skipped.
const NOT_RUN: [&str; 32] = [
    "SessionStart",
    "Setup",
    "InstructionsLoaded",
    "UserPromptSubmit",
    "UserPromptExpansion",
    "PreSkillShellCommand",
    "MessageDisplay",
    "PermissionRequest",
    "PostToolBatch",
    "PermissionDenied",
    "Notification",
    "SubagentStart",
    "SubagentStop",
    "TaskCreated",
    "TaskCompleted",
    "Stop",
    "StopFailure",
    "Interrupt",
    "TeammateIdle",
    "ConfigChange",
    "CwdChanged",
    "DirectoryAdded",
    "FileChanged",
    "WorktreeCreate",
    "WorktreeRemove",
    "PreCompact",
    "PostCompact",
    "PreModelSwitch",
    "PostModelSwitch",
    "SessionEnd",
    "Elicitation",
    "ElicitationResult",
];

/// Claude Code's time limit for a command hook.
const TIMEOUT: Duration = Duration::from_secs(600);

/// The most of a hook's output that is read.
const OUTPUT_BYTES: u64 = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    PreToolUse,
    PostToolUse,
    PostToolUseFailure,
}

impl Event {
    const ALL: [Self; 3] = [
        Self::PreToolUse,
        Self::PostToolUse,
        Self::PostToolUseFailure,
    ];

    fn name(self) -> &'static str {
        EVENTS[self as usize]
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
    /// found anywhere in the name.
    fn read(matcher: &str) -> Result<Self, String> {
        let names = |c: char| c.is_ascii_alphanumeric() || "_|, -".contains(c);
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
    commands: Vec<Command>,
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
}

impl Command {
    /// Whether it is the same handler as `other`, which runs once for both.
    fn same(&self, other: &Self) -> bool {
        (self.command == other.command && self.args == other.args) && self.rule == other.rule
    }

    /// As the user sees it in what is said of its run.
    fn shown(&self) -> String {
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

    pub fn extend(&mut self, other: Self) {
        self.groups.extend(other.groups);
    }

    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// The commands run for `event` on `call`, whose tool has `names`, each handler once.
    fn matching(&self, event: Event, call: &Call, names: &[String], cwd: &Path) -> Vec<&Command> {
        let mut found: Vec<&Command> = Vec::new();
        for group in self.groups.iter().filter(|group| group.event == event) {
            if !group.matcher.matches(names) {
                continue;
            }
            for command in &group.commands {
                let applies =
                    (command.rule.as_ref()).is_none_or(|rule| rule.matches(call, names, cwd));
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
        Some(Value::String(matcher)) => match Matcher::read(matcher) {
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
    (!commands.is_empty()).then_some(Group {
        event,
        matcher,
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
    })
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
}

impl Bound {
    /// The hooks for `agent`'s calls, a subagent's `agent_type` (its name).
    pub fn for_agent(&self, agent: &str) -> Self {
        static AGENTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let number = AGENTS.fetch_add(1, Ordering::Relaxed);
        let id = format!("{}-{number}", std::process::id());
        Self {
            agent: Some((id, agent.to_owned())),
            ..self.clone()
        }
    }

    /// Runs `call` in `cwd` with `run` between the hooks matching it: `PreToolUse` before, which
    /// may block it, change its arguments or ask the user; `PostToolUse` after, or
    /// `PostToolUseFailure` for a failed result, which may tell the model more or replace it.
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
        let changed;
        let mut call = call;
        let before = self.hooks.matching(Event::PreToolUse, call, &names, cwd);
        if !before.is_empty() {
            let event = Event::PreToolUse;
            let label = format!("{}:{}", event.name(), names[0]);
            let input = self.tool_event(call, &names, cwd);
            let said = self.run(event, &label, &before, input, cwd, ui, cancel);
            let blocked: Vec<&str> = (said.iter())
                .filter_map(|said| said.blocking.as_deref())
                .collect();
            if !blocked.is_empty() {
                return (Output::failure(blocked.join("\n")), Usage::default());
            }
            let decided = |decision| said.iter().find(|said| said.decision == Some(decision));
            if let Some(asking) = decided("ask") {
                let reason = asking.reason.clone().unwrap_or_default();
                if !ask(call, &reason, cwd, ui, cancel) {
                    let text = "The user denied this tool call.";
                    return (Output::failure(text.to_owned()), Usage::default());
                }
            }
            if let Some(updated) = said.iter().find_map(|said| said.updated.clone()) {
                changed = Call {
                    name: call.name,
                    arguments: arguments(call, updated, cwd),
                };
                call = &changed;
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
            for said in self.run(event, &label, &after, input, cwd, ui, cancel) {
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
        (output, usage)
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
        ui: &mut dyn AgentUi,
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
                    let limit = command.timeout.unwrap_or(TIMEOUT);
                    let _ = run_hook(&command, &input, &cwd, &project, limit, &cancel);
                });
            drop(spawned);
        }
        let ran: Vec<_> = std::thread::scope(|scope| {
            let running: Vec<_> = (waited.iter())
                .map(|command| {
                    let input = &input;
                    scope.spawn(move || {
                        let limit = command.timeout.unwrap_or(TIMEOUT);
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
            .map(|(command, ran)| said(event, label, command, ran, &mut |text| ui.notice(text)))
            .collect()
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
    let mut process = match &command.args {
        Some(args) => {
            let directory = project.to_string_lossy();
            let placed = |text: &str| text.replace("${CLAUDE_PROJECT_DIR}", &directory);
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
    process.current_dir(cwd).env("CLAUDE_PROJECT_DIR", project);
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
    let failed = |said: &mut Said, why: &str, notice: &mut dyn FnMut(&str)| {
        notice(&format!(
            "{label} hook failed: [{}]: {why}",
            command.shown()
        ));
        if command.blocks && event == Event::PreToolUse {
            said.blocking = Some(blocking(label, command, why));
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
    match (exited.code, &answer) {
        (Some(2), _) => said.blocking = Some(blocking(label, command, stderr)),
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
    if let Some(message) = answer.get("systemMessage").and_then(Value::as_str) {
        notice(message);
    }
    let specific = answer.get("hookSpecificOutput").and_then(Value::as_object);
    let field = |name: &str| {
        (specific.and_then(|specific| specific.get(name)))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    said.context = field("additionalContext").filter(|context| !context.trim().is_empty());
    let reason = answer.get("reason").and_then(Value::as_str);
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
        Event::PostToolUse | Event::PostToolUseFailure => {
            if answer.get("decision").and_then(Value::as_str) == Some("block") {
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
