//! The agent's display calls, kept as events: the full screen keeps the conversation so, and
//! renders it again from them at its width.

use super::banner::Opening;
use super::design::Outcome;
use super::style::Style;
use super::terminal::Terminal;
use scramjet::agent::{
    AgentUi, Answer, AutoCompaction, Children, CompactRead, Compaction, Purpose, StreamProgress,
    ToolDetail, UserCommand,
};
use std::time::{Duration, Instant};

/// A display call, and what the session says between turns (`Text`).
pub(super) enum Event {
    Waiting(Purpose),
    Progress(StreamProgress),
    Retrying(String, u32, u32, Duration),
    /// A request waits out the provider's Retry-After for this long.
    Cooling(Duration),
    Assistant(String),
    ToolCall(String, String, Option<CompactRead>),
    /// Since when.
    ToolRunning(Instant),
    ToolOutput(String),
    /// The children of a running `subagent` call, as they are now.
    Subagents(Children),
    /// A tool's result, and when it came.
    ToolResult(String, String, Option<ToolDetail>, bool, Instant),
    /// The calls of a reply that run at the same time, each with its events.
    Calls(Vec<Vec<Event>>),
    /// A command the user runs with `!` (true) or `!!` starts.
    CommandStarted(String, bool),
    CommandResult(UserCommand),
    /// A turn that ran calls finished, after working this long.
    Worked(Duration),
    /// A turn stopped before its end: cancelled (`None`), or failed with the error.
    Stopped(Option<String>),
    Compacted(Compaction, Option<AutoCompaction>),
    CompactionFailed(String),
    UserPrompt(String),
    /// A command's prompt as typed, and the text it sent.
    CommandPrompt(String, String),
    /// The prompt shown last as typed (`UserPrompt`) sent this text: it becomes a
    /// `CommandPrompt`. Never kept.
    Sent(String, String),
    CompactionSummary(String),
    BranchSummary(String),
    /// The call waits for the user's approval, asked in a dialog.
    Approving,
    Approval(Answer),
    Question(String),
    Notice(String),
    NextStep(String),
    /// A message of the session's own, such as a command's result, styled but not wrapped.
    Text(String),
    /// One in a style, which takes the theme it is shown in.
    Styled(Style, String),
    /// One then the address of a page, which the full screen makes a link to it.
    Page(String, String),
    /// The banner a session starts with.
    Banner(Box<Opening>),
    /// A session before this one in its chain.
    Earlier(Box<Earlier>),
}

/// A session before the current one in its chain, shown in a block above its conversation:
/// what ran in it and how it ended, and its conversation while it is open.
pub(super) struct Earlier {
    /// Tells it from the chain's other sessions shown, as a click on its heading names it.
    pub(super) id: usize,
    pub(super) open: bool,
    pub(super) heading: String,
    pub(super) summary: Option<String>,
    pub(super) events: Vec<Event>,
}

/// Shows `event` on `ui` as it showed when it happened.
pub(super) fn replay(event: &Event, ui: &mut Terminal) {
    match event {
        Event::Waiting(purpose) => ui.waiting(*purpose),
        Event::Progress(update) => ui.progress(update),
        Event::Retrying(error, attempt, retries, delay) => {
            ui.retrying(error, *attempt, *retries, *delay)
        }
        Event::Cooling(delay) => ui.cooling(*delay),
        Event::Assistant(text) => ui.assistant(text),
        Event::ToolCall(name, summary, compact) => ui.tool_call(name, summary, compact.as_ref()),
        Event::ToolRunning(since) => ui.tool_running(*since),
        Event::ToolOutput(_) | Event::Subagents(_) => {}
        Event::ToolResult(name, output, detail, failed, at) => {
            ui.tool_ended(name, output, detail.as_ref(), *failed, *at)
        }
        // In call order, each as far as it got, a running one's output or children under it.
        Event::Calls(calls) => {
            let started: Vec<_> = calls.iter().filter(|events| !events.is_empty()).collect();
            for (index, events) in started.iter().enumerate() {
                for event in *events {
                    replay(event, ui);
                }
                if !ended(events) {
                    running(events.last(), ui);
                    // As a result's block ends, but the part's end gives the last its blank line.
                    if index + 1 < started.len() {
                        ui.blank_line();
                    }
                }
            }
        }
        Event::CommandStarted(command, include) => ui.command_started(command, *include),
        Event::CommandResult(ran) => ui.command_result(ran),
        Event::Stopped(error) => ui.stopped(error.as_deref()),
        Event::Worked(took) => ui.worked(*took),
        Event::Compacted(compaction, automatic) => ui.compacted(compaction, *automatic),
        Event::CompactionFailed(error) => ui.compaction_error(error),
        Event::UserPrompt(prompt) => ui.user_prompt(prompt),
        Event::CommandPrompt(typed, sent) => ui.command_prompt(typed, sent),
        Event::Sent(..) => {}
        Event::CompactionSummary(summary) => ui.compaction_summary(summary),
        Event::BranchSummary(summary) => ui.branch_summary(summary),
        Event::Approving => {}
        Event::Approval(answer) => ui.approval(*answer),
        Event::Question(message) => ui.question(message),
        Event::Notice(text) => ui.notice(text),
        Event::NextStep(record) => ui.next_step(record),
        Event::Text(text) => ui.said(text),
        Event::Page(text, page) => ui.said_page(text, page),
        Event::Styled(style, text) => {
            let text = ui.styled(*style, text);
            ui.said(&text)
        }
        Event::Banner(opening) => ui.banner(opening),
        Event::Earlier(earlier) => ui.earlier(earlier),
    }
}

/// How each call among `events` went, in the order `replay` shows them: done or failed once
/// its result came, with how long it ran, else still running, for as long as it has by `now`.
pub(super) fn outcomes(events: &[Event], now: Instant) -> Vec<(Outcome, Option<Duration>)> {
    let mut found = Vec::new();
    scan(events, now, None, &mut found);
    found.into_iter().map(|(_, outcome)| outcome).collect()
}

/// The whole seconds each call among `events` still running has run by `now`, and the event
/// the first is in; `None` while none runs.
pub(super) fn clock(events: &[Event], now: Instant) -> Option<(usize, Vec<u64>)> {
    let mut found = Vec::new();
    scan(events, now, None, &mut found);
    let mut running = found.into_iter().filter_map(|(at, outcome)| match outcome {
        (Outcome::Running, Some(took)) => Some((at, took.as_secs())),
        _ => None,
    });
    let (first, seconds) = running.next()?;
    Some((
        first,
        [seconds]
            .into_iter()
            .chain(running.map(|(_, s)| s))
            .collect(),
    ))
}

/// Each call's outcome, with the event of `events` it is in, or `top` for calls nested in it.
fn scan(
    events: &[Event],
    now: Instant,
    top: Option<usize>,
    found: &mut Vec<(usize, (Outcome, Option<Duration>))>,
) {
    for (index, event) in events.iter().enumerate() {
        let at = top.unwrap_or(index);
        match event {
            Event::ToolCall(..) => {
                let rest = &events[index + 1..];
                let end = (rest
                    .iter()
                    .position(|event| matches!(event, Event::ToolCall(..))))
                .unwrap_or(rest.len());
                let mut since = None;
                let mut outcome = None;
                for event in &rest[..end] {
                    match event {
                        Event::ToolRunning(at) => since = Some(*at),
                        Event::ToolResult(_, _, _, failed, at) => {
                            let took = since.map(|since| at.saturating_duration_since(since));
                            outcome = Some(match failed {
                                true => (Outcome::Failed, took),
                                false => (Outcome::Done, took),
                            });
                            break;
                        }
                        _ => {}
                    }
                }
                let running = || {
                    let took = since.map(|since| now.saturating_duration_since(since));
                    (Outcome::Running, took)
                };
                found.push((at, outcome.unwrap_or_else(running)));
            }
            Event::Calls(calls) => calls
                .iter()
                .for_each(|call| scan(call, now, Some(at), found)),
            _ => {}
        }
    }
}

/// The children of each `subagent` call among `events` as they are shown last, in the order of
/// `outcomes`, `None` for other calls: its heading names them before they show.
pub(super) fn delegated(events: &[Event]) -> Vec<Option<Children>> {
    let mut found = Vec::new();
    delegations(events, &mut found);
    found
}

fn delegations(events: &[Event], found: &mut Vec<Option<Children>>) {
    for (index, event) in events.iter().enumerate() {
        match event {
            Event::ToolCall(..) => {
                let rest = &events[index + 1..];
                let end = (rest.iter())
                    .position(|event| matches!(event, Event::ToolCall(..)))
                    .unwrap_or(rest.len());
                let shown = rest[..end].iter().rev().find_map(|event| match event {
                    Event::ToolResult(_, _, Some(ToolDetail::Subagents(children)), ..)
                    | Event::Subagents(children) => Some(children.clone()),
                    _ => None,
                });
                found.push(shown);
            }
            Event::Calls(calls) => calls.iter().for_each(|call| delegations(call, found)),
            _ => {}
        }
    }
}

/// Whether the events of a call include its result.
pub(super) fn ended(events: &[Event]) -> bool {
    events
        .iter()
        .any(|event| matches!(event, Event::ToolResult(..)))
}

/// What a tool or command still running shows, when `last` is its latest event: its output so
/// far, or its children.
pub(super) fn running(last: Option<&Event>, ui: &mut Terminal) {
    match last {
        Some(Event::ToolOutput(output)) => ui.running_output(output),
        Some(Event::CommandStarted(..) | Event::ToolCall(..) | Event::ToolRunning(_)) => {
            ui.running_output("")
        }
        Some(Event::Subagents(shown)) => ui.running_subagents(shown),
        Some(Event::Question(_) | Event::Approval(..)) => ui.asking(),
        Some(Event::Approving) => ui.approving(),
        _ => {}
    }
}
