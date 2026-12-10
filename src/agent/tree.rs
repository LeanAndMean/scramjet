//! The session as a tree: the entries `/tree` lists, and continuing the conversation from
//! one of them.
use super::calls::{self, Calls};
use super::status::{self, Reopened};
use super::tools::Call;
use super::{
    Agent, AgentError, AgentUi, Label, Purpose, TYPED, compaction, message_text, question, session,
    suggest,
};
use serde_json::{Value, json};
use std::sync::atomic::AtomicBool;

/// Scramjet's cap on a branch summary's output.
const BRANCH_SUMMARY_TOKENS: u64 = 2048;

/// An entry of the session as `/tree` lists it.
#[derive(Debug, PartialEq)]
pub struct TreeEntry {
    /// Its line in the session file, which `Agent::navigate` takes.
    pub line: usize,
    /// The nearest listed entry it continues; `None` at the start of a conversation.
    pub parent: Option<usize>,
    pub item: TreeItem,
    /// Whether it is on the path to the current entry.
    pub active: bool,
    pub label: Option<Label>,
}

#[derive(Debug, PartialEq)]
pub enum TreeItem {
    Prompt(String),
    /// A `!` or `!!` command's text.
    Command(String),
    Reply(String),
    /// Where a turn stopped: cancelled (`None`), or failed with the error.
    Stopped(Option<String>),
    /// A tool call's result, by the call's name and its call line's summary.
    Tool(String, String),
    /// A tool call, listed only when it is the current entry, as `Reasoning` is.
    Call(String, String),
    Compaction(Option<u64>),
    BranchSummary(String),
    Reasoning,
    /// Changes of the model and the effort, which Scramjet's `/tree` shows in its `all` view.
    Model(String),
    Effort(String),
}

/// The session's entries as `/tree` lists them, in file order.
pub struct SessionTree {
    pub entries: Vec<TreeEntry>,
    /// The listed entry nearest the current one, on its path.
    pub current: Option<usize>,
}

/// Where continuing from an entry of the session tree ends the conversation.
struct Destination {
    leaf: Option<usize>,
    /// The prompt chosen, to be edited and sent again.
    prompt: Option<String>,
    /// The entries of the branch it leaves.
    left: Vec<Value>,
    /// The next-step list offered there.
    offer: Option<Reopened>,
    /// A question to ask again there.
    question: Option<Asked>,
}

/// A select or confirm question gone back to, with the calls after it in its reply.
struct Asked {
    /// The question's call and those after it.
    calls: Vec<Value>,
    /// Whether every call before it ended the turn.
    ends: bool,
    /// The results the calls after it had, by call id, but those of the harness's report and
    /// suggestion, which run again for the turn's end to see them, and of calls that never ran.
    kept: std::collections::HashMap<String, Value>,
}

/// Where `Agent::navigate` left the conversation.
#[derive(Debug, PartialEq)]
pub enum Navigated {
    /// The conversation already ended at that entry.
    AlreadyThere,
    /// It now ends there; `prompt`, if the entry was one, is to be edited and sent again, and
    /// `offer` is the next-step list offered there, to be offered again. With `question`, the
    /// question gone back to is asked again by `Agent::resume_turn`, which goes on with the turn.
    Moved {
        prompt: Option<String>,
        offer: Option<Reopened>,
        question: bool,
    },
}

impl Agent {
    /// The current session's entries, as Scramjet's `/tree` lists them in its `all` view, which
    /// its filters choose from: prompts, replies with text, where turns stopped, tool results,
    /// `!` and `!!` commands, compactions, branch summaries, model and effort changes, and the
    /// current entry whatever it is.
    pub fn tree(&self) -> Result<SessionTree, AgentError> {
        let (entries, mut labels) = self.session.labeled_entries()?;
        let leaf = self.session.leaf();
        let mut calls = std::collections::HashMap::new();
        for entry in &entries {
            if entry.value["type"] == "function_call"
                && let (Some(id), Ok(call)) =
                    (entry.value["call_id"].as_str(), Call::parse(&entry.value))
            {
                calls.insert(id, (call.name.to_owned(), call.summary()));
            }
        }
        let call = |value: &Value| {
            value["call_id"]
                .as_str()
                .and_then(|id| calls.get(id))
                .cloned()
                .unwrap_or_else(|| {
                    (
                        value["name"].as_str().unwrap_or("tool").to_owned(),
                        String::new(),
                    )
                })
        };
        let mut active = std::collections::HashSet::new();
        let parents: std::collections::HashMap<_, _> = entries
            .iter()
            .map(|entry| (entry.line, entry.parent))
            .collect();
        let mut at = leaf;
        while let Some(line) = at {
            active.insert(line);
            at = parents.get(&line).copied().flatten();
        }
        let mut listed = std::collections::HashSet::new();
        let mut tree = Vec::new();
        for entry in &entries {
            let value = &entry.value;
            let is_leaf = leaf == Some(entry.line);
            let item = match value["type"].as_str() {
                Some("message") => Some(TreeItem::Reply(message_text(value))),
                Some("function_call_output") => {
                    let (name, summary) = call(value);
                    Some(TreeItem::Tool(name, summary))
                }
                Some("turn_stopped") => Some(TreeItem::Stopped(
                    value["error"].as_str().map(str::to_owned),
                )),
                Some("bang_excluded") => Some(TreeItem::Command(
                    value["command"].as_str().unwrap_or_default().to_owned(),
                )),
                Some("compaction") => Some(TreeItem::Compaction(value["tokens_before"].as_u64())),
                Some("branch_summary") => Some(TreeItem::BranchSummary(
                    value["summary"].as_str().unwrap_or_default().to_owned(),
                )),
                Some("function_call") if is_leaf => {
                    let (name, summary) = call(value);
                    Some(TreeItem::Call(name, summary))
                }
                Some("reasoning") if is_leaf => Some(TreeItem::Reasoning),
                Some("model_change") => Some(TreeItem::Model(
                    value["model"].as_str().unwrap_or_default().to_owned(),
                )),
                Some("thinking_level_change") => Some(TreeItem::Effort(
                    value["level"].as_str().unwrap_or_default().to_owned(),
                )),
                _ if session::is_prompt(value) => {
                    Some(TreeItem::Prompt(session::prompt_text(value).to_owned()))
                }
                _ if value["role"] == "user" => value[TYPED]
                    .as_str()
                    .and_then(|typed| typed.strip_prefix('!'))
                    .map(|command| TreeItem::Command(command.to_owned())),
                _ => None,
            };
            let Some(item) = item else {
                continue;
            };
            let mut parent = entry.parent;
            while let Some(line) = parent.filter(|line| !listed.contains(line)) {
                parent = parents.get(&line).copied().flatten();
            }
            listed.insert(entry.line);
            tree.push(TreeEntry {
                line: entry.line,
                parent,
                item,
                active: active.contains(&entry.line),
                label: labels.remove(&entry.line),
            });
        }
        let mut current = leaf;
        while let Some(line) = current.filter(|line| !listed.contains(line)) {
            current = parents.get(&line).copied().flatten();
        }
        Ok(SessionTree {
            entries: tree,
            current,
        })
    }

    /// Gives the session's entry on `line` the label `text`, or takes its label away (`None` or
    /// empty), as Scramjet's tree labels entries. Returns the label given.
    pub fn set_label(
        &mut self,
        line: usize,
        text: Option<&str>,
    ) -> Result<Option<Label>, AgentError> {
        Ok(self.session.set_label(line, text)?)
    }

    /// Whether continuing from the session's entry on `line` leaves a branch with anything for
    /// a summary to tell.
    pub fn leaves_branch(&self, line: usize) -> Result<bool, AgentError> {
        Ok(self
            .destination(line)?
            .is_some_and(|destination| !compaction::Branch::of(&destination.left).is_empty()))
    }

    /// Continues the conversation from the session's entry on `line`, in the same session, as
    /// Scramjet's `/tree` does: from before it if it is a prompt, which is returned to be edited
    /// and sent again, otherwise from after it. The model stays as it is. With `summary`, a
    /// branch left behind is summarized there first, as Scramjet's branch summary, with
    /// `summary` as an additional focus unless empty. On failure or cancellation nothing changes.
    pub fn navigate(
        &mut self,
        line: usize,
        summary: Option<&str>,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Result<Navigated, AgentError> {
        let Some(destination) = self.destination(line)? else {
            return Ok(Navigated::AlreadyThere);
        };
        let branch = compaction::Branch::of(&destination.left);
        let mut summary = match summary {
            Some(focus) if !branch.is_empty() => {
                Some(self.summarize_branch(&branch, focus, ui, cancel)?)
            }
            _ => None,
        };
        self.conversation = self.session.move_to(destination.leaf)?;
        self.usage.context_tokens = self.session.context_tokens();
        self.autopilot = self.session.autopilot().unwrap_or(self.autopilot);
        self.restore_command();
        let question = destination.question.is_some();
        self.calls = destination.question.map(|asked| {
            let again = calls::Again {
                kept: asked.kept,
                summary: summary.take(),
            };
            Calls::again(asked.calls, asked.ends, again)
        });
        if question {
            self.suggestion = suggest::Pending::Nothing;
            self.retrieved.clear();
        }
        self.answer_interrupted_calls()?;
        if let Some(left) = summary {
            self.add_branch_summary(&left)?;
        }
        Ok(Navigated::Moved {
            prompt: destination.prompt,
            offer: destination.offer,
            question,
        })
    }

    /// Adds the summary of a branch left behind.
    pub(super) fn add_branch_summary(
        &mut self,
        left: &compaction::LeftSummary,
    ) -> Result<(), AgentError> {
        let files = &left.files;
        let mut entry = json!({"type":"branch_summary", "summary":left.text,
            "read_files":files.read, "modified_files":files.modified});
        left.spent.save(&mut entry);
        self.session.append(&entry)?;
        self.conversation
            .push(compaction::branch_summary_message(&left.text));
        Ok(())
    }

    /// Where continuing from the entry on `line` ends the conversation; `None` if it already
    /// ends there. Where a next-step list was offered, it ends before the list's record: at the
    /// record itself, at the prompt its choice sent, and after the report or the call that
    /// offered it, so that the list is offered again.
    fn destination(&self, line: usize) -> Result<Option<Destination>, AgentError> {
        let entries = self.session.entries()?;
        let at =
            |line: Option<usize>| line.and_then(|line| entries.iter().find(|e| e.line == line));
        let Some(entry) = at(Some(line)) else {
            return Err(AgentError::Session(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "no such entry in the session",
            )));
        };
        let record_output = |output: &session::Entry| is_record_output(&entries, output);
        if let Some(asked) = asked_at(&entries, entry) {
            return Ok(Some(Destination {
                leaf: entry.parent,
                prompt: None,
                left: self.session.left_behind(entry.parent)?,
                offer: None,
                question: Some(asked),
            }));
        }
        if self.session.leaf() == Some(line) && !record_output(entry) {
            return Ok(None);
        }
        let (mut leaf, prompt) = if session::is_prompt(&entry.value) {
            let prompt = session::prompt_text(&entry.value);
            (entry.parent, Some(prompt.to_owned()))
        } else {
            (Some(line), None)
        };
        // The results of one reply's calls continue one another; ending at one before the last
        // would leave a call without its result.
        if entry.value["type"] == "function_call_output" {
            while let Some(next) = entries
                .iter()
                .find(|next| next.parent == leaf && next.value["type"] == "function_call_output")
            {
                leaf = Some(next.line);
            }
        }
        // The command's state and the `/autopilot` toggles saved after an entry are the state
        // there; `/tree` does not list them.
        if prompt.is_none() {
            let state = |value: &Value| {
                matches!(
                    value["type"].as_str(),
                    Some("command_state" | "autopilot" | "profile")
                )
            };
            while let Some(next) =
                (entries.iter()).find(|next| next.parent == leaf && state(&next.value))
            {
                leaf = Some(next.line);
            }
        }
        // As in Scramjet, a prompt chosen to be sent again is not part of the branch left.
        let kept = if prompt.is_some() { Some(line) } else { leaf };
        let (leaf, offer) = before_offer(&entries, leaf);
        if leaf == self.session.leaf() && offer.is_none() {
            return Ok(None);
        }
        Ok(Some(Destination {
            leaf,
            prompt,
            left: self.session.left_behind(kept)?,
            offer,
            question: None,
        }))
    }

    /// Scramjet's branch summary of `branch` (its `generateBranchSummary`), and the files read
    /// and modified there.
    fn summarize_branch(
        &mut self,
        branch: &compaction::Branch,
        focus: &str,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Result<compaction::LeftSummary, AgentError> {
        let budget = self
            .info
            .window
            .unwrap_or(128_000)
            .saturating_sub(self.config.compacting.branch_reserve)
            .max(1);
        let files = branch.files();
        let mut spent = compaction::Spent::default();
        let text = match branch.prompt(budget, focus) {
            Some(prompt) => {
                let text = self.summarize(
                    prompt,
                    Purpose::BranchSummary,
                    BRANCH_SUMMARY_TOKENS,
                    &mut spent,
                    ui,
                    cancel,
                )?;
                compaction::branch_summary_text(&text, &files)
            }
            None => "No content to summarize".to_owned(),
        };
        Ok(compaction::LeftSummary { text, files, spent })
    }
}

/// Whether `entry` is the result of a next-step list's record.
fn is_record_output(entries: &[session::Entry], entry: &session::Entry) -> bool {
    entry.value["type"] == "function_call_output"
        && (entries.iter())
            .any(|call| Some(call.line) == entry.parent && call.value["name"] == status::RECORD)
}

/// Where a conversation ending at `leaf` ends instead for the next-step list offered there to
/// be offered again: before the list's record when `leaf` is its result. Returns that leaf and
/// the list, if one was offered there.
pub(super) fn before_offer(
    entries: &[session::Entry],
    mut leaf: Option<usize>,
) -> (Option<usize>, Option<Reopened>) {
    let at = |line: Option<usize>| line.and_then(|line| entries.iter().find(|e| e.line == line));
    if let Some(output) = at(leaf).filter(|output| is_record_output(entries, output)) {
        leaf = at(output.parent).and_then(|call| call.parent);
    }
    let offer = (entries.iter().rev())
        .filter(|next| next.parent == leaf && next.value["type"] == "function_call")
        .find(|next| next.value["name"] == status::RECORD)
        .and_then(|call| serde_json::from_str(call.value["arguments"].as_str()?).ok())
        .and_then(|arguments| Reopened::of(&arguments));
    (leaf, offer)
}

/// The question to ask again where `entry` is its result: a select or confirm question, with
/// the calls of its reply after it; `None` for any other entry.
fn asked_at(entries: &[session::Entry], entry: &session::Entry) -> Option<Asked> {
    if entry.value["type"] != "function_call_output" {
        return None;
    }
    let id = entry.value["call_id"].as_str()?;
    let at = |line: Option<usize>| line.and_then(|line| entries.iter().find(|e| e.line == line));
    // A reply's calls come one after another, then their results in the same order.
    let mut above = entry.parent;
    let mut earlier = Vec::new();
    while let Some(output) = at(above).filter(|e| e.value["type"] == "function_call_output") {
        earlier.push(&output.value);
        above = output.parent;
    }
    let mut reply = Vec::new();
    while let Some(call) = at(above).filter(|e| e.value["type"] == "function_call") {
        reply.push(&call.value);
        above = call.parent;
    }
    reply.reverse();
    let position = reply.iter().position(|call| call["call_id"] == id)?;
    let call = Call::parse(reply[position]).ok()?;
    let kind = question::Question::parse(&call.arguments).ok()?.kind;
    if call.name != question::NAME || kind == question::Kind::Freetext {
        return None;
    }
    let ends = earlier.iter().all(|output| {
        let id = &output["call_id"];
        (reply.iter()).any(|call| call["call_id"] == *id && calls::ended(call, output))
    });
    let mut kept = std::collections::HashMap::new();
    let mut answered = std::collections::HashSet::from([id]);
    let mut next = Some(entry.line);
    while let Some(output) =
        (entries.iter()).find(|e| e.parent == next && e.value["type"] == "function_call_output")
    {
        next = Some(output.line);
        let id = output.value["call_id"].as_str().unwrap_or_default();
        let call = reply.iter().find(|call| call["call_id"] == id);
        let runs_again =
            call.is_none_or(|call| status::is_handoff(call["name"].as_str().unwrap_or_default()));
        if !runs_again && output.value["output"] != calls::NOT_RUN {
            kept.insert(id.to_owned(), output.value.clone());
        }
        answered.insert(id);
    }
    // A call after it whose result was never saved may or may not have taken effect.
    for call in &reply[position + 1..] {
        let id = call["call_id"].as_str().unwrap_or_default();
        let name = call["name"].as_str().unwrap_or_default();
        if !answered.contains(id) && !status::is_handoff(name) {
            let output = json!({"type":"function_call_output","call_id":id,
                "output":super::INTERRUPTED,super::FAILED:true});
            kept.insert(id.to_owned(), output);
        }
    }
    Some(Asked {
        calls: reply[position..]
            .iter()
            .map(|call| (*call).clone())
            .collect(),
        ends,
        kept,
    })
}

#[cfg(test)]
mod tests;
