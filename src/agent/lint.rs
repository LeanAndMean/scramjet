//! `scramjet lint`: what the harness would say about a command set when loading it, as
//! errors for files it skips and warnings for what it ignores, then the shape Scramjet's
//! `scramjet-command-lint` asks of each command: an early `## Goals` list, and its arguments in
//! one context block. The set's skills are checked as they load.

use super::commands::{Commands, Set, Sets};
use super::{Problem, ProblemFile, Skills, subagent};
use regex::Regex;
use std::path::PathBuf;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    pub fn name(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub severity: Severity,
    pub path: PathBuf,
    /// 1-based, when one line is at fault.
    pub line: Option<usize>,
    pub message: String,
}

mod checks;

/// The lint of `set`, and the command, agent and skill files it read. `mcp_servers` are the
/// names of the MCP servers the user's settings list, whose tools a set may name.
pub fn lint(set: &Set, mcp_servers: &[String]) -> (Vec<Diagnostic>, Vec<PathBuf>) {
    let sets = Sets::only(set.clone());
    let commands = Commands::discover(&sets);
    let mut problems = commands.warnings().to_vec();
    subagent::registered(&sets, &mut problems);
    let skills = Skills::of_set(&set.directory);
    problems.extend_from_slice(skills.warnings());
    let mut diagnostics: Vec<Diagnostic> = problems
        .into_iter()
        .map(|problem| loaded(problem, set))
        .collect();
    diagnostics.extend(checks::manifest(set));
    let mut files = markdown_files(&set.directory.join("commands"));
    let agents = markdown_files(&set.directory.join("agents"));
    diagnostics.extend(checks::file_names(&files));
    diagnostics.extend(checks::file_names(&agents));
    for path in &files {
        let Ok(content) = std::fs::read_to_string(path) else {
            continue;
        };
        let lines = visible_lines(&content);
        let mut found = goals(&lines);
        let command = commands.list().iter().find(|command| &command.path == path);
        if let Some(command) = command {
            found.extend(framing(
                &lines,
                command.helper,
                command.argument_hint.is_some(),
            ));
        }
        diagnostics.extend(found.into_iter().map(|(code, line, message)| Diagnostic {
            code,
            severity: Severity::Warning,
            path: path.clone(),
            line,
            message,
        }));
        let tools = checks::tool_names(path, &content, &["allowed-tools"], mcp_servers);
        diagnostics.extend(tools);
        diagnostics.extend(checks::statuses(path, &lines));
        diagnostics.extend(checks::old_tool_names(path, &lines));
        diagnostics.extend(checks::old_helper_key(path, &content));
        diagnostics.extend(checks::references(set, &commands, path, &content, &lines));
    }
    for path in &agents {
        let Ok(content) = std::fs::read_to_string(path) else {
            continue;
        };
        let keys = ["tools", "disallowedTools"];
        diagnostics.extend(checks::tool_names(path, &content, &keys, mcp_servers));
    }
    diagnostics.extend(checks::edges(set, &commands));
    files.extend(agents);
    files.extend(skills.list().iter().map(|skill| skill.path.clone()));
    (diagnostics, files)
}

/// The `.md` files in `directory`, by name.
fn markdown_files(directory: &std::path::Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = (std::fs::read_dir(directory).into_iter().flatten())
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|e| e == "md"))
        .collect();
    files.sort();
    files
}

/// A loading problem: an error when the harness skips what it names, else a warning. The
/// message loses the file's path and name the diagnostic already shows; one about
/// `autonomy-defaults.yaml` points at the line of the edge or command it names.
fn loaded(problem: Problem, set: &Set) -> Diagnostic {
    let skipped = problem.text.starts_with("skipping ") || problem.text.starts_with("could not ");
    let path = match problem.file {
        Some(ProblemFile::Path(path)) => path,
        _ => set.directory.clone(),
    };
    let (shown, file) = (
        path.display().to_string(),
        path.file_name().unwrap_or_default().to_string_lossy(),
    );
    let mut message = problem.text;
    for repeated in [
        format!(" {shown}: {shown}: "),
        format!(" {shown}: {file}: "),
    ] {
        message = message.replacen(&repeated, ": ", 1);
    }
    for prefix in [
        format!("skill {shown}: "),
        format!("{shown}: "),
        format!("{file}: "),
    ] {
        if let Some(rest) = message.strip_prefix(&prefix) {
            message = rest.to_owned();
        }
    }
    let line = match file == "autonomy-defaults.yaml" {
        true => (std::fs::read_to_string(&path).ok())
            .and_then(|text| checks::notice_line(&text, &message)),
        false => None,
    };
    Diagnostic {
        code: if skipped {
            "runtime-unrecognized"
        } else {
            "runtime-notice"
        },
        severity: if skipped {
            Severity::Error
        } else {
            Severity::Warning
        },
        path,
        line,
        message,
    }
}

/// The file's lines outside its frontmatter and fenced code, with their numbers.
fn visible_lines(content: &str) -> Vec<(usize, &str)> {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let lines: Vec<&str> = content.lines().collect();
    let mut start = 0;
    if lines.first() == Some(&"---")
        && let Some(end) = lines.iter().skip(1).position(|line| *line == "---")
    {
        start = end + 2;
    }
    let mut visible = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    for (index, &text) in lines.iter().enumerate().skip(start) {
        let indent = text.len() - text.trim_start_matches(' ').len();
        let rest = &text[indent..];
        let run = |marker: char| rest.chars().take_while(|c| *c == marker).count();
        if let Some((marker, length)) = fence {
            let closes = indent <= 3
                && run(marker) >= length
                && rest.trim_start_matches(marker).trim().is_empty();
            if closes {
                fence = None;
            }
            continue;
        }
        let opening = rest.chars().next().filter(|c| *c == '`' || *c == '~');
        if let Some(marker) = opening
            && indent <= 3
            && run(marker) >= 3
        {
            fence = Some((marker, run(marker)));
            continue;
        }
        visible.push((index + 1, text));
    }
    visible
}

static GOALS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^ {0,3}##[ \t]+Goals(?:[ \t]+#+)?[ \t]*$").unwrap());
static HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^ {0,3}#{1,2}(?:[ \t]+|$)").unwrap());
static LIST_ITEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^ {0,3}(?:[-+*]|\d+[.)])[ \t]+").unwrap());
static SUBSTITUTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\$(?:ARGUMENTS|@|\d+|\{@:\d+(?::\d+)?\})").unwrap());
static CONTEXT_TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"</?(?:user|caller)-context>").unwrap());
static PROCEDURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^ {0,3}##[ \t]+(?:Steps?|Actions?|Process|Procedure|Workflow|Method|Implementation|Verification|Review|Summary)\b",
    )
    .unwrap()
});

type Found = (&'static str, Option<usize>, String);

fn goals(lines: &[(usize, &str)]) -> Vec<Found> {
    let headings: Vec<usize> = (lines.iter())
        .filter(|(_, text)| GOALS.is_match(text))
        .map(|(line, _)| *line)
        .collect();
    let Some(_) = headings.first() else {
        let text = "Add an early \"## Goals\" section describing durable outcomes.";
        return vec![("goals-missing", None, text.to_owned())];
    };
    let mut found = Vec::new();
    for &duplicate in &headings[1..] {
        let text = "Keep exactly one \"## Goals\" section.".to_owned();
        found.push(("goals-duplicate", Some(duplicate), text));
    }
    for &heading in &headings {
        let end = (lines.iter())
            .find(|(line, text)| *line > heading && HEADING.is_match(text))
            .map_or(usize::MAX, |(line, _)| *line);
        let section: Vec<&(usize, &str)> = (lines.iter())
            .filter(|(line, _)| *line > heading && *line < end)
            .collect();
        let content: Vec<_> = (section.iter())
            .filter(|(_, text)| !text.trim().is_empty())
            .collect();
        if content.is_empty() {
            let text = "Add durable outcomes beneath \"## Goals\".".to_owned();
            found.push(("goals-empty", Some(heading), text));
        }
        if (lines.iter()).any(|(line, text)| *line < heading && PROCEDURE.is_match(text)) {
            let text = "Move \"## Goals\" before procedural sections.".to_owned();
            found.push(("goals-order", Some(heading), text));
        }
        if !content.is_empty() && !content.iter().any(|(_, text)| LIST_ITEM.is_match(text)) {
            let text = "Express Goals as Markdown list items.".to_owned();
            found.push(("goals-list", Some(heading), text));
        }
        let context = (section.iter())
            .find(|(_, text)| SUBSTITUTION.is_match(text) || CONTEXT_TAG.is_match(text));
        if let Some((line, _)) = context {
            let text = "Keep argument substitution and user/caller context outside Goals.";
            found.push(("goals-context", Some(*line), text.to_owned()));
        }
    }
    found
}

/// Whether the arguments are substituted once, inside the one context block a top-level
/// (`<user-context>`) or helper (`<caller-context>`) command frames them in.
fn framing(lines: &[(usize, &str)], helper: bool, takes_arguments: bool) -> Option<Found> {
    let text = (lines.iter())
        .map(|(_, text)| *text)
        .collect::<Vec<_>>()
        .join("\n");
    let (expected, unexpected) = match helper {
        true => ("caller-context", "user-context"),
        false => ("user-context", "caller-context"),
    };
    let (open, close) = (format!("<{expected}>"), format!("</{expected}>"));
    let stray =
        text.contains(&format!("<{unexpected}>")) || text.contains(&format!("</{unexpected}>"));
    let substitutions: Vec<usize> = SUBSTITUTION.find_iter(&text).map(|m| m.start()).collect();
    if !takes_arguments
        && substitutions.is_empty()
        && !text.contains(&open)
        && !text.contains(&close)
        && !stray
    {
        return None;
    }
    let inside = match (text.find(&open), substitutions.as_slice()) {
        (Some(start), [at]) => {
            let body = start + open.len();
            text[body..]
                .find(&close)
                .is_some_and(|end| *at >= body && *at < body + end)
        }
        _ => false,
    };
    if text.matches(&open).count() == 1 && text.matches(&close).count() == 1 && !stray && inside {
        return None;
    }
    let line = (lines.iter())
        .find(|(_, text)| text.contains("-context>") || SUBSTITUTION.is_match(text))
        .map(|(line, _)| *line);
    let kind = match helper {
        true => "helper (user-invocable: false)",
        false => "top-level",
    };
    let message = format!(
        "Use exactly one argument substitution inside one <{expected}> block for this {kind} \
command."
    );
    Some(("context-framing", line, message))
}

#[cfg(test)]
mod tests;
