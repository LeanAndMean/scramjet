use super::{
    CompactRead, ToolDetail,
    image::{self, Image},
    sandbox::{self, Hidden, Sandbox},
};
use serde_json::{Value, json};
use std::{
    io::{self, Read},
    path::{Component, Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    sync::{
        Arc, Mutex, PoisonError, RwLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

mod matching;
mod search;

/// `SCRAMJET_OFFLINE` (or `PI_OFFLINE`): no downloads or clones, as in Scramjet.
pub fn offline() -> bool {
    let value = std::env::var("SCRAMJET_OFFLINE")
        .ok()
        .filter(|value| !value.is_empty())
        .or_else(|| std::env::var("PI_OFFLINE").ok())
        .unwrap_or_default()
        .to_lowercase();
    matches!(value.as_str(), "1" | "true" | "yes")
}

pub(super) const MAX_LINES: usize = 2000;
pub(super) const MAX_BYTES: usize = 50 * 1024;
/// How the line that says what a cut read left out starts.
pub const READ_MORE: &str = "[Showing lines ";

/// Whether a read's answer is only the note that its first line is too long to show.
pub fn read_line_too_long(output: &str) -> bool {
    output.starts_with("[Line ")
        && output.ends_with(']')
        && !output.contains('\n')
        && output.contains(" limit. Use bash: sed -n '")
}
/// Bash output kept in memory while a command runs; only the tail is shown to the model.
const CAPTURE_BYTES: usize = 4 << 20;
/// How much of a cut command's output is saved to a file, so that a runaway command cannot
/// fill the disk.
const SAVED_BYTES: u64 = 64 << 20;
/// How often a running command's output is passed on to be shown, as in Scramjet.
const OUTPUT_UPDATE: Duration = Duration::from_millis(100);
/// How much of the end of a running command's output is passed on.
const OUTPUT_TAIL_BYTES: usize = 8 << 10;
/// Pi's default number of entries `ls` lists, of matches `grep` returns and of paths `find`
/// returns.
const LS_LIMIT: usize = 500;
const GREP_LIMIT: usize = 100;
const FIND_LIMIT: usize = 1000;
/// Pi cuts a longer `grep` line to this many characters.
const GREP_LINE_CHARS: usize = 500;
/// Unchanged lines shown around each change in an edit diff, as in Scramjet.
const DIFF_CONTEXT: usize = 4;

/// The coding tools the agent can be given, in the order the model sees them: on Windows the
/// `powershell` and `cmd` shells too (user decision, 2026-11-09).
#[cfg(not(windows))]
pub const CODING_TOOLS: [&str; 7] = ["read", "bash", "edit", "write", "grep", "find", "ls"];
#[cfg(windows)]
pub const CODING_TOOLS: [&str; 9] = [
    "read",
    "bash",
    "powershell",
    "cmd",
    "edit",
    "write",
    "grep",
    "find",
    "ls",
];
/// What the agent has unless the settings list others: all of them (Scramjet's are the first
/// four) but `cmd`. A shell that is not found is not offered (`found`).
#[cfg(not(windows))]
pub const DEFAULT_TOOLS: [&str; 7] = CODING_TOOLS;
#[cfg(windows)]
pub const DEFAULT_TOOLS: [&str; 8] = [
    "read",
    "bash",
    "powershell",
    "edit",
    "write",
    "grep",
    "find",
    "ls",
];

/// Whether tool `name` runs commands in a shell.
pub fn is_shell(name: &str) -> bool {
    matches!(name, "bash" | "powershell" | "cmd")
}

/// Whether the program a coding tool needs is there: a shell's.
pub fn found(tool: &str) -> bool {
    match tool {
        "bash" => shell_program().is_ok(),
        "powershell" => crate::os::powershell().is_some(),
        "cmd" => crate::os::cmd().is_some(),
        _ => true,
    }
}

/// What a launch says of the shells among `tools` that are not found.
pub fn missing_shells(tools: &[String]) -> Vec<String> {
    if !cfg!(windows) {
        return Vec::new();
    }
    let listed = |tool: &str| tools.iter().any(|listed| listed == tool);
    let mut missing = Vec::new();
    if listed("bash")
        && let Err(error) = shell_program()
    {
        let instead = ["powershell", "cmd"]
            .into_iter()
            .find(|shell| listed(shell) && found(shell));
        missing.push(match instead {
            Some(shell) => format!("The bash tool is off: {error}. Commands run in {shell}"),
            None => format!("The bash tool is off: {error}"),
        });
    }
    for shell in ["powershell", "cmd"] {
        if listed(shell) && !found(shell) {
            missing.push(format!("The {shell} tool is off: no {shell}.exe was found"));
        }
    }
    missing
}

/// The harness's own tools, which the model sees after the coding tools, in this order.
pub const HARNESS_TOOLS: [&str; 12] = [
    super::status::NAME,
    super::publish::TOOLS[0],
    super::publish::TOOLS[1],
    super::publish::TOOLS[2],
    super::publish::TOOLS[3],
    super::question::NAME,
    super::get_command::NAME,
    super::subagent::NAME,
    super::switch::NAME,
    super::permissions::NAME,
    super::mcp::SEARCH,
    super::mcp::CALL,
];

/// A call to a tool not offered; names those offered.
pub(super) fn not_found(name: &str, offered: &[impl AsRef<str>]) -> String {
    let offered: Vec<&str> = offered.iter().map(AsRef::as_ref).collect();
    match offered.is_empty() {
        true => format!("Tool {name} not found"),
        false => format!(
            "Tool {name} not found. Available tools: {}",
            offered.join(", ")
        ),
    }
}

/// The tools the model has, in the order it sees them: the coding tools `coding` lists, then the
/// harness's own but those `off` lists, those for MCP servers' tools only with `mcp` (servers are
/// configured); with `only` (`--tools`), those it names alone, as Scramjet's allowlist, but for
/// the MCP tools, which only `off` and `mcp` decide, as Claude Code's `--tools` leaves them.
pub(super) fn offered(
    coding: &[String],
    off: &[String],
    only: Option<&[String]>,
    mcp: bool,
    sandbox: bool,
) -> Vec<&'static str> {
    let named = |names: &[String], tool: &str| names.iter().any(|name| name == tool);
    let coding = (CODING_TOOLS.into_iter())
        .filter(|tool| named(only.unwrap_or(coding), tool))
        .filter(|tool| !cfg!(windows) || found(tool));
    let harness = (HARNESS_TOOLS.into_iter())
        .filter(|tool| match super::mcp::TOOLS.contains(tool) {
            true => mcp && !named(off, tool),
            false => only.map_or(!named(off, tool), |only| named(only, tool)),
        })
        .filter(|tool| sandbox || *tool != super::permissions::NAME);
    coding.chain(harness).collect()
}

/// The definitions of the tools `offered` names, in the order `offered` gives them.
pub(super) fn definitions(offered: &[&str]) -> Value {
    let mut tools: Vec<Value> = (CODING_TOOLS.iter())
        .map(|tool| definition(tool, false, false))
        .collect();
    tools.push(super::status::definition());
    tools.extend(super::publish::definitions());
    tools.push(super::question::definition());
    tools.push(super::get_command::definition());
    tools.push(super::subagent::definition());
    tools.push(super::switch::definition());
    tools.push(super::permissions::definition());
    tools.extend(super::mcp::definitions());
    tools.retain(|tool| (tool["name"].as_str()).is_some_and(|name| offered.contains(&name)));
    Value::Array(tools)
}

/// The definitions of a subagent's tools, `names` among `read`, `grep`, `find`, `ls`, `write`,
/// `edit` and the shells; bash's says it can write in `writable`, if any.
pub(super) fn child_definitions(names: &[&str], network: bool, writable: &[PathBuf]) -> Value {
    let tools = [
        "read",
        "grep",
        "find",
        "ls",
        "write",
        "edit",
        "bash",
        "powershell",
        "cmd",
    ]
    .into_iter()
    .filter(|tool| names.contains(tool))
    .map(|tool| {
        let mut definition = definition(tool, true, network);
        if tool == "bash" && !writable.is_empty() {
            let listed: Vec<String> = (writable.iter())
                .map(|path| path.display().to_string())
                .collect();
            definition["description"] = json!(format!(
                "Run a bash command in the working directory, in a sandbox {}: files can be \
changed only in {} (but their .git/hooks, .git/config, .scramjet and .agents) and in {}. Returns combined \
stdout/stderr, truncated to the last 2000 lines or 50KB, the whole output then saved to a file it names for read; a non-zero exit code is reported after \
the output.",
                super::sandbox::network_said(network),
                listed.join(", "),
                super::sandbox::TEMPORARY
            ));
        }
        definition
    });
    Value::Array(tools.collect())
}

/// What a subagent's shell tools say of how they are confined on Windows.
pub(super) const LOW_INTEGRITY: &str = "It runs at Windows' low integrity level: it cannot change \
files on this computer's disks, except in a TEMP of its own that is discarded when the command \
ends.";

/// Pi's definition of the coding tool `name`; `sandboxed`: a shell that runs in the read-only
/// sandbox, on the network if `network` says so.
fn definition(name: &str, sandboxed: bool, network: bool) -> Value {
    let confined = match sandboxed && cfg!(windows) {
        true => format!(" {LOW_INTEGRITY}"),
        false => String::new(),
    };
    let directory = match sandboxed {
        true => "working",
        false => "project",
    };
    match name {
        "read" => json!({"type":"function","name":"read","strict":false,
         "description":"Read a text file or an image (jpg, png, gif, webp), which is sent as an attachment. Text is truncated to 2000 lines or 50KB; use offset/limit (1-based line numbers) to read large files in parts.",
         "parameters":{"type":"object","properties":{
            "path":{"type":"string","description":"File path, relative to the project directory or absolute"},
            "offset":{"type":"integer","description":"First line to read (1-based)"},
            "limit":{"type":"integer","description":"Maximum number of lines to read"}},
          "required":["path"]}}),
        "write" => json!({"type":"function","name":"write","strict":false,
         "description":"Write content to a file. Creates the file if it doesn't exist, overwrites if it does. Automatically creates parent directories.",
         "parameters":{"type":"object","properties":{
            "path":{"type":"string","description":"Path to the file to write, relative to the project directory or absolute"},
            "content":{"type":"string","description":"Content to write to the file"}},
          "required":["path","content"]}}),
        "edit" => json!({"type":"function","name":"edit","strict":false,
         "description":"Edit a single file using exact text replacement. Every edits[].oldText must match a unique, non-overlapping region of the original file, unless its replaceAll is set. If two changes affect the same block or nearby lines, merge them into one edit instead of emitting overlapping edits. Do not include large unchanged regions just to connect distant changes.",
         "parameters":{"type":"object","properties":{
            "path":{"type":"string","description":"Path to the file to edit, relative to the project directory or absolute"},
            "edits":{"type":"array",
                "description":"One or more targeted replacements. Each edit is matched against the original file, not incrementally. Do not include overlapping or nested edits. If two changes touch the same block or nearby lines, merge them into one edit instead.",
                "items":{"type":"object","properties":{
                "oldText":{"type":"string","description":"Exact text for one targeted replacement. It must be unique in the original file unless replaceAll is set, and must not overlap with any other edits[].oldText in the same call."},
                "newText":{"type":"string","description":"Replacement text for this targeted edit."},
                "replaceAll":{"type":"boolean","description":"Replace every occurrence of oldText rather than requiring it to be unique (default false)."}},"required":["oldText","newText"]}}},
          "required":["path","edits"]}}),
        "bash" => json!({"type":"function","name":"bash","strict":false,
         "description":match sandboxed && !cfg!(windows) {
            true => format!("Run a bash command in the working directory, in a read-only sandbox {}: no file can be changed, except in {}. Returns combined stdout/stderr, truncated to the last 2000 lines or 50KB, the whole output then saved to a file it names for read; a non-zero exit code is reported after the output.", super::sandbox::network_said(network), super::sandbox::TEMPORARY),
            false => format!("Run a bash command in the {directory} directory.{confined} Returns combined stdout/stderr, truncated to the last 2000 lines or 50KB, the whole output then saved to a file it names for read; a non-zero exit code is reported after the output."),
         },
         "parameters":{"type":"object","properties":{
            "command":{"type":"string","description":"Bash command to execute"},
            "timeout":{"type":"integer","description":"Seconds before the command is killed (1800, 30 minutes, by default)"}},
          "required":["command"]}}),
        "powershell" => json!({"type":"function","name":"powershell","strict":false,
         "description":format!("Run a PowerShell command in the {directory} directory.{confined} Returns combined stdout/stderr, truncated to the last 2000 lines or 50KB, the whole output then saved to a file it names for read; a non-zero exit code is reported after the output. {}", powershell_edition()),
         "parameters":{"type":"object","properties":{
            "command":{"type":"string","description":"PowerShell command to execute"},
            "timeout":{"type":"integer","description":"Seconds before the command is killed (1800, 30 minutes, by default)"}},
          "required":["command"]}}),
        "cmd" => json!({"type":"function","name":"cmd","strict":false,
         "description":format!("Run a command line with cmd.exe in the {directory} directory, for batch files and tools that expect cmd. One line: join commands with &, && or ||.{confined} Returns combined stdout/stderr, truncated to the last 2000 lines or 50KB, the whole output then saved to a file it names for read; a non-zero exit code is reported after the output."),
         "parameters":{"type":"object","properties":{
            "command":{"type":"string","description":"cmd.exe command line to execute"},
            "timeout":{"type":"integer","description":"Seconds before the command is killed (1800, 30 minutes, by default)"}},
          "required":["command"]}}),
        "grep" => json!({"type":"function","name":"grep","strict":false,
        "description":format!("Search file contents for a pattern. Returns matching lines with file paths and line numbers. Respects .gitignore. Output is truncated to {GREP_LIMIT} matches or {}KB (whichever is hit first). Long lines are truncated to {GREP_LINE_CHARS} chars.", MAX_BYTES / 1024),
        "parameters":{"type":"object","properties":{
            "pattern":{"type":"string","description":"Search pattern (regex or literal string)"},
            "path":{"type":"string","description":"Directory or file to search (default: current directory)"},
            "glob":{"type":"string","description":"Filter files by glob pattern, e.g. '*.ts' or '**/*.spec.ts'"},
            "ignoreCase":{"type":"boolean","description":"Case-insensitive search (default: false)"},
            "literal":{"type":"boolean","description":"Treat pattern as literal string instead of regex (default: false)"},
            "context":{"type":"integer","description":"Number of lines to show before and after each match (default: 0)"},
            "limit":{"type":"integer","description":format!("Maximum number of matches to return (default: {GREP_LIMIT})")}},
          "required":["pattern"]}}),
        "find" => json!({"type":"function","name":"find","strict":false,
        "description":format!("Search for files by glob pattern. Returns matching file paths relative to the current directory. Respects .gitignore. Output is truncated to {FIND_LIMIT} results or {}KB (whichever is hit first).", MAX_BYTES / 1024),
        "parameters":{"type":"object","properties":{
            "pattern":{"type":"string","description":"Glob pattern to match files, e.g. '*.ts', '**/*.json', or 'src/**/*.spec.ts'"},
            "path":{"type":"string","description":"Directory to search in (default: current directory)"},
            "limit":{"type":"integer","description":format!("Maximum number of results (default: {FIND_LIMIT})")}},
          "required":["pattern"]}}),
        _ => json!({"type":"function","name":"ls","strict":false,
        "description":format!("List directory contents. Returns entries sorted alphabetically, with '/' suffix for directories. Includes dotfiles. Output is truncated to {LS_LIMIT} entries or {}KB (whichever is hit first).", MAX_BYTES / 1024),
        "parameters":{"type":"object","properties":{
            "path":{"type":"string","description":"Directory to list (default: current directory)"},
            "limit":{"type":"integer","description":format!("Maximum number of entries to return (default: {LS_LIMIT})")}}}}),
    }
}

/// What the `powershell` tool's description says of the PowerShell found, as Claude Code's.
fn powershell_edition() -> &'static str {
    match crate::os::powershell().is_some_and(|program| crate::os::is_pwsh(&program)) {
        true => {
            "This is PowerShell 7 (pwsh): `&&`, `||`, `?:`, `??` and `?.` work; files are written as UTF-8 without a BOM."
        }
        false => {
            "This is Windows PowerShell 5.1 (powershell.exe): `&&`, `||`, `?:`, `??` and `?.` do not parse (run B after A succeeds with `A; if ($?) { B }`; use if/else and `$null -eq` checks). Don't redirect a native program's stderr with `2>&1`: it wraps each line in an error record and fails the command even when the program succeeded; stderr is captured already. `>`, `>>` and `Out-File` write UTF-8 with a BOM; pass `-Encoding utf8` to `Set-Content` and `Add-Content`. `ConvertFrom-Json` has no `-AsHashtable`."
        }
    }
}

/// What the user is asked to approve before a tool runs, if anything, when approvals are on.
pub(super) enum Approval {
    None,
    Ask(String),
}

pub(super) struct Call<'a> {
    pub name: &'a str,
    pub arguments: Value,
}

impl<'a> Call<'a> {
    pub fn parse(item: &'a Value) -> Result<Self, String> {
        let name = item["name"].as_str().unwrap_or_default();
        let arguments = serde_json::from_str(item["arguments"].as_str().unwrap_or("{}"))
            .map_err(|e| format!("invalid tool arguments: {e}"))?;
        // An MCP server's tool offered directly runs, shows and asks as its `mcp_call`.
        if let Some((server, tool)) = super::mcp::direct_name(name) {
            return Ok(Self {
                name: super::mcp::CALL,
                arguments: json!({"server": server, "tool": tool, "arguments": arguments}),
            });
        }
        Ok(Self { name, arguments })
    }
    fn str(&self, field: &str) -> Result<&str, String> {
        self.arguments[field]
            .as_str()
            .ok_or_else(|| format!("missing string argument `{field}`"))
    }
    /// `path`, with none or an empty one as the project itself.
    fn path_or_dot(&self) -> &str {
        match self.arguments["path"].as_str() {
            Some("") | None => ".",
            Some(path) => path,
        }
    }
    /// A one-line description for display.
    pub fn summary(&self) -> String {
        match self.name {
            name if is_shell(name) => self.arguments["command"].as_str().unwrap_or("").to_owned(),
            "ls" => shortened(self.path_or_dot()),
            "grep" | "find" => {
                let pattern = self.arguments["pattern"].as_str().unwrap_or("");
                let path = shortened(self.path_or_dot());
                match self.name {
                    "grep" => format!("/{pattern}/ in {path}"),
                    _ => format!("{pattern} in {path}"),
                }
            }
            super::subagent::NAME => super::subagent::summary(&self.arguments),
            super::get_command::NAME => super::get_command::summary(&self.arguments),
            super::switch::NAME => super::switch::summary(&self.arguments),
            super::permissions::NAME => super::permissions::summary(&self.arguments),
            name if super::publish::TOOLS.contains(&name) => {
                super::publish::summary(name, &self.arguments)
            }
            super::status::NAME => match self.arguments["status"].as_str() {
                Some(status) => status.to_owned(),
                None => super::suggest::summary(&self.arguments),
            },
            super::mcp::SEARCH | super::mcp::CALL => {
                super::mcp::summary_line(self.name, &self.arguments)
            }
            super::status::RECORD => super::status::record_summary(&self.arguments),
            "read" => {
                let path = shortened(self.arguments["path"].as_str().unwrap_or(""));
                path + &self.lines()
            }
            _ => shortened(self.arguments["path"].as_str().unwrap_or("")),
        }
    }
    /// A read's line range as its call line shows it (`:3-10`, `:3`), if it asks for one.
    fn lines(&self) -> String {
        let (offset, limit) = (
            self.arguments["offset"].as_u64(),
            self.arguments["limit"].as_u64(),
        );
        let start = offset.unwrap_or(1).max(1);
        match limit {
            _ if offset.is_none() && limit.is_none() => String::new(),
            Some(limit) => format!(":{start}-{}", (start + limit).saturating_sub(1)),
            None => format!(":{start}"),
        }
    }
    /// As Scramjet's compact reads, a read of a skill's `SKILL.md`, an `AGENTS.md` or
    /// `CLAUDE.md`, or the README the instructions point to or a guide it links, by its path in
    /// `root`.
    pub fn compact(&self, root: &Path) -> Option<CompactRead> {
        let given = (self.arguments["path"].as_str()).filter(|_| self.name == "read")?;
        let path = resolve(root, given);
        let name = path.file_name()?.to_str()?;
        let lines = self.lines();
        if name == "SKILL.md" {
            let skill = path.parent().and_then(Path::file_name);
            let skill = skill.map_or(name.into(), |skill| skill.to_string_lossy());
            return Some(CompactRead::Skill(format!("{skill}{lines}")));
        }
        if let Some(document) = super::builtin::document(&path) {
            let shown = document.strip_prefix("docs/").unwrap_or(document);
            return Some(CompactRead::Docs(format!("{shown}{lines}")));
        }
        if !matches!(name, "AGENTS.md" | "AGENTS.MD" | "CLAUDE.md" | "CLAUDE.MD") {
            return None;
        }
        let shown = match path.strip_prefix(root) {
            Ok(relative) => relative.display().to_string(),
            Err(_) => shortened(&path.to_string_lossy()),
        };
        Some(CompactRead::Resource(format!("{shown}{lines}")))
    }
    pub fn approval(&self, root: &Path) -> Approval {
        match self.name {
            super::mcp::CALL => Approval::Ask(format!(
                "Call {} on MCP server {}",
                self.arguments["tool"].as_str().unwrap_or(""),
                self.arguments["server"].as_str().unwrap_or("")
            )),
            // The call line above the question shows the whole command.
            name if is_shell(name) => Approval::Ask(format!("Run in {}", root.display())),
            "write" | "edit" => {
                let given = self.arguments["path"].as_str().unwrap_or("");
                let path = resolve(root, given);
                let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_owned());
                let outside = format!("{} outside the project: {given}", self.name);
                match super::sandbox::real_path(&path) {
                    Some(real) if real.starts_with(&root) => Approval::None,
                    // From the root's real path, as on macOS a project under /var is under
                    // /private/var.
                    Some(real) if real != path && real != resolve(&root, given) => Approval::Ask(
                        format!("{outside} (through a symlink to {})", real.display()),
                    ),
                    Some(_) => Approval::Ask(outside),
                    None => Approval::Ask(format!(
                        "{} through a symlink that leads nowhere: {given}",
                        self.name
                    )),
                }
            }
            _ => Approval::None,
        }
    }
    /// `progress` receives the end of a running command's output as it grows. With `hidden`, the
    /// tools do not show or change the credential stores: a path in them is refused, `grep` and
    /// `find` leave them out and bash runs with them hidden.
    pub fn run(
        &self,
        root: &Path,
        hidden: Option<&Hidden>,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(&str),
    ) -> Result<Output, String> {
        if let Some(hidden) = hidden {
            self.check_path(root, hidden)?;
        }
        let text = match self.name {
            "read" => return read(root, self, hidden, cancel),
            "ls" => ls(root, self)?,
            "grep" => grep(root, self, hidden, cancel)?,
            "find" => find(root, self, hidden, cancel)?,
            "write" | "edit" => {
                let put = |path: &Path, content: &str| put(path, content, hidden);
                return match self.name {
                    "write" => write(root, self, &put),
                    _ => edit(root, self, hidden, &put),
                };
            }
            "bash" => return bash(root, self, hidden, cancel, progress),
            "powershell" | "cmd" if hidden.is_none() => {
                let command = self.str("command")?;
                let ran = run_windows_shell(
                    root,
                    self.name,
                    command,
                    false,
                    timeout(self),
                    cancel,
                    progress,
                )?;
                return Ok(ran.tool_output());
            }
            "powershell" | "cmd" => {
                return Err(format!(
                    "{} cannot run with the credential stores hidden",
                    self.name
                ));
            }
            other => return Err(format!("Tool {other} not found")),
        };
        Ok(Output {
            text,
            detail: None,
            failed: false,
            images: Vec::new(),
        })
    }

    /// As `run` in the main agent's `sandbox`, with the credential stores `hidden`: bash runs
    /// confined as it says, and `write` and `edit` only where it lets them.
    pub fn run_in_sandbox(
        &self,
        root: &Path,
        sandbox: &Sandbox,
        hidden: &Hidden,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(&str),
    ) -> Result<Output, String> {
        let mut bound = sandbox.writable_roots(root);
        bound.push(root.to_owned());
        match self.in_scratch(root, hidden, &bound) {
            Some((call, scratch)) => from_scratch(
                call.sandboxed(root, sandbox, Some(&scratch), hidden, cancel, progress),
                &scratch,
            ),
            None => self.sandboxed(root, sandbox, None, hidden, cancel, progress),
        }
    }

    /// This file tool's call with its path in `/tmp` where the agent's sandboxed commands have
    /// it (`Hidden::in_scratch`), and that directory.
    fn in_scratch(
        &self,
        root: &Path,
        hidden: &Hidden,
        bound: &[PathBuf],
    ) -> Option<(Self, PathBuf)> {
        if !matches!(
            self.name,
            "read" | "ls" | "grep" | "find" | "write" | "edit"
        ) {
            return None;
        }
        let path = resolve(root, self.arguments["path"].as_str()?);
        let (mapped, scratch) = hidden.in_scratch(&path, bound, self.name == "write")?;
        let mut arguments = self.arguments.clone();
        arguments["path"] = mapped.to_string_lossy().into();
        let call = Call {
            name: self.name,
            arguments,
        };
        Some((call, scratch))
    }

    fn sandboxed(
        &self,
        root: &Path,
        sandbox: &Sandbox,
        scratch: Option<&Path>,
        hidden: &Hidden,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(&str),
    ) -> Result<Output, String> {
        match self.name {
            "write" | "edit" => {
                let path = resolve(root, self.arguments["path"].as_str().unwrap_or(""));
                if scratch.is_none() {
                    sandbox.check_write(root, &path)?;
                }
                self.check_path(root, hidden)?;
                let put = |path: &Path, content: &str| match scratch {
                    Some(scratch) => {
                        super::sandbox::write_scratch(scratch, path, content.as_bytes())
                    }
                    None => sandbox.write(root, path, content.as_bytes()),
                };
                match self.name {
                    "write" => write(root, self, &put),
                    _ => edit(root, self, Some(hidden), &put),
                }
            }
            "bash" => {
                let (process, program) = self.bash_process(root, Some(sandbox), Some(hidden))?;
                let timeout = timeout(self);
                Ok(run_process(process, program, false, timeout, cancel, progress)?.tool_output())
            }
            _ => self.run(root, Some(hidden), cancel, progress),
        }
    }

    /// As `run` for a subagent's tools, none of which changes a file or shows the credential
    /// stores `hidden`: bash runs in the read-only sandbox, on the network if `network` says so.
    pub fn run_read_only(
        &self,
        root: &Path,
        hidden: &Hidden,
        network: bool,
        cancel: &AtomicBool,
    ) -> Result<Output, String> {
        match self.in_scratch(root, hidden, &[root.to_owned()]) {
            Some((call, scratch)) => {
                from_scratch(call.read_only(root, hidden, network, cancel), &scratch)
            }
            None => self.read_only(root, hidden, network, cancel),
        }
    }

    fn read_only(
        &self,
        root: &Path,
        hidden: &Hidden,
        network: bool,
        cancel: &AtomicBool,
    ) -> Result<Output, String> {
        self.check_path(root, hidden)?;
        let text = match self.name {
            "read" => return read(root, self, Some(hidden), cancel),
            "ls" => ls(root, self)?,
            "grep" => grep(root, self, Some(hidden), cancel)?,
            "find" => find(root, self, Some(hidden), cancel)?,
            "bash" => {
                let ran = run_sandboxed(
                    root,
                    self.str("command")?,
                    hidden,
                    network,
                    timeout(self),
                    cancel,
                    &mut |_| {},
                )?;
                return Ok(ran.tool_output());
            }
            "powershell" | "cmd" if cfg!(windows) => {
                let command = self.str("command")?;
                let timeout = timeout(self);
                let ran = run_windows_shell(
                    root,
                    self.name,
                    command,
                    true,
                    timeout,
                    cancel,
                    &mut |_| {},
                )?;
                return Ok(ran.tool_output());
            }
            other => return Err(format!("Tool {other} not found")),
        };
        Ok(Output {
            text,
            detail: None,
            failed: false,
            images: Vec::new(),
        })
    }

    /// The process that runs this bash call's command in `root`: in the main agent's `sandbox`,
    /// else with `hidden` hidden from it, else as it is; with the name its errors give it.
    fn bash_process(
        &self,
        root: &Path,
        sandbox: Option<&Sandbox>,
        hidden: Option<&Hidden>,
    ) -> Result<(Command, &'static str), String> {
        let command = self.str("command")?;
        Ok(match (sandbox, hidden) {
            (Some(sandbox), Some(hidden)) => (
                sandbox::sandboxed(root, command, hidden, sandbox)?,
                sandbox::PROGRAM,
            ),
            (_, Some(hidden)) => (sandbox::hiding(root, command, hidden)?, sandbox::PROGRAM),
            (_, None) => {
                let mut process = Command::new(shell_program()?);
                bash_runs(&mut process, command);
                process.current_dir(root);
                (process, "bash")
            }
        })
    }

    /// Refuses a path argument in a hidden credential store; the shells have none.
    fn check_path(&self, root: &Path, hidden: &Hidden) -> Result<(), String> {
        match self.name {
            name if is_shell(name) => Ok(()),
            _ => hidden.check(&resolve(
                root,
                self.arguments["path"].as_str().unwrap_or("."),
            )),
        }
    }
}

/// What a call `in_scratch` gave, with its private directory `scratch` named `/tmp` again, as
/// the model knows it.
fn from_scratch(ran: Result<Output, String>, scratch: &Path) -> Result<Output, String> {
    let scratch = scratch.to_string_lossy();
    let shown = |text: &str| text.replace(&*scratch, "/tmp");
    match ran {
        Ok(mut output) => {
            output.text = shown(&output.text);
            match &mut output.detail {
                Some(ToolDetail::Read(path)) | Some(ToolDetail::Written { path, .. }) => {
                    *path = shown(path);
                }
                _ => {}
            }
            Ok(output)
        }
        Err(error) => Err(shown(&error)),
    }
}

#[derive(Debug)]
pub(super) struct Output {
    /// What the model receives, with `images`.
    pub text: String,
    pub detail: Option<ToolDetail>,
    /// The tool ran but reports failure, such as a command's non-zero exit.
    pub failed: bool,
    pub images: Vec<Image>,
}

impl Output {
    pub fn failure(text: String) -> Self {
        Self {
            text,
            detail: None,
            failed: true,
            images: Vec::new(),
        }
    }
    /// The result's `output` as the conversation keeps it: the text, or with an image the
    /// Responses content parts.
    pub fn sent(&self) -> Value {
        if self.images.is_empty() {
            return json!(self.text);
        }
        let text = json!({"type":"input_text","text":self.text});
        let images = self.images.iter().map(Image::part);
        Value::Array(std::iter::once(text).chain(images).collect())
    }
}

/// The text of a tool result's `output`, without the images it may have.
pub(super) fn result_text(output: &Value) -> String {
    match output {
        Value::Array(parts) => (parts.iter())
            .filter_map(|part| part["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        output => output.as_str().unwrap_or_default().to_owned(),
    }
}

/// How many images a tool result's `output` has.
pub(super) fn result_images(output: &Value) -> usize {
    (output.as_array().into_iter().flatten())
        .filter(|part| part["type"] == "input_image")
        .count()
}

/// How many images a conversation item has: a tool result's, or a user message's.
pub(super) fn item_images(item: &Value) -> usize {
    result_images(&item["output"]) + result_images(&item["content"])
}

/// Writes `text` to a file beside `path`'s target and renames it over the target, so a reader
/// never sees part of it. A symbolic link stays one.
pub fn write_replacing(path: &Path, text: &str) -> io::Result<()> {
    let target = match std::fs::canonicalize(path) {
        Ok(target) => target,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if let Some(directory) = path.parent() {
                std::fs::create_dir_all(directory)?;
            }
            path.to_path_buf()
        }
        Err(error) => return Err(error),
    };
    let temporary = temporary_beside(&target);
    let written =
        std::fs::write(&temporary, text).and_then(|()| std::fs::rename(&temporary, &target));
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written
}

/// A name beside `path` for a write to rename over it, which no other write of this process or
/// another's takes at the same time: ACP's sessions save the same files from their own threads.
pub fn temporary_beside(path: &Path) -> PathBuf {
    static WRITES: AtomicU64 = AtomicU64::new(0);
    let write = WRITES.fetch_add(1, Ordering::Relaxed);
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(format!(".{}.{write}.tmp", std::process::id()));
    PathBuf::from(temporary)
}

/// A path in the home directory as `~/...`, as Scramjet shows tool paths.
pub fn shortened(path: &str) -> String {
    let home = std::env::home_dir().filter(|home| home.parent().is_some());
    match home
        .as_ref()
        .and_then(|home| home.to_str())
        .map(|home| path.strip_prefix(home))
    {
        Some(Some(rest)) if rest.is_empty() || rest.starts_with(std::path::is_separator) => {
            format!("~{rest}")
        }
        _ => path.to_owned(),
    }
}

/// Resolves `path` against the project root without following symlinks. A leading `~` is the
/// home directory, as in Scramjet.
pub(super) fn resolve(root: &Path, path: &str) -> PathBuf {
    let joined = match crate::os::after_tilde(path).zip(std::env::home_dir()) {
        Some((rest, home)) => home.join(rest),
        None => root.join(path),
    };
    let mut resolved = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::ParentDir => {
                resolved.pop();
            }
            Component::CurDir => {}
            other => resolved.push(other),
        }
    }
    resolved
}

/// The file at `path`, checked against the stores `hidden` as opened. Only a regular file is
/// read: a device such as `/dev/zero` may never end, and a FIFO, opened without waiting for a
/// writer, would wait in the read.
fn regular_file(path: &Path, hidden: Option<&Hidden>) -> Result<std::fs::File, String> {
    let failed = |e: io::Error| format!("{}: {e}", path.display());
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32);
    }
    // Without it Windows refuses to open a directory, so the check below could not say so.
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        options.custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
    }
    let file = match hidden {
        Some(hidden) => hidden.opened(path, options.open(path))?,
        None => options.open(path).map_err(failed)?,
    };
    let kind = file.metadata().map_err(failed)?.file_type();
    if kind.is_dir() {
        return Err(format!("{} is a directory; use ls", path.display()));
    }
    if !kind.is_file() {
        return Err(format!(
            "{} is not a regular file (a device, FIFO or socket may never end); use bash with a \
limit, such as head -c",
            path.display()
        ));
    }
    Ok(file)
}

/// The contents of the file at `path`, checked against the stores `hidden` as opened.
fn contents(path: &Path, hidden: Option<&Hidden>) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let read = regular_file(path, hidden)?.read_to_end(&mut bytes);
    read.map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(bytes)
}

fn read(
    root: &Path,
    call: &Call,
    hidden: Option<&Hidden>,
    cancel: &AtomicBool,
) -> Result<Output, String> {
    let given = call.str("path")?;
    let path = resolve(root, given);
    let failed = |e: io::Error| format!("{}: {e}", path.display());
    let mut file = regular_file(&path, hidden)?;
    // As much as `image::mime` looks at.
    let mut start = Vec::new();
    let read = (&mut file).take(4100).read_to_end(&mut start);
    read.map_err(failed)?;
    let (text, image) = match image::mime(&start) {
        Some(mime) => {
            file.read_to_end(&mut start).map_err(failed)?;
            read_image(&start, mime)
        }
        None => {
            let scanned = Scanned::scan(&start, &mut file, call, cancel).map_err(|e| match e {
                Scan::Failed(error) => failed(error),
                Scan::NotText => format!("{} is not a UTF-8 text file", path.display()),
                Scan::Aborted => "Operation aborted".into(),
            })?;
            (read_text(scanned, call, given)?, None)
        }
    };
    Ok(Output {
        text,
        detail: Some(ToolDetail::Read(given.to_owned())),
        failed: false,
        images: image.into_iter().collect(),
    })
}

/// Scramjet's text for an image, which says how it was scaled or why it is left out.
fn read_image(bytes: &[u8], mime: &'static str) -> (String, Option<Image>) {
    match image::fit(bytes, mime) {
        Some(fitted) => {
            let mut text = format!("Read image file [{}]", fitted.image.mime);
            if let Some(note) = fitted.note() {
                text = format!("{text}\n{note}");
            }
            (text, Some(fitted.image))
        }
        None => (
            format!(
                "Read image file [{mime}]\n[Image omitted: could not be resized below the \
inline image size limit.]"
            ),
            None,
        ),
    }
}

fn read_offset(call: &Call) -> usize {
    call.arguments["offset"].as_u64().unwrap_or(1).max(1) as usize
}

/// A line `read` may show, kept only up to just over what it can show.
struct Line {
    kept: Vec<u8>,
    len: usize,
    ended: bool,
}

/// A text file as `read` shows it: its number of lines (as `split_inclusive('\n')` counts them)
/// and the lines from the offset that the limits may show, read in pieces so that a large file
/// is never held whole.
struct Scanned {
    lines: usize,
    window: Vec<Line>,
}

enum Scan {
    Failed(io::Error),
    NotText,
    Aborted,
}

impl Scanned {
    fn scan(
        start: &[u8],
        file: &mut impl Read,
        call: &Call,
        cancel: &AtomicBool,
    ) -> Result<Scanned, Scan> {
        let first = read_offset(call) - 1;
        let limit = call.arguments["limit"]
            .as_u64()
            .map_or(usize::MAX, |n| n as usize);
        let end = first.saturating_add(limit.min(MAX_LINES));
        let mut scanned = Scanned {
            lines: 0,
            window: Vec::new(),
        };
        let (mut line, mut window_bytes) = (
            Line {
                kept: Vec::new(),
                len: 0,
                ended: false,
            },
            0,
        );
        // The bytes of a character a piece ends within, carried into the next.
        let mut carried = Vec::new();
        let mut piece = start.to_vec();
        let mut buffer = vec![0; 64 * 1024];
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Scan::Aborted);
            }
            carried.extend_from_slice(&piece);
            match std::str::from_utf8(&carried) {
                Ok(_) => carried.clear(),
                Err(error) if error.error_len().is_none() => {
                    carried.drain(..error.valid_up_to());
                }
                Err(_) => return Err(Scan::NotText),
            }
            let mut rest = &piece[..];
            while !rest.is_empty() {
                let ends = rest.iter().position(|&b| b == b'\n');
                let part = &rest[..ends.map_or(rest.len(), |at| at + 1)];
                let shown = (first..end).contains(&scanned.lines) && window_bytes <= MAX_BYTES;
                if shown {
                    let room = (MAX_BYTES + 1).saturating_sub(line.kept.len());
                    line.kept.extend_from_slice(&part[..part.len().min(room)]);
                }
                line.len += part.len();
                rest = &rest[part.len()..];
                if ends.is_some() {
                    line.ended = true;
                    let done = std::mem::replace(
                        &mut line,
                        Line {
                            kept: Vec::new(),
                            len: 0,
                            ended: false,
                        },
                    );
                    if shown {
                        window_bytes += done.len;
                        scanned.window.push(done);
                    }
                    scanned.lines += 1;
                }
            }
            let read = loop {
                match file.read(&mut buffer) {
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    read => break read.map_err(Scan::Failed)?,
                }
            };
            if read == 0 {
                break;
            }
            piece = buffer[..read].to_vec();
        }
        if !carried.is_empty() {
            return Err(Scan::NotText);
        }
        if line.len > 0 {
            if (first..end).contains(&scanned.lines) && window_bytes <= MAX_BYTES {
                scanned.window.push(line);
            }
            scanned.lines += 1;
        }
        Ok(scanned)
    }
}

fn read_text(scanned: Scanned, call: &Call, given: &str) -> Result<String, String> {
    let lines = scanned.lines;
    let offset = read_offset(call);
    if offset > lines.max(1) {
        return Err(format!(
            "offset {offset} is past the end of the file ({lines} lines)"
        ));
    }
    let mut output = String::new();
    let mut shown = 0;
    let mut by_bytes = false;
    for line in &scanned.window {
        if output.len() + line.len > MAX_BYTES {
            by_bytes = true;
            break;
        }
        output.push_str(&String::from_utf8_lossy(&line.kept));
        shown += 1;
    }
    // As Scramjet's: a line too long to show at all is pointed to, else the next read would
    // start at it again.
    if shown == 0 && by_bytes {
        let first = &scanned.window[0];
        let size = size_text(first.len - usize::from(first.ended));
        return Ok(format!(
            "[Line {offset} is {size}, exceeds {} limit. Use bash: sed -n '{offset}p' {} | head -c \
{MAX_BYTES}]",
            size_text(MAX_BYTES),
            shell_word(given)
        ));
    }
    let last = offset - 1 + shown;
    if last < lines {
        let limit = match by_bytes {
            true => format!(" ({} limit)", size_text(MAX_BYTES)),
            false => String::new(),
        };
        output.push_str(&format!(
            "\n{READ_MORE}{offset}-{last} of {lines}{limit}. Use offset={} to continue.]",
            last + 1
        ));
    }
    Ok(output)
}

/// A size as Scramjet's `formatSize` writes it.
fn size_text(bytes: usize) -> String {
    match bytes {
        0..1024 => format!("{bytes}B"),
        1024..1_048_576 => format!("{:.1}KB", bytes as f64 / 1024.0),
        _ => format!("{:.1}MB", bytes as f64 / 1_048_576.0),
    }
}

/// `text` as one shell word, quoted only when it needs to be.
fn shell_word(text: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_./~+,:@%-".contains(c);
    match !text.is_empty() && text.chars().all(plain) {
        true => text.to_owned(),
        false => format!("'{}'", text.replace('\'', r"'\''")),
    }
}

/// Writes a file, making the directories missing.
type Put<'a> = dyn Fn(&Path, &str) -> Result<(), String> + 'a;

/// Writes `content` to `path`, checked against the stores `hidden` as opened. A file that exists
/// is replaced whole, so that a full disk or a kill leaves it as it was.
fn put(path: &Path, content: &str, hidden: Option<&Hidden>) -> Result<(), String> {
    #[cfg(windows)]
    {
        if let Some(hidden) = hidden {
            hidden.check(path)?;
        }
        put_windows(path, content)
    }
    #[cfg(unix)]
    put_unix(path, content, hidden)
}

#[cfg(windows)]
fn put_windows(path: &Path, content: &str) -> Result<(), String> {
    use std::io::Write;
    let failed = |e: io::Error| format!("{}: {e}", path.display());
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let mut file = match std::fs::OpenOptions::new().write(true).open(&real) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return std::fs::write(path, content).map_err(failed);
        }
        opened => opened.map_err(failed)?,
    };
    // As on Unix, a new file would leave the old content under its other names.
    if crate::os::has_other_links(&file) {
        return in_place(&mut file, content).map_err(failed);
    }
    let (Some(parent), Some(name)) = (real.parent(), real.file_name()) else {
        return Err(format!("{}: not a file", path.display()));
    };
    let temp = parent.join(temp_name(name));
    let refused = |error: &io::Error| error.kind() == io::ErrorKind::PermissionDenied;
    let made = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp);
    let replaced = made.and_then(|mut made| {
        made.set_permissions(file.metadata()?.permissions())?;
        made.write_all(content.as_bytes())?;
        drop(made);
        std::fs::rename(&temp, &real)
    });
    match replaced {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = std::fs::remove_file(&temp);
            match refused(&error) {
                // A directory that takes no new file, or a file another program holds open.
                true => in_place(&mut file, content).map_err(failed),
                false => Err(failed(error)),
            }
        }
    }
}

#[cfg(unix)]
fn put_unix(path: &Path, content: &str, hidden: Option<&Hidden>) -> Result<(), String> {
    use rustix::{
        fs::{Mode, OFlags},
        io::Errno,
    };
    let failed = |e: io::Error| format!("{}: {e}", path.display());
    let real;
    let at = match hidden {
        Some(_) => path,
        None => {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("{}: {e}", parent.display()))?;
            }
            // A symlink's file is replaced, the link kept.
            real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
            &real
        }
    };
    let (Some(parent), Some(name)) = (at.parent(), at.file_name()) else {
        return Err(format!("{}: not a file", path.display()));
    };
    // With the stores hidden, made only in a directory checked as opened, and a symlink there
    // followed only to a file that exists, so that nothing is made in a store before the check
    // refuses it.
    let directory = match hidden {
        Some(hidden) => checked_directory(parent, hidden)?,
        None => {
            let flags = super::sandbox::LOOKUP | OFlags::DIRECTORY | OFlags::CLOEXEC;
            let opened = rustix::fs::open(parent, flags, Mode::empty());
            std::fs::File::from(opened.map_err(|e| failed(e.into()))?)
        }
    };
    let checked = |file: rustix::io::Result<rustix::fd::OwnedFd>| {
        let file = file.map(std::fs::File::from).map_err(io::Error::from);
        match hidden {
            Some(hidden) => hidden.opened(path, file),
            None => file.map_err(failed),
        }
    };
    let flags = OFlags::WRONLY | OFlags::CLOEXEC;
    let made = OFlags::CREATE | OFlags::NOFOLLOW;
    let mode = Mode::from_raw_mode(0o666);
    match rustix::fs::openat(&directory, name, flags | OFlags::NOFOLLOW, Mode::empty()) {
        Err(Errno::NOENT) => {
            let mut file = checked(rustix::fs::openat(&directory, name, flags | made, mode))?;
            in_place(&mut file, content).map_err(failed)
        }
        // A symlink the path did not resolve: one left dangling is made only with the stores
        // shown, as before, and written in place.
        Err(Errno::LOOP) => {
            let flags = match hidden {
                Some(_) => flags,
                None => flags | OFlags::CREATE,
            };
            let mut file = checked(rustix::fs::openat(&directory, name, flags, mode))?;
            in_place(&mut file, content).map_err(failed)
        }
        opened => {
            let file = checked(opened)?;
            replace(&directory, name, file, content).map_err(failed)
        }
    }
}

/// Replaces the file `file` opened as `name` in `directory` by a new one holding `content`, with
/// its mode and group. A file with other links, or owned by someone else, is written in place,
/// as a new file would leave its other names or change its owner; so is one in a directory
/// that refuses a new file.
#[cfg(unix)]
fn replace(
    directory: &std::fs::File,
    name: &std::ffi::OsStr,
    mut file: std::fs::File,
    content: &str,
) -> io::Result<()> {
    use rustix::{
        fs::{AtFlags, Mode, OFlags},
        io::Errno,
        process::Gid,
    };
    use std::io::Write;
    let stat = rustix::fs::fstat(&file)?;
    if stat.st_nlink > 1 || stat.st_uid != rustix::process::geteuid().as_raw() {
        return in_place(&mut file, content);
    }
    let temp = temp_name(name);
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW;
    let made = rustix::fs::openat(
        directory,
        &temp,
        flags | OFlags::CLOEXEC,
        Mode::from_raw_mode(0o600),
    );
    let mut made = match made {
        Err(Errno::ACCESS | Errno::PERM | Errno::NAMETOOLONG) => {
            return in_place(&mut file, content);
        }
        made => std::fs::File::from(made?),
    };
    let removed = |error: io::Error| {
        let _ = rustix::fs::unlinkat(directory, &temp, AtFlags::empty());
        error
    };
    let group = rustix::fs::fstat(&made)
        .map_err(|e| removed(e.into()))?
        .st_gid;
    if group != stat.st_gid {
        let group = Gid::from_raw(stat.st_gid);
        if let Err(error) = rustix::fs::fchown(&made, None, Some(group)) {
            removed(error.into());
            return in_place(&mut file, content);
        }
    }
    // After the group, as changing it clears the set-id bits.
    #[allow(clippy::unnecessary_cast)]
    let mode = Mode::from_raw_mode((stat.st_mode as u32 & 0o7777) as _);
    rustix::fs::fchmod(&made, mode).map_err(|e| removed(e.into()))?;
    made.write_all(content.as_bytes()).map_err(removed)?;
    drop(made);
    rustix::fs::renameat(directory, &temp, directory, name).map_err(|e| removed(e.into()))
}

/// Writes `content` over `file`'s, once the disk has room for it.
fn in_place(file: &mut std::fs::File, content: &str) -> io::Result<()> {
    crate::os::overwrite(file, content.as_bytes())
}

/// A name, unused by anyone else, for the new file replacing `name` beside it.
fn temp_name(name: &std::ffi::OsStr) -> std::ffi::OsString {
    static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let count = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut temp = std::ffi::OsString::from(".");
    temp.push(name);
    temp.push(format!(".{}-{count}.scramjet", std::process::id()));
    temp
}

/// The directory `path`, checked against the stores `hidden` as opened, made where missing in
/// the directory above it, itself checked first.
#[cfg(unix)]
fn checked_directory(path: &Path, hidden: &Hidden) -> Result<std::fs::File, String> {
    use rustix::{
        fs::{Mode, OFlags},
        io::Errno,
    };
    let flags = super::sandbox::LOOKUP | OFlags::DIRECTORY | OFlags::CLOEXEC;
    let failed = |e: Errno| format!("{}: {}", path.display(), io::Error::from(e));
    let opened = match rustix::fs::open(path, flags, Mode::empty()) {
        Err(Errno::NOENT) => {
            let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
                return Err(failed(Errno::NOENT));
            };
            let above = checked_directory(parent, hidden)?;
            match rustix::fs::mkdirat(&above, name, Mode::from_raw_mode(0o777)) {
                Ok(()) | Err(Errno::EXIST) => {}
                Err(error) => return Err(failed(error)),
            }
            rustix::fs::openat(&above, name, flags | OFlags::NOFOLLOW, Mode::empty())
        }
        opened => opened,
    };
    let opened = opened.map(std::fs::File::from).map_err(io::Error::from);
    hidden.opened(path, opened)
}

fn write(root: &Path, call: &Call, put: &Put) -> Result<Output, String> {
    let given = call.str("path")?;
    let path = resolve(root, given);
    let content = call.str("content")?;
    let created = std::fs::symlink_metadata(&path).is_err();
    put(&path, content)?;
    Ok(Output {
        text: format!("Wrote {} bytes to {}", content.len(), path.display()),
        detail: Some(ToolDetail::Written {
            path: given.to_owned(),
            content: content.to_owned(),
            created,
        }),
        failed: false,
        images: Vec::new(),
    })
}

/// "on lines 3, 17 and 40", for a refused edit: Scramjet's message gives only the count, and
/// local models then search the file again before adding context.
fn on_lines(mut lines: Vec<usize>) -> String {
    const SHOWN: usize = 10;
    lines.dedup();
    let shown: Vec<String> = lines.iter().take(SHOWN).map(usize::to_string).collect();
    match (&shown[..], lines.len().saturating_sub(SHOWN)) {
        ([line], _) => format!("all on line {line}"),
        ([first @ .., last], 0) => format!("on lines {} and {last}", first.join(", ")),
        (_, more) => format!("on lines {} and {more} more", shown.join(", ")),
    }
}

fn edit(root: &Path, call: &Call, hidden: Option<&Hidden>, put: &Put) -> Result<Output, String> {
    let path = resolve(root, call.str("path")?);
    let original = String::from_utf8(contents(&path, hidden)?)
        .map_err(|_| format!("{}: stream did not contain valid UTF-8", path.display()))?;
    // As Scramjet's `prepareEditArguments`: `edits` may come as a JSON string, and one edit's
    // fields beside it.
    let parsed: Option<Value>;
    let mut unreadable = None;
    let mut edits: Vec<&Value> = match &call.arguments["edits"] {
        Value::Array(edits) => edits.iter().collect(),
        Value::String(text) => {
            parsed = serde_json::from_str(text)
                .map_err(|error| unreadable = Some(error.to_string()))
                .ok();
            parsed
                .as_ref()
                .and_then(Value::as_array)
                .map_or_else(Vec::new, |edits| edits.iter().collect())
        }
        _ => Vec::new(),
    };
    if call.arguments["oldText"].is_string() && call.arguments["newText"].is_string() {
        edits.push(&call.arguments);
    }
    if let (true, Some(error)) = (edits.is_empty(), unreadable) {
        return Err(format!(
            "Edit tool input is invalid. edits came as a string that is not valid JSON \
             ({error}); send edits as an array of {{oldText, newText}} objects."
        ));
    }
    if edits.is_empty() {
        return Err(
            "Edit tool input is invalid. edits must contain at least one replacement.".into(),
        );
    }
    // Scramjet's wording; `edits[N]` rather than `edit N`, which models read as 1-based.
    let single = edits.len() == 1;
    let shown = path.display();
    let finder = matching::Finder::new(&original);
    let mut spans = Vec::with_capacity(edits.len());
    for (index, edit) in edits.iter().enumerate() {
        let old = edit["oldText"]
            .as_str()
            .ok_or(format!("edits[{index}]: missing oldText"))?;
        let new = edit["newText"]
            .as_str()
            .ok_or(format!("edits[{index}]: missing newText"))?;
        if old.is_empty() {
            return Err(match single {
                true => format!("oldText must not be empty in {shown}."),
                false => format!("edits[{index}].oldText must not be empty in {shown}."),
            });
        }
        // Claude Code's Edit calls it `replace_all`, which models trained on it may send.
        let all = [&edit["replaceAll"], &edit["replace_all"]]
            .iter()
            .any(|flag| flag.as_bool() == Some(true));
        let (ranges, new) = match finder.find(old, new, all) {
            Ok(span) => span,
            Err(matching::Miss::Absent) => {
                return Err(match single {
                    true => format!(
                        "Could not find the exact text in {shown}. The old text must match exactly \
including all whitespace and newlines."
                    ),
                    false => format!(
                        "Could not find edits[{index}] in {shown}. The oldText must match exactly \
including all whitespace and newlines."
                    ),
                });
            }
            Err(matching::Miss::Many(lines)) => {
                let occurrences = lines.len();
                let at = on_lines(lines);
                return Err(match single {
                    true => format!(
                        "Found {occurrences} occurrences of the text in {shown}, {at}. The text \
must be unique. Please provide more context to make it unique, or set replaceAll to replace every \
occurrence."
                    ),
                    false => format!(
                        "Found {occurrences} occurrences of edits[{index}] in {shown}, {at}. Each \
oldText must be unique. Please provide more context to make it unique, or set its replaceAll to \
replace every occurrence."
                    ),
                });
            }
        };
        spans.extend(
            ranges
                .into_iter()
                .map(|(start, end)| (start, end, new.clone(), index)),
        );
    }
    spans.sort_by_key(|span| span.0);
    if let Some(pair) = spans.windows(2).find(|pair| pair[0].1 > pair[1].0) {
        return Err(format!(
            "edits[{}] and edits[{}] overlap in {shown}. Merge them into one edit or target \
disjoint regions.",
            pair[0].3, pair[1].3
        ));
    }
    let spans: Vec<_> = spans
        .iter()
        .map(|(start, end, new, _)| (*start, *end, new.as_str()))
        .collect();
    let mut updated = String::with_capacity(original.len());
    let mut cursor = 0;
    for (start, end, new) in &spans {
        updated.push_str(&original[cursor..*start]);
        updated.push_str(new);
        cursor = *end;
    }
    updated.push_str(&original[cursor..]);
    if updated == original {
        return Err(match single {
            true => format!(
                "No changes made to {shown}. The replacement produced identical content. This \
might indicate an issue with special characters or the text not existing as expected."
            ),
            false => {
                format!("No changes made to {shown}. The replacements produced identical content.")
            }
        });
    }
    put(&path, &updated)?;
    // Matches never cover a byte order mark; as in Scramjet, the diff leaves it out.
    let text = original.strip_prefix('\u{feff}').unwrap_or(&original);
    let skipped = original.len() - text.len();
    let text_spans: Vec<_> = spans
        .iter()
        .map(|&(start, end, new)| (start - skipped, end - skipped, new))
        .collect();
    Ok(Output {
        text: match spans.len() == edits.len() {
            true => format!("Applied {} edit(s) to {shown}", edits.len()),
            false => format!(
                "Applied {} edit(s), {} replacements, to {shown}",
                edits.len(),
                spans.len()
            ),
        },
        detail: Some(ToolDetail::Diff(diff(text, &text_spans))),
        failed: false,
        images: Vec::new(),
    })
}

/// Shows replacing the sorted, non-overlapping byte `spans` of `original` as numbered lines, as
/// Scramjet does: ` ` unchanged and `-` removed (old numbering), `+` added (new numbering), and
/// `...` for skipped unchanged lines.
fn diff(original: &str, spans: &[(usize, usize, &str)]) -> String {
    let line_of = |offset: usize| original[..offset].matches('\n').count();
    let old_lines: Vec<&str> = original.lines().collect();
    // Edits touching the same lines form one hunk of whole lines: its byte range and new text.
    let mut hunks: Vec<(usize, usize, String)> = Vec::new();
    let mut index = 0;
    while index < spans.len() {
        let start = original[..spans[index].0].rfind('\n').map_or(0, |i| i + 1);
        let mut end = start;
        let mut replaced = String::new();
        let mut cursor = start;
        while index < spans.len() && (spans[index].0 < end || cursor == start) {
            let (from, to, new) = spans[index];
            replaced.push_str(&original[cursor..from]);
            replaced.push_str(new);
            cursor = to;
            end = match original[..to].ends_with('\n') {
                true => to,
                false => original[to..]
                    .find('\n')
                    .map_or(original.len(), |i| to + i + 1),
            };
            index += 1;
        }
        replaced.push_str(&original[cursor..end]);
        hunks.push((start, end, replaced));
    }
    let mut ops: Vec<(char, &str)> = Vec::new();
    let mut next = 0;
    for (start, end, replaced) in &hunks {
        let first = line_of(*start);
        let removed: Vec<&str> = original[*start..*end].lines().collect();
        ops.extend(old_lines[next..first].iter().map(|line| (' ', *line)));
        sequence_diff(&removed, &replaced.lines().collect::<Vec<_>>(), &mut ops);
        next = first + removed.len();
    }
    ops.extend(old_lines[next..].iter().map(|line| (' ', *line)));

    // An unchanged line is shown when it is at most DIFF_CONTEXT lines from a change.
    let mut near = vec![false; ops.len()];
    for order in [false, true] {
        let mut since = usize::MAX;
        for i in 0..ops.len() {
            let i = if order { ops.len() - 1 - i } else { i };
            since = if ops[i].0 == ' ' {
                since.saturating_add(1)
            } else {
                0
            };
            near[i] |= since <= DIFF_CONTEXT;
        }
    }
    let new_count = ops.iter().filter(|(mark, _)| *mark != '-').count();
    let width = old_lines.len().max(new_count).to_string().len();
    let (mut old, mut new) = (0, 0);
    let mut skipped = false;
    let mut out = String::new();
    for ((mark, text), near) in ops.into_iter().zip(near) {
        if !near {
            skipped = true;
        } else {
            if std::mem::take(&mut skipped) {
                out.push_str(&format!(" {:width$} ...\n", ""));
            }
            let number = if mark == '+' { new } else { old } + 1;
            out.push_str(&format!("{mark}{number:>width$} {text}\n"));
        }
        old += usize::from(mark != '+');
        new += usize::from(mark != '-');
    }
    if skipped && !out.is_empty() {
        out.push_str(&format!(" {:width$} ...\n", ""));
    }
    out
}

/// Above this many compared pairs, all old items are shown removed and all new items added, to
/// bound the memory of the comparison table.
const DIFF_CELLS: usize = 1 << 22;

/// Appends the items (lines, or the words of a line) that change `old` into `new` as ` `, `-`
/// and `+` operations, keeping their longest common subsequence and removals before additions.
pub fn sequence_diff<'a>(old: &[&'a str], new: &[&'a str], ops: &mut Vec<(char, &'a str)>) {
    let prefix = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let suffix = old[prefix..]
        .iter()
        .rev()
        .zip(new[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    ops.extend(old[..prefix].iter().map(|line| (' ', *line)));
    let (a, b) = (
        &old[prefix..old.len() - suffix],
        &new[prefix..new.len() - suffix],
    );
    let columns = b.len() + 1;
    if a.len().saturating_mul(b.len()) > DIFF_CELLS {
        ops.extend(a.iter().map(|line| ('-', *line)));
        ops.extend(b.iter().map(|line| ('+', *line)));
    } else {
        // common[i * columns + j] is the length of the longest common subsequence of a[i..], b[j..].
        let mut common = vec![0u32; (a.len() + 1) * columns];
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                common[i * columns + j] = match a[i] == b[j] {
                    true => common[(i + 1) * columns + j + 1] + 1,
                    false => common[(i + 1) * columns + j].max(common[i * columns + j + 1]),
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < a.len() || j < b.len() {
            if i < a.len() && j < b.len() && a[i] == b[j] {
                ops.push((' ', a[i]));
                (i, j) = (i + 1, j + 1);
            } else if j == b.len()
                || (i < a.len() && common[(i + 1) * columns + j] >= common[i * columns + j + 1])
            {
                ops.push(('-', a[i]));
                i += 1;
            } else {
                ops.push(('+', b[j]));
                j += 1;
            }
        }
    }
    ops.extend(old[old.len() - suffix..].iter().map(|line| (' ', *line)));
}

/// How long a bash call runs when it gives no `timeout`: long, but a command that hangs ends.
const BASH_TIMEOUT: Duration = Duration::from_secs(30 * 60);

/// The call's `timeout`, if positive, or `BASH_TIMEOUT`.
fn timeout(call: &Call) -> Option<Duration> {
    let seconds = call.arguments["timeout"]
        .as_f64()
        .filter(|&seconds| seconds > 0.0);
    Some(seconds.map_or(BASH_TIMEOUT, |seconds| {
        Duration::try_from_secs_f64(seconds).unwrap_or(Duration::MAX)
    }))
}

fn bash(
    root: &Path,
    call: &Call,
    hidden: Option<&Hidden>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&str),
) -> Result<Output, String> {
    let (process, program) = call.bash_process(root, None, hidden)?;
    let ran = run_process(process, program, false, timeout(call), cancel, progress);
    let ran = match hidden {
        Some(_) => {
            ran.map_err(|error| format!("{error}; it keeps this command to what the settings say"))
        }
        None => ran,
    };
    Ok(ran?.tool_output())
}

/// Whether commands run with the credential stores hidden when asked: not on Windows, which has
/// no sandbox in scramjet-rs yet, where they run as they are (user decision, 2026-11-09).
pub(super) const HIDES_COMMANDS: bool = cfg!(unix);

/// Pi's `ls`: the entries of a directory, sorted case-insensitively, directories with `/`.
fn ls(root: &Path, call: &Call) -> Result<String, String> {
    let path = resolve(root, call.arguments["path"].as_str().unwrap_or("."));
    let limit = call.arguments["limit"]
        .as_u64()
        .map_or(LS_LIMIT, |n| n as usize);
    let metadata =
        std::fs::metadata(&path).map_err(|_| format!("Path not found: {}", path.display()))?;
    if !metadata.is_dir() {
        return Err(format!("Not a directory: {}", path.display()));
    }
    let entries = std::fs::read_dir(&path).map_err(|e| format!("Cannot read directory: {e}"))?;
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    let mut listed = Vec::new();
    let mut limited = false;
    for name in names {
        if listed.len() == limit {
            limited = true;
            break;
        }
        // Entries that cannot be examined are left out, as Pi leaves them out.
        let Ok(metadata) = std::fs::metadata(path.join(&name)) else {
            continue;
        };
        listed.push(if metadata.is_dir() {
            format!("{name}/")
        } else {
            name
        });
    }
    if listed.is_empty() {
        return Ok("(empty directory)".into());
    }
    let limited = limited.then(|| {
        format!(
            "{limit} entries limit reached. Use limit={} for more",
            limit * 2
        )
    });
    Ok(with_notices(&listed, limited.into_iter().collect()))
}

/// The first `lines` within `MAX_BYTES`, then Pi's notices in brackets, the given ones first.
fn with_notices(lines: &[String], mut notices: Vec<String>) -> String {
    let mut output = String::new();
    for line in lines {
        if output.len() + line.len() + 1 > MAX_BYTES {
            notices.push(format!("{}KB limit reached", MAX_BYTES / 1024));
            break;
        }
        output.push_str(line);
        output.push('\n');
    }
    output.pop();
    if !notices.is_empty() {
        output += &format!("\n\n[{}]", notices.join(". "));
    }
    output
}

/// The process groups of the commands running, which `end_commands` kills.
static GROUPS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// A command started in a process group of its own, which `end_commands` kills until this is
/// dropped. Drop it once the command was waited for.
pub(super) struct Group(u32);

impl Group {
    /// `command` from `os::own_session` or `os::own_session_and_console`.
    pub(super) fn spawn(command: &mut Command) -> io::Result<(std::process::Child, Self)> {
        // Held while spawning, so that none starts once `end_commands` has run.
        let mut groups = GROUPS.lock().unwrap_or_else(PoisonError::into_inner);
        let child = crate::os::spawn_session(command)?;
        crate::os::hold_group(&child);
        let group = child.id();
        groups.push(group);
        Ok((child, Self(group)))
    }

    /// As `spawn`, for a process `start` starts in a process group of its own and returns
    /// with its id.
    pub(super) fn started<T>(
        start: impl FnOnce() -> io::Result<(T, u32)>,
    ) -> io::Result<(T, Self)> {
        let mut groups = GROUPS.lock().unwrap_or_else(PoisonError::into_inner);
        let (started, id) = start()?;
        groups.push(id);
        Ok((started, Self(id)))
    }

    pub(super) fn kill(&self) {
        crate::os::kill_group(self.0);
    }

    pub(super) fn terminate(&self) {
        crate::os::end_group(self.0);
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        let mut groups = GROUPS.lock().unwrap_or_else(PoisonError::into_inner);
        groups.retain(|&group| group != self.0);
        crate::os::release_group(self.0);
    }
}

/// Kills the commands running, as cancelling them does, and keeps any other from starting, for a
/// process about to exit.
pub(super) fn end_commands() {
    let mut groups = GROUPS.lock().unwrap_or_else(PoisonError::into_inner);
    groups.drain(..).for_each(crate::os::kill_group);
    std::mem::forget(groups);
}

/// A path `grep` or `find` found, as `rg` run in `root` shows it: from `root` when inside it, else
/// whole. Pi's tools show it from the directory searched, and a model then reads `agent/x.rs`
/// for `src/agent/x.rs`.
fn shown(root: &Path, found: &Path) -> String {
    match found.strip_prefix(root) {
        Ok(inside) if !inside.as_os_str().is_empty() => inside.display().to_string(),
        _ => found.display().to_string(),
    }
}

/// Pi's `grep`: the matches as `path:line: text`, context lines read from the file as
/// `path-line- text`, paths as `shown` gives them. With `hidden`, the stores are left out of the
/// search.
fn grep(
    root: &Path,
    call: &Call,
    hidden: Option<&Hidden>,
    cancel: &AtomicBool,
) -> Result<String, String> {
    let pattern = call.str("pattern")?;
    let path = resolve(root, call.arguments["path"].as_str().unwrap_or("."));
    if std::fs::metadata(&path).is_err() {
        return Err(format!("Path not found: {}", path.display()));
    }
    let context = call.arguments["context"].as_u64().unwrap_or(0) as usize;
    let limit = call.arguments["limit"]
        .as_u64()
        .map_or(GREP_LIMIT, |n| n.max(1) as usize);
    let options = search::Grep {
        pattern,
        ignore_case: call.arguments["ignoreCase"] == true,
        literal: call.arguments["literal"] == true,
        glob: call.arguments["glob"].as_str(),
        limit,
    };
    let (found, limited) = search::grep(root, &path, &options, hidden, cancel)?;
    if found.is_empty() {
        return Ok("No matches found".into());
    }
    let shown = |file: &Path| shown(root, file);
    let mut long = false;
    let mut cut = |text: &str| match text.char_indices().nth(GREP_LINE_CHARS) {
        Some((at, _)) => {
            long = true;
            format!("{}... [truncated]", &text[..at])
        }
        None => text.to_owned(),
    };
    // As in Pi, context comes from the file.
    let mut files: std::collections::HashMap<&Path, Vec<String>> = Default::default();
    let mut lines = Vec::new();
    for search::Matched { file, number, text } in &found {
        if context == 0 {
            let text = text.trim_end_matches(['\n', '\r']).replace('\r', "");
            lines.push(format!("{}:{number}: {}", shown(file), cut(&text)));
            continue;
        }
        let content = files.entry(file).or_insert_with(|| {
            contents(file, hidden).map_or_else(
                |_| Vec::new(),
                |bytes| {
                    String::from_utf8_lossy(&bytes)
                        .replace("\r\n", "\n")
                        .split(['\n', '\r'])
                        .map(str::to_owned)
                        .collect()
                },
            )
        });
        if content.is_empty() {
            lines.push(format!("{}:{number}: (unable to read file)", shown(file)));
            continue;
        }
        let start = number.saturating_sub(context).max(1);
        let end = (number + context).min(content.len()).max(*number);
        for current in start..=end {
            let text = cut(content.get(current - 1).map_or("", String::as_str));
            lines.push(match current == *number {
                true => format!("{}:{current}: {text}", shown(file)),
                false => format!("{}-{current}- {text}", shown(file)),
            });
        }
    }
    let mut notices = Vec::new();
    if limited {
        notices.push(format!(
            "{limit} matches limit reached. Use limit={} for more, or refine pattern",
            limit * 2
        ));
    }
    if long {
        notices.push(format!(
            "Some lines truncated to {GREP_LINE_CHARS} chars. Use read tool to see full lines"
        ));
    }
    Ok(with_notices(&lines, notices))
}

/// Pi's `find`: the paths matching a glob, as `shown` gives them; the stores left out with
/// `hidden`, as `grep`.
fn find(
    root: &Path,
    call: &Call,
    hidden: Option<&Hidden>,
    cancel: &AtomicBool,
) -> Result<String, String> {
    let pattern = call.str("pattern")?;
    let path = resolve(root, call.arguments["path"].as_str().unwrap_or("."));
    if std::fs::metadata(&path).is_err() {
        return Err(format!("Path not found: {}", path.display()));
    }
    let limit = call.arguments["limit"]
        .as_u64()
        .map_or(FIND_LIMIT, |n| n.max(1) as usize);
    let found = search::find(root, &path, pattern, limit, hidden, cancel)?;
    if found.is_empty() {
        return Ok("No files found matching pattern".into());
    }
    let limited = (found.len() >= limit).then(|| {
        format!(
            "{limit} results limit reached. Use limit={} for more, or refine pattern",
            limit * 2
        )
    });
    Ok(with_notices(&found, limited.into_iter().collect()))
}

/// Runs `command` with bash in `root` until it ends, `cancel` is set or, if given, `timeout` passes.
/// `progress` receives the end of its output as it grows.
pub(super) fn run_command(
    root: &Path,
    command: &str,
    timeout: Option<Duration>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&str),
) -> Result<Ran, String> {
    let mut process = Command::new(shell_program()?);
    bash_runs(&mut process, command);
    process.current_dir(root);
    run_process(process, "bash", false, timeout, cancel, progress)
}

/// The shell of the user's `!` commands on Windows, the settings' `defaultShell`; elsewhere bash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserShell {
    Bash,
    PowerShell,
    Cmd,
}

impl UserShell {
    pub const ALL: [UserShell; 3] = [UserShell::Bash, UserShell::PowerShell, UserShell::Cmd];

    /// The name the settings and the tools give it.
    pub fn name(self) -> &'static str {
        match self {
            UserShell::Bash => "bash",
            UserShell::PowerShell => "powershell",
            UserShell::Cmd => "cmd",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|shell| shell.name() == name)
    }

    /// The shell `!` commands run in: `chosen`, else bash when found, else PowerShell when found.
    pub fn used(chosen: Option<Self>) -> Self {
        chosen.unwrap_or(match found("bash") || !found("powershell") {
            true => UserShell::Bash,
            false => UserShell::PowerShell,
        })
    }
}

static USER_SHELL: RwLock<Option<UserShell>> = RwLock::new(None);

/// Sets the settings' `defaultShell` (`None`: not set).
pub fn set_user_shell(shell: Option<UserShell>) {
    *USER_SHELL.write().unwrap_or_else(|e| e.into_inner()) = shell;
}

/// Runs the user's `!` command in the shell `UserShell::used` gives (bash outside Windows),
/// without a time limit.
pub(super) fn run_user_command(
    root: &Path,
    command: &str,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&str),
) -> Result<Ran, String> {
    let chosen = USER_SHELL.read().unwrap_or_else(|e| e.into_inner());
    match UserShell::used(chosen.filter(|_| cfg!(windows))) {
        UserShell::Bash => run_command(root, command, None, cancel, progress),
        shell => run_windows_shell(root, shell.name(), command, false, None, cancel, progress),
    }
}

/// The settings' `shellPath` and `shellCommandPrefix`, as Scramjet's: the shell that runs the
/// agent's and the user's commands, and lines run before each. Process-wide, as the settings are.
static SHELL: RwLock<(Option<PathBuf>, Option<String>)> = RwLock::new((None, None));

/// Sets the shell commands run with (`None`: bash, as `os::bash` finds it) and the lines run
/// before each command (`None` or empty: none).
pub fn set_shell(path: Option<PathBuf>, prefix: Option<String>) {
    let prefix = prefix.filter(|prefix| !prefix.trim().is_empty());
    *SHELL.write().unwrap_or_else(|e| e.into_inner()) = (path, prefix);
}

/// The shell commands run with: `shellPath` if set, refused when it is not there, as Scramjet's.
pub(super) fn shell_program() -> Result<PathBuf, String> {
    let shell = SHELL.read().unwrap_or_else(|e| e.into_inner());
    match &shell.0 {
        Some(path) if path.is_file() => Ok(path.clone()),
        Some(path) => Err(format!(
            "the settings' shellPath {} is not a file",
            crate::os::tilde(path)
        )),
        None => crate::os::bash(),
    }
}

/// `command` after the settings' `shellCommandPrefix`, on a line of its own as in Scramjet.
fn prefixed(command: &str) -> String {
    let shell = SHELL.read().unwrap_or_else(|e| e.into_inner());
    match &shell.1 {
        Some(prefix) => format!("{prefix}\n{command}"),
        None => command.to_owned(),
    }
}

/// The variable that brings a command to bash, which unsets it before running it.
pub(super) const COMMAND_VARIABLE: &str = "SCRAMJET_RS_COMMAND";

/// Gives `process`, bash or a sandbox about to start it, `-c` and `command` in the environment
/// rather than in its arguments, so that no process's command line holds it: a `pkill -f` or
/// `pgrep -f` with a pattern from the command would otherwise find the shell running it. Its `$0`,
/// `scramjet-bash-PID-N`, tells each command's shells apart in `ps`, and lets `pkill -f`
/// find those it left running.
pub(super) fn bash_runs(process: &mut Command, command: &str) {
    static SHELLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let number = SHELLS.fetch_add(1, Ordering::Relaxed);
    process
        .arg("-c")
        .arg(format!(
            "eval \"unset {COMMAND_VARIABLE}; ${COMMAND_VARIABLE}\""
        ))
        .arg(format!("scramjet-bash-{}-{number}", std::process::id()))
        .env(COMMAND_VARIABLE, prefixed(command));
}

/// As `run_command`, `command` in PowerShell or cmd (`shell`), each with a console of its own set
/// to UTF-8, so that what they print reads as bash's does; `confined`: in the read-only sandbox.
fn run_windows_shell(
    root: &Path,
    shell: &str,
    command: &str,
    confined: bool,
    timeout: Option<Duration>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&str),
) -> Result<Ran, String> {
    let start = |program: PathBuf| -> Result<Command, String> {
        if !confined {
            return Ok(Command::new(program));
        }
        #[cfg(windows)]
        {
            let mut process = sandbox::low(root)?;
            process.arg(program);
            Ok(process)
        }
        #[cfg(not(windows))]
        Err("PowerShell and cmd run confined only on Windows".to_owned())
    };
    let mut process = match shell {
        "powershell" => {
            let program = crate::os::powershell().ok_or("no PowerShell was found")?;
            let mut process = start(program)?;
            (process.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"]))
                .arg(POWERSHELL_BOOTSTRAP)
                .env(COMMAND_VARIABLE, command);
            process
        }
        _ => {
            if command.contains(['\n', '\r']) {
                return Err(
                    "cmd runs one line: join its commands with &, && or ||, or write \
                            them to a batch file and run that"
                        .into(),
                );
            }
            let mut process = start(crate::os::cmd().ok_or("no cmd.exe was found")?)?;
            cmd_runs(&mut process, command);
            process
        }
    };
    process.current_dir(root);
    let program = match confined {
        true => sandbox::PROGRAM,
        false => shell,
    };
    run_process(process, program, true, timeout, cancel, progress)
}

/// What PowerShell runs: the command from `COMMAND_VARIABLE`, after settings that make what it
/// prints and writes UTF-8, as Claude Code's, and then its exit code as Claude Code finds it.
/// Without double quotes, which Windows' quoting of arguments would change.
pub(super) const POWERSHELL_BOOTSTRAP: &str = "$scramjetRsCommand = $env:SCRAMJET_RS_COMMAND; \
Remove-Item Env:SCRAMJET_RS_COMMAND; $ProgressPreference = 'SilentlyContinue'; \
try { $PSDefaultParameterValues['Out-File:Encoding'] = 'utf8' } catch {}; \
if ($ExecutionContext.SessionState.LanguageMode -eq 'FullLanguage') { \
try { $OutputEncoding = [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false) } catch {}; \
if ($null -ne $PSStyle) { try { $PSStyle.OutputRendering = 'PlainText' } catch {} } }; \
try { $scramjetRsCommand = [scriptblock]::Create($scramjetRsCommand + [char]10 + \
'; $scramjetRsExit = if ($null -ne $LASTEXITCODE) { $LASTEXITCODE } elseif ($?) { 0 } else { 1 }; \
exit $scramjetRsExit') } \
catch { [Console]::Error.WriteLine($_.Exception.InnerException.Message); exit 1 }; \
. $scramjetRsCommand";

/// Gives cmd `command` as typed at its prompt, in UTF-8 (`chcp 65001`) in its own console. cmd
/// reads the code page as a line starts, so a second cmd started after `chcp` runs the command,
/// from `COMMAND_VARIABLE` through delayed expansion, which the first neither expands further nor
/// parses, so that the second parses it as its own command line: its `%VARIABLES%` expand.
fn cmd_runs(process: &mut Command, command: &str) {
    let line = format!("/d /v:on /s /c \"chcp 65001 >nul & cmd /d /s /c !{COMMAND_VARIABLE}!\"");
    #[cfg(windows)]
    std::os::windows::process::CommandExt::raw_arg(process, line);
    #[cfg(not(windows))]
    process.arg(line);
    let unset = format!("set \"{COMMAND_VARIABLE}=\" & ");
    process.env(COMMAND_VARIABLE, format!("\"{unset}{command}\""));
}

/// As `run_command`, inside the read-only sandbox, on the network if `network` says so.
pub(super) fn run_sandboxed(
    root: &Path,
    command: &str,
    hidden: &Hidden,
    network: bool,
    timeout: Option<Duration>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&str),
) -> Result<Ran, String> {
    let process = sandbox::command(root, command, hidden, network)?;
    run_process(process, sandbox::PROGRAM, false, timeout, cancel, progress)
}

/// Runs `process` until it ends, `cancel` is set or, if given, `timeout` passes, in a session of
/// its own; `own_console`: with a console of its own too (`os::own_session_and_console`).
fn run_process(
    process: Command,
    program: &str,
    own_console: bool,
    timeout: Option<Duration>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&str),
) -> Result<Ran, String> {
    let shell = (process.get_args().last())
        .map_or_else(String::new, |last| last.to_string_lossy().into_owned());
    let (mut reader, writer) = std::io::pipe().map_err(|e| e.to_string())?;
    let (mut child, group) = {
        let mut process = match own_console {
            true => crate::os::own_session_and_console(process),
            false => crate::os::own_session(process),
        }
        .map_err(|e| format!("cannot start {program}: {e}"))?;
        process
            .stdin(Stdio::null())
            .stdout(writer.try_clone().map_err(|e| e.to_string())?)
            .stderr(writer);
        let spawned = Group::spawn(&mut process);
        // It holds the pipe's write ends, which must close for the output to end.
        drop(process);
        spawned.map_err(|e| format!("cannot start {program}: {e}"))?
    };
    let output = Arc::new(Mutex::new(Vec::new()));
    let total = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let saved = Arc::new(Mutex::new(None::<Saved>));
    let collector = {
        let (output, total, saved) = (output.clone(), total.clone(), saved.clone());
        std::thread::spawn(move || {
            let mut buffer = [0u8; 8192];
            let mut lines = 0;
            let mut tried = false;
            while let Ok(n) = reader.read(&mut buffer) {
                if n == 0 {
                    break;
                }
                let seen = total.fetch_add(n, Ordering::Relaxed) + n;
                lines += buffer[..n].iter().filter(|byte| **byte == b'\n').count();
                let mut output = output.lock().unwrap();
                output.extend_from_slice(&buffer[..n]);
                let mut saved = saved.lock().unwrap();
                match saved.as_mut() {
                    Some(saved) => saved.write(&buffer[..n]),
                    None if !tried && (seen > MAX_BYTES || lines > MAX_LINES) => {
                        // Until now everything read is still in `output`.
                        *saved = Saved::create(&output);
                        tried = true;
                    }
                    None => {}
                }
                drop(saved);
                if output.len() > CAPTURE_BYTES {
                    let excess = output.len() - CAPTURE_BYTES / 2;
                    output.drain(..excess);
                }
            }
        })
    };
    let started = Instant::now();
    let mut stopped = None;
    let mut running = Vec::new();
    let mut reported = (0, started);
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        let seen = total.load(Ordering::Relaxed);
        if seen != reported.0 && reported.1.elapsed() >= OUTPUT_UPDATE {
            reported = (seen, Instant::now());
            let tail = output_tail(&output.lock().unwrap());
            progress(&tail);
        }
        if cancel.load(Ordering::Relaxed) {
            stopped = Some("cancelled by the user");
        } else if timeout.is_some_and(|timeout| started.elapsed() > timeout) {
            stopped = Some("timed out");
        }
        if stopped == Some("timed out") {
            running = still_running(group.0, &shell);
        }
        if stopped.is_some() {
            group.kill();
            break child.wait().map_err(|e| e.to_string())?;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    // Background processes may keep the pipe open; don't wait for them indefinitely.
    let deadline = Instant::now() + Duration::from_secs(2);
    while !collector.is_finished() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    let left = stopped.is_none().then(|| left_running(group.0)).flatten();
    let bytes = output.lock().unwrap().clone();
    let (mut text, truncated) = tail(&String::from_utf8_lossy(&bytes));
    let saved = saved.lock().unwrap().take();
    if truncated || total.load(Ordering::Relaxed) > bytes.len() {
        let whole = saved.map_or_else(String::new, |saved| {
            saved.said(total.load(Ordering::Relaxed))
        });
        text = format!(
            "[Output truncated to the last {} lines/{}KB of {} bytes{whole}]\n{text}",
            MAX_LINES,
            MAX_BYTES / 1024,
            total.load(Ordering::Relaxed)
        );
    } else if let Some(saved) = saved {
        let _ = std::fs::remove_file(&saved.path);
    }
    Ok(Ran {
        output: text,
        stopped,
        status,
        elapsed: started.elapsed(),
        left,
        running,
    })
}

const LISTED: usize = 20;

/// Shortens a listed command line to 200 characters.
#[cfg(unix)]
fn command_line(args: &str) -> String {
    let args = args.trim();
    match args.char_indices().nth(200) {
        Some((at, _)) => format!("{}…", &args[..at]),
        None => args.to_owned(),
    }
}

/// The command lines of what the process `leader` started that still run, itself included,
/// parents first, then what else runs in its process group (orphans adopted by init); those ending
/// with `shell`, the last argument the leader was started with (bash's `scramjet-bash-…` name,
/// which its forks and the sandbox around it share), and a fork with its parent's command line
/// are left out.
#[cfg(unix)]
fn still_running(leader: u32, shell: &str) -> Vec<String> {
    let listed = Command::new("ps")
        .args([
            "-ww", "-A", "-o", "pid=", "-o", "ppid=", "-o", "pgid=", "-o", "args=",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|listed| String::from_utf8_lossy(&listed.stdout).into_owned())
        .unwrap_or_default();
    let processes: Vec<(u32, u32, u32, &str)> = listed
        .lines()
        .filter_map(|line| {
            let (pid, rest) = line.trim_start().split_once(char::is_whitespace)?;
            let (ppid, rest) = rest.trim_start().split_once(char::is_whitespace)?;
            let (pgid, args) = rest.trim_start().split_once(char::is_whitespace)?;
            let pgid = pgid.parse().ok()?;
            Some((pid.parse().ok()?, ppid.parse().ok()?, pgid, args.trim()))
        })
        .collect();
    let args_of = |pid: u32| processes.iter().find(|p| p.0 == pid).map(|p| p.3);
    let the_shell = |args: &str| !shell.is_empty() && args.ends_with(shell);
    let mut running = Vec::new();
    let mut seen = Vec::new();
    let mut next = vec![(leader, None)];
    while let Some((pid, parent_args)) = next.pop() {
        let Some(args) = args_of(pid) else {
            continue;
        };
        seen.push(pid);
        if !the_shell(args) && Some(args) != parent_args {
            running.push(command_line(args));
        }
        let children = processes.iter().filter(|p| p.1 == pid);
        next.extend(children.rev().map(|p| (p.0, Some(args))));
    }
    let orphans = (processes.iter()).filter(|p| p.2 == leader && !seen.contains(&p.0));
    running.extend(
        orphans
            .filter(|p| !the_shell(p.3))
            .map(|p| command_line(p.3)),
    );
    running
}

/// The programs still running in the job of the command that led it.
#[cfg(windows)]
fn still_running(group: u32, _shell: &str) -> Vec<String> {
    crate::os::group_left(group)
        .unwrap_or_default()
        .into_iter()
        .map(|(_, program)| program)
        .collect()
}

/// What still runs in process group `group` after the command that led it ended: the group, and
/// each process's id and command line.
#[cfg(unix)]
fn left_running(group: u32) -> Option<String> {
    let pid = rustix::process::Pid::from_raw(i32::try_from(group).ok()?)?;
    if rustix::process::test_kill_process_group(pid) == Err(rustix::io::Errno::SRCH) {
        return None;
    }
    let listed = Command::new("ps")
        .args(["-A", "-o", "pid=", "-o", "pgid=", "-o", "args="])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|listed| String::from_utf8_lossy(&listed.stdout).into_owned())
        .unwrap_or_default();
    let group_text = group.to_string();
    let processes: Vec<String> = listed
        .lines()
        .filter_map(|line| {
            let (pid, rest) = line.trim_start().split_once(char::is_whitespace)?;
            let (pgid, args) = rest.trim_start().split_once(char::is_whitespace)?;
            (pgid == group_text).then(|| format!("{pid} {}", command_line(args)))
        })
        .collect();
    let mut text = format!(
        "Processes it started still run in its process group {group}; \
         `kill -- -{group}` stops them all"
    );
    if !processes.is_empty() {
        text += ":";
    }
    for process in processes.iter().take(LISTED) {
        text += &format!("\n{process}");
    }
    if processes.len() > LISTED {
        text += &format!("\n… and {} more", processes.len() - LISTED);
    }
    Some(text)
}

/// What still runs in the job of the command that led it after it ended: each process's id and
/// program.
#[cfg(windows)]
fn left_running(group: u32) -> Option<String> {
    let processes = crate::os::group_left(group).filter(|left| !left.is_empty())?;
    let mut text = "Processes it started still run; `taskkill /F /PID PID` stops one \
                    (`taskkill //F //PID PID` in Git Bash):"
        .to_owned();
    for (pid, program) in processes.iter().take(LISTED) {
        text += &format!("\n{pid} {program}");
    }
    if processes.len() > LISTED {
        text += &format!("\n… and {} more", processes.len() - LISTED);
    }
    Some(text)
}

/// A command that has ended: the end of its output, with a note when earlier output was left out,
/// and how it ended.
/// The file a command's output is saved to once it is too long to show whole.
struct Saved {
    path: PathBuf,
    file: std::fs::File,
    written: u64,
    /// Whether a write failed, leaving the file short.
    short: bool,
}

impl Saved {
    /// A new file in the temporary directory holding `start`; none when it cannot be written.
    fn create(start: &[u8]) -> Option<Self> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("scramjet-output-{}-{number}.log", std::process::id());
        let path = std::env::temp_dir().join(name);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let file = options.open(&path).ok()?;
        let mut saved = Self {
            path,
            file,
            written: 0,
            short: false,
        };
        saved.write(start);
        if saved.short {
            let _ = std::fs::remove_file(&saved.path);
            return None;
        }
        Some(saved)
    }

    fn write(&mut self, bytes: &[u8]) {
        let room = SAVED_BYTES.saturating_sub(self.written) as usize;
        let bytes = &bytes[..bytes.len().min(room)];
        if self.short || bytes.is_empty() {
            return;
        }
        match std::io::Write::write_all(&mut self.file, bytes) {
            Ok(()) => self.written += bytes.len() as u64,
            Err(_) => self.short = true,
        }
    }

    /// What the truncation note says of the file, of a command that wrote `total` bytes.
    fn said(&self, total: usize) -> String {
        let path = self.path.display();
        match self.written < total as u64 {
            true => format!("; its first {} bytes are in {path}", self.written),
            false => format!("; all of it is in {path}"),
        }
    }
}

/// What a command that printed nothing gives the model.
pub(super) const NO_OUTPUT: &str = "(no output)";

pub(super) struct Ran {
    output: String,
    /// Why it was stopped before it ended: `cancelled by the user` or `timed out`.
    stopped: Option<&'static str>,
    status: ExitStatus,
    elapsed: Duration,
    /// What it started that still runs after it ended (`left_running`).
    left: Option<String>,
    /// What still ran when it timed out (`still_running`).
    running: Vec<String>,
}

impl Ran {
    /// As in Scramjet, a command that succeeds returns just its output; any other ending is a
    /// failure with its reason after the output.
    pub fn tool_output(&self) -> Output {
        let ending = match (self.stopped, self.status.code()) {
            (Some(reason), _) => {
                let mut ending = format!("Command {reason} after {}s", self.elapsed.as_secs());
                if !self.running.is_empty() {
                    ending += "; these still ran and were stopped:";
                }
                for program in self.running.iter().take(LISTED) {
                    ending += &format!("\n{program}");
                }
                if self.running.len() > LISTED {
                    ending += &format!("\n… and {} more", self.running.len() - LISTED);
                }
                ending
            }
            (None, Some(0)) => {
                let mut text = if self.output.is_empty() {
                    NO_OUTPUT.into()
                } else {
                    self.output.clone()
                };
                if let Some(left) = &self.left {
                    text = format!("{}\n\n{left}", text.trim_end_matches('\n'));
                }
                return Output {
                    text,
                    detail: None,
                    failed: false,
                    images: Vec::new(),
                };
            }
            (None, Some(code)) => format!("Command exited with code {code}"),
            (None, None) => format!("Command terminated ({})", self.status),
        };
        let mut text = match self.output.trim_end_matches('\n') {
            "" => ending,
            output => format!("{output}\n\n{ending}"),
        };
        if let Some(left) = &self.left {
            text = format!("{text}\n\n{left}");
        }
        Output {
            text,
            detail: None,
            failed: true,
            images: Vec::new(),
        }
    }

    /// As Scramjet's text for a `!` command: what it ran, its output without escape sequences,
    /// and how it ended.
    pub fn message(&self, command: &str) -> String {
        let mut text = format!("Ran `{command}`\n");
        let output: Vec<String> = self.output.split('\n').map(terminal_line).collect();
        match output.join("\n").trim_end_matches('\n') {
            "" => text += NO_OUTPUT,
            output => text += &format!("```\n{output}\n```"),
        }
        if self.stopped.is_some() {
            text += "\n\n(command cancelled)";
        } else if let Some(code) = self.status.code().filter(|code| *code != 0) {
            text += &format!("\n\nCommand exited with code {code}");
        }
        if let Some(left) = &self.left {
            text += &format!("\n\n{left}");
        }
        text
    }
}

/// A line of output as a terminal shows it: only the text after its last carriage return, without
/// escape sequences or control characters other than tabs.
pub fn terminal_line(line: &str) -> String {
    let line = line
        .split('\r')
        .rfind(|part| !part.is_empty())
        .unwrap_or("");
    let mut text = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\t' => text.push(c),
            '\x1b' => match chars.next() {
                Some('[') => {
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    while let Some(c) = chars.next() {
                        if c == '\x07' || (c == '\x1b' && chars.next().is_some()) {
                            break;
                        }
                    }
                }
                // Intermediate bytes, then one final byte, such as `ESC ( B` from `tput sgr0`.
                Some(' '..='/') => {
                    for c in chars.by_ref() {
                        if !(' '..='/').contains(&c) {
                            break;
                        }
                    }
                }
                _ => {}
            },
            c if c.is_control() => {}
            c => text.push(c),
        }
    }
    text
}

/// The end of a running command's output, from the start of a line where it is cut.
fn output_tail(bytes: &[u8]) -> String {
    let start = bytes.len().saturating_sub(OUTPUT_TAIL_BYTES);
    let text = String::from_utf8_lossy(&bytes[start..]);
    match text.split_once('\n') {
        Some((_, rest)) if start > 0 => rest.to_owned(),
        _ => text.into_owned(),
    }
}

/// Keeps the last `MAX_LINES` lines, then at most the last `MAX_BYTES` bytes.
fn tail(text: &str) -> (String, bool) {
    let body = text.strip_suffix('\n').unwrap_or(text);
    let mut start = body
        .rmatch_indices('\n')
        .nth(MAX_LINES - 1)
        .map_or(0, |(index, _)| index + 1)
        .max(text.len().saturating_sub(MAX_BYTES));
    while !text.is_char_boundary(start) {
        start += 1;
    }
    (text[start..].to_owned(), start > 0)
}

#[cfg(test)]
mod tests;
