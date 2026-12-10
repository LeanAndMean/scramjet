//! Compaction as Scramjet does it: its checkpoint prompts, a text view of Responses conversation
//! items, and the agent replacing older history with a summary, on `/compact` or when the context
//! fills.
use super::client::Protocol;
use super::providers::ModelInfo;
use super::{
    Agent, AgentError, AgentUi, PRODUCER, Purpose, Saved, TIMING, USAGE, client, message_text,
    tools,
};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};
use std::sync::atomic::AtomicBool;

pub(super) const SUMMARY_PREFIX: &str = "The conversation history before this point was compacted into the following summary:\n\n<summary>\n";
pub(super) const SUMMARY_SUFFIX: &str = "\n</summary>";
/// How many automatic compactions may fail in one turn before none is tried until the next.
const COMPACTION_TRIES: u32 = 3;
/// How a branch summary is sent: Scramjet's `BRANCH_SUMMARY_PREFIX`/`SUFFIX`.
const BRANCH_PREFIX: &str =
    "The following is a summary of a branch that this conversation came back from:\n\n<summary>\n";
const BRANCH_SUFFIX: &str = "</summary>";
/// Begins every branch summary the model writes, as Scramjet's `BRANCH_SUMMARY_PREAMBLE`.
const BRANCH_PREAMBLE: &str = "The user explored a different conversation branch before returning here.\nSummary of that exploration:\n\n";
pub(super) const SYSTEM_PROMPT: &str = "You are a context summarization assistant. Your task is to read a conversation between a user and an AI coding assistant, then produce a structured summary following the exact format specified.\n\nDo NOT continue the conversation. Do NOT respond to any questions in the conversation. ONLY output the structured summary.";

const PROMPT: &str = r#"The messages above are a conversation to summarize. Create a structured context checkpoint summary that another LLM will use to continue the work.

Use this EXACT format:

## Goal
[What is the user trying to accomplish? Can be multiple items if the session covers different tasks.]

## Constraints & Preferences
- [Any constraints, preferences, or requirements mentioned by user]
- [Or "(none)" if none were mentioned]

## Progress
### Done
- [x] [Completed tasks/changes]

### In Progress
- [ ] [Current work]

### Blocked
- [Issues preventing progress, if any]

## Key Decisions
- **[Decision]**: [Brief rationale]

## Next Steps
1. [Ordered list of what should happen next]

## Critical Context
- [Any data, examples, or references needed to continue]
- [Or "(none)" if not applicable]

Keep each section concise. Preserve exact file paths, function names, and error messages."#;

const UPDATE_PROMPT: &str = r#"The messages above are NEW conversation messages to incorporate into the existing summary provided in <previous-summary> tags.

Update the existing structured summary with new information. RULES:
- PRESERVE all existing information from the previous summary
- ADD new progress, decisions, and context from the new messages
- UPDATE the Progress section: move items from "In Progress" to "Done" when completed
- UPDATE "Next Steps" based on what was accomplished
- PRESERVE exact file paths, function names, and error messages
- If something is no longer relevant, you may remove it

Use this EXACT format:

## Goal
[Preserve existing goals, add new ones if the task expanded]

## Constraints & Preferences
- [Preserve existing, add new ones discovered]

## Progress
### Done
- [x] [Include previously done items AND newly completed items]

### In Progress
- [ ] [Current work - update based on progress]

### Blocked
- [Current blockers - remove if resolved]

## Key Decisions
- **[Decision]**: [Brief rationale] (preserve all previous, add new)

## Next Steps
1. [Update based on current state]

## Critical Context
- [Preserve important context, add new if needed]

Keep each section concise. Preserve exact file paths, function names, and error messages."#;

const TURN_PREFIX_PROMPT: &str = r#"This is the PREFIX of a turn that was too large to keep. The SUFFIX (recent work) is retained.

Summarize the prefix to provide context for the retained suffix:

## Original Request
[What did the user ask for in this turn?]

## Early Progress
- [Key decisions and work done in the prefix]

## Context for Suffix
- [Information needed to understand the retained recent work]

Be concise. Focus on what's needed to understand the kept suffix."#;

const BRANCH_PROMPT: &str = r#"Create a structured summary of this conversation branch for context when returning later.

Use this EXACT format:

## Goal
[What was the user trying to accomplish in this branch?]

## Constraints & Preferences
- [Any constraints, preferences, or requirements mentioned]
- [Or "(none)" if none were mentioned]

## Progress
### Done
- [x] [Completed tasks/changes]

### In Progress
- [ ] [Work that was started but not finished]

### Blocked
- [Issues preventing progress, if any]

## Key Decisions
- **[Decision]**: [Brief rationale]

## Next Steps
1. [What should happen next to continue this work]

Keep each section concise. Preserve exact file paths, function names, and error messages."#;

/// Whether a context of `tokens` should be compacted for a model whose window is `window`, less
/// the `reserve` kept for the next response, as Scramjet's `shouldCompact`, or that takes at most
/// `input` tokens, as its `maxInputTokens` check: a window no larger than the reserve never
/// compacts.
pub(super) fn should_compact(tokens: u64, window: u64, input: Option<u64>, reserve: u64) -> bool {
    window > reserve && (tokens > window - reserve || input.is_some_and(|input| tokens > input))
}

/// The paths a summarized conversation gave to read, write and edit calls.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct FileLists {
    /// Read and never written or edited.
    pub read: Vec<String>,
    pub modified: Vec<String>,
}

impl FileLists {
    /// The lists a compaction or branch summary entry saved.
    pub fn of(entry: &Value) -> Self {
        let paths = |key: &str| {
            entry[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|path| path.as_str().map(str::to_owned))
                .collect()
        };
        Self {
            read: paths("read_files"),
            modified: paths("modified_files"),
        }
    }

    /// Scramjet's `computeFileLists`: `self` (an earlier compaction's lists) and the paths of
    /// the calls in `items` as given, each list sorted.
    pub fn with_calls(&self, items: &[Value]) -> Self {
        let mut read: BTreeSet<String> = self.read.iter().cloned().collect();
        let mut modified: BTreeSet<String> = self.modified.iter().cloned().collect();
        for item in items.iter().filter(|item| item["type"] == "function_call") {
            let Ok(arguments) =
                serde_json::from_str::<Value>(item["arguments"].as_str().unwrap_or_default())
            else {
                continue;
            };
            let Some(path) = arguments["path"].as_str().filter(|path| !path.is_empty()) else {
                continue;
            };
            match item["name"].as_str() {
                Some("read") => read.insert(path.to_owned()),
                Some("write" | "edit") => modified.insert(path.to_owned()),
                _ => false,
            };
        }
        read.retain(|path| !modified.contains(path));
        Self {
            read: read.into_iter().collect(),
            modified: modified.into_iter().collect(),
        }
    }

    /// Scramjet's `formatFileOperations`, appended to a summary.
    pub fn format(&self) -> String {
        let mut sections = Vec::new();
        if !self.read.is_empty() {
            sections.push(format!(
                "<read-files>\n{}\n</read-files>",
                self.read.join("\n")
            ));
        }
        if !self.modified.is_empty() {
            sections.push(format!(
                "<modified-files>\n{}\n</modified-files>",
                self.modified.join("\n")
            ));
        }
        if sections.is_empty() {
            String::new()
        } else {
            format!("\n\n{}", sections.join("\n\n"))
        }
    }
}

pub(super) fn summary_message(summary: &str) -> Value {
    json!({"role":"user", "content":format!("{SUMMARY_PREFIX}{summary}{SUMMARY_SUFFIX}")})
}

/// Stored with a compaction's summary message in the conversation: what its session entry
/// saved, and the items it kept (`Saved`). Never sent.
pub(super) const COMPACTED: &str = "_scramjet_compaction";

/// The summary message of the compaction entry `entry`, which kept `kept` items.
pub(super) fn compacted_message(entry: &Value, kept: usize) -> Value {
    let mut message = summary_message(entry["summary"].as_str().unwrap_or_default());
    let mut saved = json!({"kept_items": kept});
    for key in ["tokens_before", "automatic"] {
        if let Some(value) = entry.get(key) {
            saved[key] = value.clone();
        }
    }
    message[COMPACTED] = saved;
    message
}

/// What a compaction in a resumed conversation saved; each part is unknown in a session saved
/// before it was.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedCompaction {
    pub tokens_before: Option<u64>,
    pub kept_items: Option<usize>,
    /// Why it ran without `/compact`; also `None` in sessions saved before it was kept.
    pub automatic: Option<AutoCompaction>,
}

impl SavedCompaction {
    pub(super) fn of(item: &Value) -> Self {
        let saved = &item[COMPACTED];
        Self {
            tokens_before: saved["tokens_before"].as_u64(),
            kept_items: (saved["kept_items"].as_u64()).and_then(|kept| usize::try_from(kept).ok()),
            automatic: saved["automatic"].as_str().and_then(AutoCompaction::named),
        }
    }
}

/// Whether a user message is a compaction or branch summary, which Scramjet does not count as a
/// user message.
pub(super) fn is_summary(item: &Value) -> bool {
    item["content"]
        .as_str()
        .is_some_and(|text| text.starts_with(SUMMARY_PREFIX) || text.starts_with(BRANCH_PREFIX))
}

/// What the summary requests of a compaction or a branch summary used, saved with its entry as a
/// reply's usage is with its item, so that the session's cost and `/usage` count them: their
/// tokens and cost added up, the model, and when the first was sent.
#[derive(Clone, Debug, Default)]
pub(super) struct Spent {
    usage: Option<Value>,
    model: String,
    started: Option<Value>,
}

impl Spent {
    pub(super) fn add(&mut self, model: &str, reply: &client::Reply) {
        let Some(usage) = super::turn::saved_usage(reply) else {
            return;
        };
        if self.usage.is_none() {
            self.model = model.to_owned();
            self.started = (reply.timing.as_ref())
                .map(|timing| super::turn::saved_timing(timing)["started"].clone());
        }
        self.usage = Some(match self.usage.take() {
            None => usage,
            Some(mut sum) => {
                for key in ["input", "output", "cache_read", "cache_write"] {
                    let tokens = sum[key].as_u64().unwrap_or(0) + usage[key].as_u64().unwrap_or(0);
                    sum[key] = json!(tokens);
                }
                match (sum["cost"].as_f64(), usage["cost"].as_f64()) {
                    (Some(cost), Some(more)) => sum["cost"] = json!(cost + more),
                    _ => {
                        sum.as_object_mut().map(|sum| sum.remove("cost"));
                    }
                }
                sum
            }
        });
    }

    /// Adds it to `entry`. The model goes in `model`: `PRODUCER` would make the entry a reply.
    pub(super) fn save(&self, entry: &mut Value) {
        let Some(usage) = &self.usage else {
            return;
        };
        entry[USAGE] = usage.clone();
        entry["model"] = json!(self.model);
        if let Some(started) = &self.started {
            entry[TIMING] = json!({"started": started});
        }
    }
}

/// A branch left behind, summarized: the summary, the files read and modified there, and what
/// its request used.
pub(super) struct LeftSummary {
    pub text: String,
    pub files: FileLists,
    pub spent: Spent,
}

pub(super) fn branch_summary_message(summary: &str) -> Value {
    json!({"role":"user", "content":format!("{BRANCH_PREFIX}{summary}{BRANCH_SUFFIX}")})
}

/// The summary in a branch summary's message.
pub(super) fn branch_summary(item: &Value) -> Option<&str> {
    item["content"]
        .as_str()?
        .strip_prefix(BRANCH_PREFIX)?
        .strip_suffix(BRANCH_SUFFIX)
}

/// A branch left by a move in the session tree, as Scramjet's `prepareBranchEntries` collects
/// it for its summary.
pub(super) struct Branch {
    /// Its conversation items without tool results (the calls tell enough), with compaction and
    /// branch summaries as they are sent.
    items: Vec<Value>,
    /// The file lists its branch summaries saved.
    files: FileLists,
}

impl Branch {
    /// The branch of the session entries `entries`.
    pub fn of(entries: &[Value]) -> Self {
        let mut files = FileLists::default();
        let mut items = Vec::new();
        for entry in entries {
            match entry["type"].as_str() {
                Some(
                    "function_call_output"
                    | "model_change"
                    | "thinking_level_change"
                    | "command_state"
                    | "autopilot"
                    | "profile",
                ) => {}
                Some("function_call") if entry["name"] == super::status::RECORD => {}
                Some("compaction") => items.push(summary_message(
                    entry["summary"].as_str().unwrap_or_default(),
                )),
                Some("branch_summary") => {
                    let saved = FileLists::of(entry);
                    files.read.extend(saved.read);
                    files.modified.extend(saved.modified);
                    items.push(branch_summary_message(
                        entry["summary"].as_str().unwrap_or_default(),
                    ));
                }
                _ => items.push(entry.clone()),
            }
        }
        Self { items, files }
    }

    /// Whether it has anything for a summary to tell.
    pub fn is_empty(&self) -> bool {
        serialize(&self.items).is_empty()
    }

    /// The files it read and modified, its branch summaries' lists included.
    pub fn files(&self) -> FileLists {
        self.files.with_calls(&self.items)
    }

    /// The prompt for its summary, with its latest items that fit in `budget` tokens, as Scramjet
    /// keeps a summary that does not fit if the rest leaves a tenth of the budget; `None` when
    /// not even the last item fits.
    pub fn prompt(&self, budget: u64, focus: &str) -> Option<String> {
        let items = &self.items;
        let mut start = items.len();
        let mut tokens = 0;
        while start > 0 {
            let item = &items[start - 1];
            let size = estimate(std::slice::from_ref(item));
            if tokens + size > budget {
                let summary = previous_summary(std::slice::from_ref(item)).is_some()
                    || branch_summary(item).is_some();
                if summary && tokens * 10 < budget * 9 {
                    start -= 1;
                }
                break;
            }
            tokens += size;
            start -= 1;
        }
        if start == items.len() {
            return None;
        }
        let mut prompt = format!(
            "<conversation>\n{}\n</conversation>\n\n{BRANCH_PROMPT}",
            serialize(&items[start..])
        );
        if !focus.is_empty() {
            prompt.push_str(&format!("\n\nAdditional focus: {focus}"));
        }
        Some(prompt)
    }
}

/// The branch summary saved for a branch, from the model's `text`, as Scramjet writes it.
pub(super) fn branch_summary_text(text: &str, files: &FileLists) -> String {
    format!("{BRANCH_PREAMBLE}{text}{}", files.format())
}

/// The summary of an earlier compaction, which is always the first item.
pub(super) fn previous_summary(items: &[Value]) -> Option<&str> {
    items.first()?["content"]
        .as_str()?
        .strip_prefix(SUMMARY_PREFIX)?
        .strip_suffix(SUMMARY_SUFFIX)
}

fn text(item: &Value) -> String {
    item["content"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| {
            let parts: Vec<_> = item["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|part| part["text"].as_str().or(part["refusal"].as_str()))
                .collect();
            parts.join(if item["role"] == "assistant" {
                "\n"
            } else {
                ""
            })
        })
}

fn thinking(item: &Value) -> String {
    item["summary"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| part["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// A Responses request's tokens at chars/4: its instructions, tools and input.
pub(super) fn request_estimate(request: &Value) -> u64 {
    let tools = request
        .get("tools")
        .map_or(0, |tools| tools.to_string().chars().count());
    let instructions = request["instructions"].as_str().unwrap_or_default();
    let input = request["input"].as_array().map_or(&[][..], Vec::as_slice);
    (instructions.chars().count() + tools).div_ceil(4) as u64 + estimate(input)
}

/// Cuts the text outputs of `input`'s tool results, largest first, until together they hold
/// at most `budget` characters, each cut one keeping its start and end around `note` of the
/// characters it lost. Returns how many were cut.
fn fit_outputs(input: &mut [Value], budget: u64, note: impl Fn(usize) -> String) -> usize {
    let sizes: Vec<(usize, usize)> = (input.iter().enumerate())
        .filter(|(_, item)| item["type"] == "function_call_output")
        .filter_map(|(i, item)| Some((i, item["output"].as_str()?.chars().count())))
        .collect();
    let budget = budget as usize;
    let total: usize = sizes.iter().map(|&(_, size)| size).sum();
    if total <= budget {
        return 0;
    }
    let room = note(usize::MAX).chars().count();
    // The largest size each output may keep, its note included, for all of them to fit.
    let kept = |cap: usize| -> usize { sizes.iter().map(|&(_, size)| size.min(cap)).sum() };
    let (mut low, mut high) = (0, sizes.iter().map(|&(_, size)| size).max().unwrap_or(0));
    while low < high {
        let mid = (low + high).div_ceil(2);
        if kept(mid) <= budget {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    let cap = low.max(room * 2);
    let mut cut = 0;
    for (i, size) in sizes {
        if size <= cap {
            continue;
        }
        let chars: Vec<char> = input[i]["output"]
            .as_str()
            .unwrap_or_default()
            .chars()
            .collect();
        let keep = cap - room;
        let (head, tail) = (keep.div_ceil(2), keep / 2);
        let text: String = (chars[..head].iter())
            .chain(note(size - keep).chars().collect::<Vec<_>>().iter())
            .chain(chars[size - tail..].iter())
            .collect();
        input[i]["output"] = Value::String(text);
        cut += 1;
    }
    cut
}

/// Content only, including full tool output (not the truncated summarization view).
pub(super) fn estimate(items: &[Value]) -> u64 {
    items
        .iter()
        .map(|item| {
            let content = match item["type"].as_str() {
                Some("function_call") => format!(
                    "{}{}",
                    item["name"].as_str().unwrap_or(""),
                    item["arguments"].as_str().unwrap_or("")
                ),
                Some("function_call_output") => tools::result_text(&item["output"]),
                Some("reasoning") => thinking(item),
                _ => text(item),
            };
            // Scramjet counts an image as 4800 characters.
            let images = tools::item_images(item) as u64 * 4800;
            (content.chars().count() as u64 + images).div_ceil(4)
        })
        .sum()
}

fn assistant(item: &Value) -> bool {
    item["type"] == "reasoning" || item["type"] == "function_call" || item["role"] == "assistant"
}

/// Each item's tokens in the context: chars/4, as Scramjet estimates them, but a reply as many
/// as its context measured, up to its output, as thinking counts in full where only its summary
/// is saved. The measure is how much the next request's input grew past the reply's input and
/// the items between; the last reply's is its output.
fn weights(items: &[Value], start: usize) -> Vec<u64> {
    let mut weights: Vec<u64> = (items.iter())
        .map(|item| estimate(std::slice::from_ref(item)))
        .collect();
    let replies: Vec<(usize, usize, u64, u64)> = (start..items.len())
        .filter_map(|end| {
            let usage = &items[end][USAGE];
            let input = ["input", "cache_read", "cache_write"]
                .iter()
                .map(|field| usage[field].as_u64())
                .sum::<Option<u64>>()?;
            let first = (start..end)
                .rev()
                .take_while(|&i| assistant(&items[i]))
                .last()
                .unwrap_or(end);
            Some((first, end, input, usage["output"].as_u64()?))
        })
        .collect();
    for (n, &(first, end, input, output)) in replies.iter().enumerate() {
        let measured = match replies.get(n + 1) {
            Some(&(next, _, next_input, _)) => {
                let between: u64 = weights[end + 1..next].iter().sum();
                next_input.saturating_sub(input + between)
            }
            None => output,
        };
        let estimated: u64 = weights[first..=end].iter().sum();
        weights[first] += measured.min(output).saturating_sub(estimated);
    }
    weights
}

/// Walk backwards to ~20k tokens, then choose the next safe assistant/user boundary, or the last
/// one when the newest reply with its tool output alone passes the budget (where Scramjet's
/// `findCutPoint` cuts nothing, and a local runtime then drops the prompt's start). Responses splits an assistant's text, reasoning and calls into separate items; outstanding
/// calls prevent a cut anywhere inside a call/output group (including parallel calls).
pub(super) fn cut_point(items: &[Value], start: usize, budget: u64) -> usize {
    let mut pending = HashSet::new();
    let mut cuts = Vec::new();
    for (i, item) in items.iter().enumerate().skip(start) {
        // One Responses assistant reply can contain reasoning, text and several calls. Keep
        // these together, including encrypted reasoning paired with a function call's fc_ id.
        let inside_reply = i > start && assistant(&items[i - 1]) && assistant(item);
        if pending.is_empty() && (item["role"] == "user" || assistant(item)) && !inside_reply {
            cuts.push(i);
        }
        if let Some(id) = item["call_id"].as_str() {
            if item["type"] == "function_call" {
                pending.insert(id);
            }
            if item["type"] == "function_call_output" {
                pending.remove(id);
            }
        }
    }
    let weights = weights(items, start);
    let mut tokens = 0;
    for i in (start..items.len()).rev() {
        tokens += weights[i];
        if tokens >= budget {
            return (cuts.iter().copied().find(|&cut| cut >= i))
                .or(cuts.last().copied())
                .unwrap_or(start);
        }
    }
    start
}

pub(super) fn serialize(items: &[Value]) -> String {
    let mut parts: Vec<(&str, String)> = Vec::new();
    for item in items {
        let (label, content) = match item["type"].as_str() {
            Some("reasoning") => ("Assistant thinking", thinking(item)),
            Some("function_call") => {
                let args: Value = serde_json::from_str(item["arguments"].as_str().unwrap_or("{}"))
                    .unwrap_or(Value::Null);
                let args = args
                    .as_object()
                    .map(|args| {
                        args.iter()
                            .map(|(k, v)| format!("{k}={v}"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default();
                (
                    "Assistant tool calls",
                    format!("{}({args})", item["name"].as_str().unwrap_or("")),
                )
            }
            Some("function_call_output") => {
                let output = &tools::result_text(&item["output"]);
                let length = output.chars().count();
                let content = if length > 2000 {
                    format!(
                        "{}\n\n[... {} more characters truncated]",
                        output.chars().take(2000).collect::<String>(),
                        length - 2000
                    )
                } else {
                    output.to_owned()
                };
                ("Tool result", content)
            }
            _ if item["role"] == "user" => ("User", text(item)),
            _ if item["role"] == "assistant" => ("Assistant", text(item)),
            _ => continue,
        };
        if !content.is_empty() {
            if label == "Assistant tool calls"
                && let Some(("Assistant tool calls", calls)) = parts.last_mut()
            {
                calls.push_str(&format!("; {content}"));
            } else {
                parts.push((label, content));
            }
        }
    }
    parts
        .into_iter()
        .map(|(label, content)| format!("[{label}]: {content}"))
        .collect::<Vec<_>>()
        .join("\n\n")
}

pub(super) fn prompt(items: &[Value], previous: Option<&str>, focus: &str) -> String {
    let mut prompt = format!("<conversation>\n{}\n</conversation>\n\n", serialize(items));
    if let Some(summary) = previous {
        prompt.push_str(&format!(
            "<previous-summary>\n{summary}\n</previous-summary>\n\n"
        ));
    }
    prompt.push_str(if previous.is_some() {
        UPDATE_PROMPT
    } else {
        PROMPT
    });
    if !focus.is_empty() {
        prompt.push_str(&format!("\n\nAdditional focus: {focus}"));
    }
    prompt
}

/// Where the turn that `cut` falls inside began, unless the cut is at a prompt or the turn began
/// before `start`.
pub(super) fn turn_start(items: &[Value], start: usize, cut: usize) -> Option<usize> {
    if items[cut]["role"] == "user" {
        return None;
    }
    (start..cut).rev().find(|&i| items[i]["role"] == "user")
}

pub(super) fn turn_prefix_prompt(items: &[Value]) -> String {
    format!(
        "<conversation>\n{}\n</conversation>\n\n{TURN_PREFIX_PROMPT}",
        serialize(items)
    )
}

/// Scramjet's summary of a split turn: the history before it, then the turn's beginning.
pub(super) fn split_turn_summary(history: &str, prefix: &str) -> String {
    format!("{history}\n\n---\n\n**Turn Context (split turn):**\n\n{prefix}")
}

/// Scramjet's caps on the output of a compaction summary and of a turn-prefix summary: 0.8 and
/// 0.5 × its `reserveTokens`, at least one token.
fn summary_tokens(reserve: u64) -> u64 {
    (reserve.saturating_mul(4) / 5).max(1)
}

fn turn_prefix_tokens(reserve: u64) -> u64 {
    (reserve / 2).max(1)
}

/// Where a conversation's items are compacted, and what the summary of those before is made of.
pub(super) struct Cut {
    /// The first item kept.
    pub at: usize,
    /// The history's summary: the earlier one, or none, when nothing else is summarized;
    /// otherwise the prompt that asks for it.
    history: Result<String, String>,
    /// The prompt for the summary of the turn the cut falls inside, as Scramjet summarizes a
    /// turn cut in two apart from the history before it.
    prefix: Option<String>,
    /// The paths given to file tools in all compacted history.
    pub files: FileLists,
}

impl Cut {
    /// As Scramjet's compaction prepares, for `items` (an earlier summary first, if any) whose
    /// earlier compactions listed `previous_files`, their last `keep_recent` tokens kept; `None`
    /// when nothing is old enough to summarize.
    pub(super) fn of(
        items: &[Value],
        previous_files: &FileLists,
        keep_recent: u64,
        focus: &str,
    ) -> Option<Self> {
        let previous = previous_summary(items);
        let start = usize::from(previous.is_some());
        let cut = cut_point(items, start, keep_recent);
        if cut == start {
            return None;
        }
        let turn = turn_start(items, start, cut);
        let history = &items[start..turn.unwrap_or(cut)];
        let history = match previous {
            Some(previous) if history.is_empty() => Ok(previous
                .strip_suffix(&previous_files.format())
                .unwrap_or(previous)
                .to_owned()),
            _ if history.is_empty() => Ok("No prior history.".into()),
            previous => Err(prompt(history, previous, focus)),
        };
        Some(Self {
            at: cut,
            history,
            prefix: turn.map(|turn| turn_prefix_prompt(&items[turn..cut])),
            files: previous_files.with_calls(&items[start..cut]),
        })
    }

    /// The summary, followed by the files: `summarize` is given each prompt to ask the model
    /// and the most output tokens its reply takes, by the settings' `reserve`.
    pub(super) fn summary(
        self,
        reserve: u64,
        summarize: &mut dyn FnMut(String, u64) -> Result<String, AgentError>,
    ) -> Result<String, AgentError> {
        let mut summary = match self.history {
            Ok(summary) => summary,
            Err(prompt) => summarize(prompt, summary_tokens(reserve))?,
        };
        if let Some(prompt) = self.prefix {
            let prefix = summarize(prompt, turn_prefix_tokens(reserve))?;
            summary = split_turn_summary(&summary, &prefix);
        }
        summary.push_str(&self.files.format());
        Ok(summary)
    }
}

/// The model a summary is asked of, and how.
pub(super) struct Summarizing<'a> {
    pub info: &'a ModelInfo,
    pub max_output_tokens: Option<u64>,
    pub cache_key: String,
    /// The turn's effort, as the model names it.
    pub effort: Option<&'a str>,
}

impl Summarizing<'_> {
    /// The text a summarization `prompt` asks for, of at most `tokens` output tokens (fewer when
    /// the model or `--max-output-tokens` allows fewer), each request sent with `respond`. As in
    /// Scramjet, a branch summary is asked for without reasoning, and a summary cut off at the
    /// output token limit is kept. A reply without text is asked for again without reasoning.
    pub(super) fn summarize(
        &self,
        prompt: String,
        purpose: Purpose,
        tokens: u64,
        respond: &mut dyn FnMut(&Value) -> Result<client::Reply, AgentError>,
    ) -> Result<String, AgentError> {
        let info = self.info;
        let tokens = [info.output, self.max_output_tokens]
            .into_iter()
            .flatten()
            .fold(tokens, u64::min);
        let mut request = json!({
            "model": info.id,
            "instructions": SYSTEM_PROMPT,
            "input": [{"role":"user", "content":prompt}],
            "stream": true,
            "store": false,
            "prompt_cache_key": self.cache_key,
            "max_output_tokens": tokens,
        });
        // A Messages request without effort would think; `none` sends no thinking. A model that
        // takes no effort is asked for none.
        let quiet = match info.protocol {
            _ if info.levels.as_ref().is_some_and(Vec::is_empty) => None,
            Protocol::Messages | Protocol::Completions => Some("none"),
            Protocol::Responses | Protocol::Codex => info.fit("none"),
        };
        let effort = match purpose {
            Purpose::BranchSummary => quiet,
            _ => self.effort,
        };
        if info.reasoning {
            request["reasoning"] = json!({"summary": "auto"});
            if let Some(effort) = effort {
                request["reasoning"]["effort"] = json!(effort);
            }
        }
        let (mut summary, reasoned) = summary_text(&respond(&request)?);
        // A model may spend the whole reply reasoning (LeanAndMean/scramjet#9): ask once more
        // without reasoning.
        if summary.is_none()
            && reasoned
            && info.reasoning
            && let Some(quiet) = quiet.filter(|quiet| effort != Some(quiet))
        {
            request["reasoning"]["effort"] = json!(quiet);
            (summary, _) = summary_text(&respond(&request)?);
        }
        summary.ok_or_else(|| AgentError::Provider("the model returned no summary".into()))
    }
}

/// The text of a summary request's reply, `None` when it has none, and whether it reasoned.
fn summary_text(reply: &client::Reply) -> (Option<String>, bool) {
    let reasoned = reply.items.iter().any(|item| item["type"] == "reasoning");
    let summary = (reply.items.iter())
        .filter(|item| item["type"] == "message")
        .map(message_text)
        .collect::<Vec<_>>()
        .join("\n");
    ((!summary.trim().is_empty()).then_some(summary), reasoned)
}

#[derive(Clone)]
pub struct Compaction {
    /// The last response's context size and an estimate of the items after it, or without a
    /// response of the current model an estimate of the whole conversation (chars/4).
    pub tokens_before: u64,
    pub kept_items: usize,
    pub summary: String,
}

/// Why compaction ran without `/compact`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AutoCompaction {
    /// The last response's context passed the model's window minus the reserve.
    Threshold,
    /// A request failed because its input exceeded the model's window.
    Overflow,
}

impl AutoCompaction {
    /// Its name, as saved and sent to ACP clients.
    pub fn name(self) -> &'static str {
        match self {
            Self::Threshold => "threshold",
            Self::Overflow => "overflow",
        }
    }

    fn named(name: &str) -> Option<Self> {
        [Self::Threshold, Self::Overflow]
            .into_iter()
            .find(|automatic| automatic.name() == name)
    }

    /// A short line saying why compaction ran, for the user.
    pub fn reason(self) -> &'static str {
        match self {
            Self::Threshold => "Automatic: the context was nearing the model's window.",
            Self::Overflow => "Automatic: a request exceeded the model's context window.",
        }
    }
}

impl Agent {
    /// Replaces the conversation before its last `keep_recent` tokens with a summary the model writes, as
    /// Scramjet's compaction does, followed by the files read and modified in all compacted
    /// history, and records that in the session; `automatic` says why it runs without
    /// `/compact`. On failure or cancellation nothing changes. `None`: nothing is old enough to
    /// summarize.
    pub fn compact(
        &mut self,
        focus: &str,
        automatic: Option<AutoCompaction>,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Result<Option<Compaction>, AgentError> {
        let purpose = Purpose::Compaction(automatic);
        let (reserve, keep_recent) = self.reserve_and_kept();
        let previous_files = self.session.compacted_files();
        let Some(cut) = Cut::of(&self.conversation, previous_files, keep_recent, focus) else {
            return Ok(None);
        };
        let instructions = self.pre_compact_hooks(focus, automatic.is_some(), ui, cancel)?;
        let cut = match instructions == focus {
            true => cut,
            false => {
                let previous_files = self.session.compacted_files();
                let conversation = &self.conversation;
                match Cut::of(conversation, previous_files, keep_recent, &instructions) {
                    Some(cut) => cut,
                    None => return Ok(None),
                }
            }
        };
        let (at, files) = (cut.at, cut.files.clone());
        let mut spent = Spent::default();
        let summary = cut.summary(reserve, &mut |prompt, tokens| {
            self.summarize(prompt, purpose, tokens, &mut spent, ui, cancel)
        })?;
        let tokens_before = self
            .context_size()
            .unwrap_or_else(|| estimate(&self.conversation));
        let mut entry = json!({"type":"compaction", "summary":summary, "first_kept":at,
            "read_files":files.read, "modified_files":files.modified,
            "tokens_before":tokens_before});
        if let Some(automatic) = automatic {
            entry["automatic"] = json!(automatic.name());
        }
        spent.save(&mut entry);
        self.session.append(&entry)?;
        if let Some(line) = self.session.leaf() {
            ui.saved(Saved::Compaction, line);
        }
        let kept = self.conversation.split_off(at);
        self.conversation = vec![compacted_message(&entry, kept.len())];
        self.conversation.extend(kept);
        // A command's instructions got earlier may be summarized away, so it may run again.
        self.retrieved.clear();
        // What `SessionStart` hooks told the model may be summarized away too.
        self.session_start.get_or_insert("compact");
        self.post_compact_hooks(&summary, automatic.is_some(), ui, cancel);
        // Unknown until the next response reports it.
        self.usage.context_tokens = None;
        ui.usage(
            self.session_tokens(),
            self.context_tokens(),
            self.output_rate(),
        );
        Ok(Some(Compaction {
            tokens_before,
            kept_items: self.conversation.len() - 1,
            summary,
        }))
    }

    /// One request without tools for the text a summarization `prompt` asks for, of at most
    /// `tokens` output tokens (fewer when the model or `--max-output-tokens` allows fewer). As in
    /// Scramjet, a branch summary is asked for without reasoning, and a summary cut off at the
    /// output token limit is kept. A reply without text is asked for again without reasoning.
    pub(super) fn summarize(
        &mut self,
        prompt: String,
        purpose: Purpose,
        tokens: u64,
        spent: &mut Spent,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Result<String, AgentError> {
        let info = self.info.clone();
        let effort = self.effort().map(str::to_owned);
        let model = self.config.model.clone();
        let asking = Summarizing {
            info: &info,
            max_output_tokens: self.config.max_output_tokens,
            cache_key: self.session.id(),
            effort: effort.as_deref(),
        };
        asking.summarize(prompt, purpose, tokens, &mut |request| {
            let reply = self.respond(request, purpose, ui, cancel)?;
            spent.add(&model, &reply);
            Ok(reply)
        })
    }

    /// Compacts as `/compact` without a focus does and shows the result as `/compact` does,
    /// saying why it ran. Returns whether there was anything to compact.
    pub(super) fn auto_compact(
        &mut self,
        reason: AutoCompaction,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Result<bool, AgentError> {
        match self.compact("", Some(reason), ui, cancel) {
            Ok(Some(compaction)) => {
                ui.compacted(&compaction, Some(reason));
                Ok(true)
            }
            Ok(None) => Ok(false),
            Err(AgentError::Cancelled) => Err(AgentError::Cancelled),
            Err(error) => Err(AgentError::CompactionFailed(Box::new(error))),
        }
    }

    /// As Scramjet's threshold check: compacts after a turn once the context passed the model's
    /// window minus the reserve. Without a known window, or with automatic compaction off, it
    /// does nothing.
    pub(super) fn compact_when_full(
        &mut self,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Result<(), AgentError> {
        let (Some(tokens), Some(window)) = (self.usage.context_tokens, self.info.window) else {
            return Ok(());
        };
        if self.full(tokens, window) {
            match self.auto_compact(AutoCompaction::Threshold, ui, cancel) {
                // As Claude Code, the conversation goes on uncompacted.
                Err(AgentError::CompactionFailed(error))
                    if matches!(*error, AgentError::Hook(_)) =>
                {
                    ui.compaction_failed(&error);
                }
                result => drop(result?),
            }
        }
        Ok(())
    }

    /// Whether automatic compaction is on and `tokens` of context fill a `window` (`should_compact`).
    fn full(&self, tokens: u64, window: u64) -> bool {
        let (reserve, _) = self.reserve_and_kept();
        self.config.compacting.automatic && should_compact(tokens, window, self.info.input, reserve)
    }

    /// The settings' `reserveTokens` and `keepRecentTokens` for the model's window (`Compacting::within`).
    pub(super) fn reserve_and_kept(&self) -> (u64, u64) {
        self.config.compacting.within(self.info.window)
    }

    /// As Scramjet counts the context: the last response's, if the current model gave it, and an
    /// estimate of the items added after it, such as tool output from a cancelled turn.
    pub(super) fn context_size(&self) -> Option<u64> {
        let tokens = self.usage.context_tokens?;
        let last = self
            .conversation
            .iter()
            .rposition(|item| item.get(PRODUCER).is_some())?;
        (self.conversation[last][PRODUCER].as_str())
            .is_some_and(|producer| self.produced(producer))
            .then(|| tokens + estimate(&self.conversation[last + 1..]))
    }

    /// As Scramjet's check before a new prompt, which catches a turn that ended without a reply.
    pub(super) fn compact_before_prompt(
        &mut self,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Result<(), AgentError> {
        match self.context_size() {
            Some(tokens) => self.compact_if_full(tokens, ui, cancel),
            None => Ok(()),
        }
    }

    /// Compacts when `tokens` fill the window; a failed compaction is shown, not returned.
    fn compact_if_full(
        &mut self,
        tokens: u64,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Result<(), AgentError> {
        let Some(window) = self.info.window else {
            return Ok(());
        };
        if !self.full(tokens, window) {
            return Ok(());
        }
        match self.auto_compact(AutoCompaction::Threshold, ui, cancel) {
            Err(AgentError::CompactionFailed(error)) => {
                let times = self.compaction_failed.map_or(0, |(_, times)| times);
                self.compaction_failed = Some((tokens, times + 1));
                ui.compaction_failed(&error);
                Ok(())
            }
            result => result.map(drop),
        }
    }

    /// Before each request of a turn, the threshold check: not every server refuses a prompt
    /// longer than its window (vLLM 0.34.0 shortens the reply instead). A local runtime may cut
    /// the prompt instead (Ollama 0.40.16 answers 200, keeps half its window and reports the
    /// tokens it kept), so neither an overflow error nor the reported usage shows it, and its
    /// request is measured by estimate too; elsewhere the reported context counts, else the
    /// estimate.
    pub(super) fn compact_within_turn(
        &mut self,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Result<(), AgentError> {
        let Some(window) = self.info.window else {
            return Ok(());
        };
        let tokens = match self.info.runtime {
            Some(_) => self.context_size().unwrap_or(0).max(self.request_tokens()),
            None => self.context_size().unwrap_or_else(|| self.request_tokens()),
        };
        // After a failure, each try costs a request: wait for the context to grow by a twentieth
        // of the window, and give up for the turn after a few.
        if let Some((failed_at, times)) = self.compaction_failed
            && (times >= COMPACTION_TRIES || tokens < failed_at + window / 20)
        {
            return Ok(());
        }
        self.compact_if_full(tokens, ui, cancel)
    }

    /// On a model a local runtime serves, makes `request` fit the window less the reserve for
    /// the reply when compaction could not: its largest tool outputs are cut to their start and
    /// end in this request only, the session keeping them whole; when the rest of the request
    /// leaves less room, half of what is left below the window, and when it fills the window,
    /// nothing is cut. When the request still passes the window, or outputs
    /// were cut, says so once per turn (`said`).
    pub(super) fn fit_for_runtime(
        &self,
        request: &mut Value,
        said: &mut bool,
        ui: &mut dyn AgentUi,
    ) {
        let (Some(runtime), Some(window)) = (self.info.runtime, self.info.window) else {
            return;
        };
        let (reserve, _) = self.reserve_and_kept();
        let target = window.saturating_sub(reserve);
        let mut tokens = request_estimate(request);
        let mut cut = 0;
        if tokens > target
            && let Some(input) = request["input"].as_array_mut()
        {
            let outputs: u64 = (input.iter())
                .filter(|item| item["type"] == "function_call_output")
                .map(|item| estimate(std::slice::from_ref(item)))
                .sum();
            let rest = tokens.saturating_sub(outputs);
            // When the rest leaves less than the reserve, the outputs take half what is left.
            let room = target
                .saturating_sub(rest)
                .max(window.saturating_sub(rest) / 2);
            if room > 0 {
                let note = |chars: usize| {
                    format!(
                        "\n[… {chars} characters cut here: the whole output does not fit {}'s \
                         {window}-token window. Ask for less at a time …]\n",
                        self.info.id
                    )
                };
                // At two characters a token: chars/4 undercounts output such as `seq`'s, whose digits
                // qwen3 takes one token each (live, such a request filled 12,224 of 12,288).
                cut = fit_outputs(input, room * 2, note);
                tokens = request_estimate(request);
            }
        }
        if *said {
            return;
        }
        if tokens > window {
            *said = true;
            let outcome = match runtime {
                super::local::Runtime::Ollama => {
                    "Ollama drops the conversation's start without saying so"
                }
                _ => "the runtime may refuse the request",
            };
            ui.notice(&format!(
                "The next request, about {tokens} tokens with the system prompt and tools, is \
                 past {}'s {window}-token window, and compaction cannot cut it further: \
                 {outcome}. Load the model with a larger window, or ask for less output",
                self.info.id
            ));
        } else if cut > 0 {
            *said = true;
            let outputs = if cut == 1 {
                "a tool output"
            } else {
                "tool outputs"
            };
            ui.notice(&format!(
                "Cut {outputs} in the middle for the next request to fit {}'s {window}-token \
                 window; the session keeps them whole",
                self.info.id
            ));
        }
    }

    /// The next request by estimate: its instructions, tools and conversation at chars/4.
    fn request_tokens(&self) -> u64 {
        let tools = serde_json::to_string(&self.tool_definitions()).unwrap_or_default();
        let base = (self.instructions().chars().count() + tools.chars().count()) as u64;
        base.div_ceil(4) + estimate(&self.conversation)
    }
}

#[cfg(test)]
mod tests;
