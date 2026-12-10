//! Scramjet's publication tools (`forge-publication.ts`): `create_issue`, `create_pr`,
//! `add_issue_comment` and `add_pr_comment` write to the project's GitHub repository, or one a
//! URL names. The user approves the exact payload first, unless the user's setting (or the set's
//! default) for the running command approves it for the project's own repository. A publication is reported
//! done only once read back, and one that may have happened is reported so, never retried.

use super::{
    AgentUi, ToolDetail,
    autonomy::{self, Publication},
    commands::Commands,
    forge::{self, Exec, Posted, Repository, Request},
    tools::Output,
};
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

pub const TOOLS: [&str; 4] = [
    "create_issue",
    "create_pr",
    "add_issue_comment",
    "add_pr_comment",
];

/// How the instructions describe each tool, after its name.
pub(super) fn snippet(name: &str) -> String {
    format!(
        "{name}: explain the decision context and consequences concisely, then supply the \
complete final content only in this tool call. Do not repeat the full payload in prose. \
Publication follows user policy and always requires exact verification; never retry an \
ambiguous result automatically."
    )
}

pub(super) fn definitions() -> Vec<Value> {
    let rules = "A canonical HTTPS repository URL works without a local origin; omission \
requires origin. Different or unknown current identity requires interactive approval; matching \
origin retains current-repository policy.";
    let string = json!({"type":"string"});
    let line = json!({"type":"string","minLength":1});
    let number = json!({"type":"integer","minimum":1});
    let tool = |name: &str, what: &str, properties: Value, required: &[&str]| {
        json!({"type":"function","name":name,"strict":false,
            "description":format!("{what} in a GitHub repository. {rules}"),
            "parameters":{"type":"object","properties":properties,"required":required}})
    };
    vec![
        tool(
            "create_issue",
            "Create an issue",
            json!({"title":line,"body":string,"repository":string}),
            &["title", "body"],
        ),
        tool(
            "create_pr",
            "Create a pull request from branches",
            json!({"title":line,"body":string,"head":line,"base":line,
                "draft":{"type":"boolean"},"repository":string}),
            &["title", "body", "head", "base", "draft"],
        ),
        tool(
            "add_issue_comment",
            "Add a comment to an issue",
            json!({"number":number,"body":string,"repository":string}),
            &["number", "body"],
        ),
        tool(
            "add_pr_comment",
            "Add a comment to a pull request",
            json!({"number":number,"body":string,"repository":string}),
            &["number", "body"],
        ),
    ]
}

/// The call line's text, as Scramjet's: the title, a pull request's branches, a comment's target.
pub(super) fn summary(name: &str, arguments: &Value) -> String {
    let text = |key: &str| arguments[key].as_str().unwrap_or_default();
    match name {
        "create_issue" => text("title").to_owned(),
        "create_pr" => {
            let draft = if arguments["draft"] == true {
                ", draft"
            } else {
                ""
            };
            format!(
                "{} ({} → {}{draft})",
                text("title"),
                text("head"),
                text("base")
            )
        }
        _ => format!("#{}", arguments["number"]),
    }
}

/// What a session's publications go by: its commands with their defaults, the one running, the
/// project's root and Scramjet's global `autonomy.yaml`.
pub(super) struct Policy<'a> {
    pub commands: &'a Commands,
    pub active: Option<&'a str>,
    pub root: &'a Path,
    pub autonomy: Option<&'a Path>,
}

impl Policy<'_> {
    /// Whether a publication with `tool` to the project's repository runs without asking: only
    /// for a top-level command, whatever its `allowed-tools` say, by the user's setting for it or
    /// its set (the project's file first), else its set's default. A file that cannot be used
    /// asks.
    fn approves(&self, tool: &str) -> bool {
        let Some(command) = self.active.and_then(|name| self.commands.get(name)) else {
            return false;
        };
        if command.helper {
            return false;
        }
        let setting =
            match autonomy::publication_setting(self.autonomy, self.root, &command.name, tool) {
                Ok(setting) => setting,
                Err(_) => return false,
            };
        let setting = setting.or_else(|| self.commands.publication_default(&command.name, tool));
        setting == Some(Publication::Auto)
    }
}

/// A call's request and the repository URL it names, if any.
struct Proposal {
    tool: &'static str,
    request: Request,
    repository: Option<String>,
}

impl Proposal {
    /// What the call asks for, or what is wrong with its arguments as Pi's validation says it.
    fn parse(name: &str, arguments: &Value) -> Result<Self, String> {
        let tool = TOOLS
            .into_iter()
            .find(|tool| *tool == name)
            .unwrap_or(TOOLS[0]);
        let mut errors = Vec::new();
        let text = |key: &str, required: bool, line: bool, errors: &mut Vec<String>| {
            let error = match arguments.get(key) {
                None if required => "must have required property",
                None => return String::new(),
                Some(Value::String(text)) if line && text.is_empty() => {
                    "must NOT have fewer than 1 characters"
                }
                Some(Value::String(text)) => return text.clone(),
                Some(_) => "must be string",
            };
            errors.push(format!("  - {key}: {error}"));
            String::new()
        };
        let request = match tool {
            "create_issue" => Request::Issue {
                title: text("title", true, true, &mut errors),
                body: text("body", true, false, &mut errors),
            },
            "create_pr" => Request::Pull {
                title: text("title", true, true, &mut errors),
                body: text("body", true, false, &mut errors),
                head: text("head", true, true, &mut errors),
                base: text("base", true, true, &mut errors),
                draft: match arguments.get("draft") {
                    Some(Value::Bool(draft)) => *draft,
                    found => {
                        let error = match found {
                            None => "must have required property",
                            Some(_) => "must be boolean",
                        };
                        errors.push(format!("  - draft: {error}"));
                        false
                    }
                },
            },
            _ => {
                let number = match arguments.get("number") {
                    Some(number) if number.as_u64().is_some_and(|n| n >= 1) => number.as_u64(),
                    Some(number) if number.as_i64().is_some() => {
                        errors.push("  - number: must be >= 1".into());
                        None
                    }
                    found => {
                        let error = match found {
                            None => "must have required property",
                            Some(_) => "must be integer",
                        };
                        errors.push(format!("  - number: {error}"));
                        None
                    }
                };
                Request::Comment {
                    number: number.unwrap_or_default(),
                    pull: tool == "add_pr_comment",
                    body: text("body", true, false, &mut errors),
                }
            }
        };
        let repository = arguments
            .get("repository")
            .map(|_| text("repository", false, false, &mut errors));
        if !errors.is_empty() {
            let received = serde_json::to_string_pretty(arguments).unwrap_or_default();
            return Err(format!(
                "Validation failed for tool \"{tool}\":\n{}\n\nReceived arguments:\n{received}",
                errors.join("\n")
            ));
        }
        Ok(Self {
            tool,
            request,
            repository,
        })
    }

    fn title(&self) -> Option<&str> {
        match &self.request {
            Request::Issue { title, .. } | Request::Pull { title, .. } => Some(title),
            Request::Comment { .. } => None,
        }
    }

    /// What publishing it does, as Scramjet says it.
    fn consequence(&self) -> String {
        match &self.request {
            Request::Issue { .. } => "publish a new issue".into(),
            Request::Pull { .. } => "publish a new pull request".into(),
            Request::Comment { number, pull, .. } => {
                let parent = if *pull { "pull request" } else { "issue" };
                format!("publish a comment on {parent} #{number}")
            }
        }
    }

    /// What the user approves, as Scramjet's preview card shows it: the facts, then each field
    /// whole.
    fn preview(&self, repository: &Repository) -> String {
        format!(
            "**{}**\nProvider: github\nRepository: {}\nConsequence: {}\n\n{}",
            label(self.tool),
            repository.shown(),
            self.consequence(),
            self.payload()
        )
    }

    /// Each field's exact text in a code block under its heading, so that nothing in it renders
    /// as markdown or passes for a field.
    fn payload(&self) -> String {
        let mut fields: Vec<(&str, String)> = Vec::new();
        if let Some(url) = &self.repository {
            fields.push(("Repository", url.clone()));
        }
        match &self.request {
            Request::Issue { title, body } => {
                fields.extend([("Title", title.clone()), ("Body", body.clone())])
            }
            Request::Pull {
                title,
                body,
                head,
                base,
                draft,
            } => fields.extend([
                ("Title", title.clone()),
                ("Head", head.clone()),
                ("Base", base.clone()),
                ("Draft", draft.to_string()),
                ("Body", body.clone()),
            ]),
            Request::Comment { number, body, .. } => {
                fields.extend([("Target", format!("#{number}")), ("Comment", body.clone())])
            }
        }
        let fields: Vec<String> = (fields.into_iter())
            .map(|(label, value)| format!("## {label}\n\n{}", fenced(&value)))
            .collect();
        fields.join("\n\n")
    }
}

/// `text` in a fence longer than any run of backticks in it, which no line of it can close.
fn fenced(text: &str) -> String {
    let longest = (text.split(|c| c != '`').map(str::len).max()).unwrap_or(0);
    let fence = "`".repeat(longest.max(2) + 1);
    format!("{fence}\n{text}\n{fence}")
}

/// What the publication call `name` with `arguments` proposes, as its result shows it once
/// expanded; none when the arguments are not valid.
pub(super) fn payload(name: &str, arguments: &Value) -> Option<ToolDetail> {
    let proposal = Proposal::parse(name, arguments).ok()?;
    Some(ToolDetail::Publication(proposal.payload()))
}

/// How a publication ended.
enum Outcome {
    Verified(String),
    Cancelled,
    /// Nothing was written, for this reason.
    NotBegun(String),
    /// It may have been written.
    Ambiguous(String),
}

/// Scramjet's name for what `tool` publishes.
fn label(tool: &str) -> &'static str {
    match tool {
        "create_issue" => "Create issue",
        "create_pr" => "Create pull request",
        "add_issue_comment" => "Add issue comment",
        _ => "Add pull request comment",
    }
}

fn output(tool: &str, outcome: Outcome) -> Output {
    let noun = label(tool);
    let (text, failed) = match outcome {
        Outcome::Verified(url) => (format!("{noun} publication verified: {url}"), false),
        Outcome::Cancelled => (
            format!("{noun} publication cancelled. No remote write was performed."),
            false,
        ),
        Outcome::NotBegun(reason) => (format!("{noun} publication did not begin: {reason}."), true),
        Outcome::Ambiguous(reason) => (
            format!(
                "{noun} publication may have occurred; automatic retry is prohibited. Reconcile \
deliberately. ({reason})"
            ),
            true,
        ),
    };
    Output {
        text,
        detail: None,
        failed,
        images: Vec::new(),
    }
}

/// Runs the publication call `name` with `arguments`. `forge` runs `gh` and `git`; `cancel`
/// stops it before the write.
pub(super) fn run(
    name: &str,
    arguments: &Value,
    policy: &Policy,
    ui: &mut dyn AgentUi,
    forge: &mut dyn Exec,
    cancel: &AtomicBool,
) -> Output {
    let proposal = match Proposal::parse(name, arguments) {
        Ok(proposal) => proposal,
        Err(error) => {
            return Output {
                text: error,
                detail: None,
                failed: true,
                images: Vec::new(),
            };
        }
    };
    let outcome = publish(&proposal, policy, ui, forge, cancel);
    Output {
        detail: Some(ToolDetail::Publication(proposal.payload())),
        ..output(proposal.tool, outcome)
    }
}

fn publish(
    proposal: &Proposal,
    policy: &Policy,
    ui: &mut dyn AgentUi,
    forge: &mut dyn Exec,
    cancel: &AtomicBool,
) -> Outcome {
    let not_begun = |reason: &str| Outcome::NotBegun(reason.to_owned());
    if proposal
        .title()
        .is_some_and(|title| title.contains(['\r', '\n']))
    {
        return not_begun("publication titles must contain exactly one line");
    }
    let approves = policy.approves(proposal.tool);
    ui.tool_running(std::time::Instant::now());
    let (origin, repository) = match &proposal.repository {
        Some(url) => match forge::parse_target(url) {
            Ok(repository) => (forge::origin(forge).ok(), repository),
            Err(error) => return Outcome::NotBegun(error),
        },
        None => match forge::origin(forge) {
            Ok(origin) => (Some(origin.clone()), origin),
            Err(error) => return Outcome::NotBegun(error),
        },
    };
    let external = !origin
        .as_ref()
        .is_some_and(|origin| origin.same(&repository));
    let check = |forge: &mut dyn Exec| -> Result<u64, String> {
        let id = forge::preflight(forge, &repository, &proposal.request)?;
        if let Request::Pull { head, base, .. } = &proposal.request {
            forge::branches(forge, head, base, external.then_some(&repository))?;
        }
        Ok(id)
    };
    let id = match check(forge) {
        Ok(id) => id,
        Err(error) => return Outcome::NotBegun(error),
    };
    if external || !approves {
        ui.question(&proposal.preview(&repository));
        let title = format!(
            "{} in {} — {}",
            label(proposal.tool),
            repository.shown(),
            proposal.consequence()
        );
        if !ui.approve_publication(&title) {
            return Outcome::Cancelled;
        }
        ui.tool_running(std::time::Instant::now());
        // As Scramjet, what was approved is checked again: time has passed.
        if let Some(origin) = &origin {
            match forge::origin(forge) {
                Ok(current) if current.same(origin) => {}
                Ok(_) => return not_begun("origin-changed"),
                Err(_) => return not_begun("origin-could-not-be-revalidated"),
            }
        }
        match check(forge) {
            Ok(current) if current == id => {}
            Ok(_) => return not_begun("Repository identity changed"),
            Err(error) => return Outcome::NotBegun(error),
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return not_begun("the turn was cancelled");
    }
    match forge::publish(forge, &repository, &proposal.request) {
        Posted::Verified(url) => Outcome::Verified(url),
        Posted::NotSent(reason) => Outcome::NotBegun(reason),
        Posted::Ambiguous(reason) => Outcome::Ambiguous(reason),
    }
}

#[cfg(test)]
mod tests;
