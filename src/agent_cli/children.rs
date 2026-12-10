//! Shows the children of a `subagent` call under its heading, which names the agent with its
//! model and effort (`heading`): the task, the child's latest calls drawn as the look draws
//! calls, then its reply and its usage; everything once Ctrl+O expands results. Each of several
//! children is under a rule of its own, inset, every task listed from the call's start; a
//! chain's steps are numbered.

use super::design::{Design, Outcome};
use super::markdown::Markdown;
use super::style::{
    self, MUTED, SUBAGENT_DONE, SUBAGENT_FAILED, SUBAGENT_NAME, SUBAGENT_RUNNING, Style,
    TOOL_FAILED, TOOL_NAME, TOOL_OUTPUT, WARNING,
};
use super::text::{Wrap, clip, columns, printable, visible};
use scramjet::agent::{ChildItem, ChildRun, ChildState, ChildUsage, Children, Delegation};

/// Calls shown of a child while results are cut, alone or among several.
const CALLS: usize = 5;
const CALLS_AMONG: usize = 3;
/// Columns the body of each of several children is inset by.
const INSET: usize = 2;
/// Rows shown of a task, and of a reply, while results are cut.
const TASK_LINES: usize = 3;
const REPLY_LINES: usize = 6;

/// How the rows are laid out: `width` columns, styled with `color`, wrapped lines marked for the
/// full screen's copy with `marked`, everything shown with `full`, and `hint` ending the notes
/// about what is left out.
#[derive(Clone)]
pub(super) struct Look {
    pub(super) width: usize,
    pub(super) color: bool,
    pub(super) marked: bool,
    pub(super) full: bool,
    pub(super) hint: String,
    /// The look, which may take the hue out of the glyphs.
    pub(super) design: Design,
}

/// The title of a `subagent` call's heading and what its right shows, muted, before the time:
/// one agent's name with its model and effort, else `parallel` or `chain` and how far they
/// got. `summary` is the call's (`subagent::summary`), whose first line counts a chain's steps.
pub(super) fn heading(children: &Children, summary: &str) -> (String, String) {
    let runs = &children.runs;
    let ended =
        (runs.iter()).filter(|run| !matches!(run.state, ChildState::Running | ChildState::Waiting));
    let ended = ended.count();
    let started = (runs.iter()).filter(|run| run.state != ChildState::Waiting);
    let started = started.count();
    match (children.mode, &runs[..]) {
        (Delegation::Single, [run]) => (visible(&run.agent), model(run)),
        (Delegation::Chain, _) => {
            let first = summary.lines().next().unwrap_or_default();
            let total = (first
                .strip_prefix("chain (")
                .and_then(|rest| rest.split(' ').next()))
            .and_then(|count| count.parse().ok())
            .unwrap_or(runs.len())
            .max(runs.len());
            let failed =
                (runs.iter()).position(|run| matches!(run.state, ChildState::Failed { .. }));
            let status = match (failed, ended == runs.len()) {
                (Some(at), _) => format!("stopped at step {} of {total}", at + 1),
                (None, true) if runs.len() == total => format!("{total} steps"),
                (None, _) => format!("step {} of {total}", started.max(1)),
            };
            ("chain".to_owned(), status)
        }
        (_, runs) => {
            let status = match ended == runs.len() {
                true => format!("{} tasks", runs.len()),
                false => format!("{ended} of {} done", runs.len()),
            };
            ("parallel".to_owned(), status)
        }
    }
}

/// A child's model and effort, as its heading shows them.
fn model(run: &ChildRun) -> String {
    let parts = [
        Some(visible(&run.model)),
        run.effort.as_deref().map(visible),
    ];
    let parts: Vec<String> = parts
        .into_iter()
        .flatten()
        .filter(|p| !p.is_empty())
        .collect();
    parts.join(" · ")
}

/// How long `seconds` is, as a call's heading says it.
fn took(seconds: f64) -> String {
    match seconds {
        ..60.0 => format!("{seconds:.1}s"),
        _ => {
            let whole = seconds.round() as u64;
            format!("{}m {}s", whole / 60, whole % 60)
        }
    }
}

/// The rows showing `children`, running or, once the call `ended`, how they went.
pub(super) fn rows(children: &Children, look: &Look, ended: bool) -> Vec<String> {
    let mut rows = Rows {
        look,
        rows: Vec::new(),
        ended,
    };
    match (children.mode, &children.runs[..]) {
        (_, []) => {}
        (Delegation::Single, [run]) => rows.body(run, CALLS, false),
        (mode, runs) => rows.several(mode, runs),
    }
    rows.rows
}

/// One line per child, for the lines above the status line of printed output: how it is going
/// and what it did last.
pub(super) fn activity(children: &Children, width: usize) -> Vec<String> {
    let lines = children.runs.iter().map(|run| {
        let last = match run.items.last() {
            Some(ChildItem::Call { name, summary, .. }) => format!("→ {}", call(name, summary)),
            Some(ChildItem::Text(text)) => text.lines().next().unwrap_or_default().to_owned(),
            None => String::new(),
        };
        let line = format!("{} {} {last}", icon(&run.state).0, run.agent);
        clip(&printable(line.trim_end()), width)
    });
    lines.collect()
}

struct Rows<'a> {
    look: &'a Look,
    rows: Vec<String>,
    /// The call ended: a task never started was not run.
    ended: bool,
}

impl Rows<'_> {
    fn paint(&self, style: Style, text: &str) -> String {
        match self.look.color && !text.is_empty() {
            true => format!("{}{text}{}", self.look.design.tone(style), style::RESET),
            false => text.to_owned(),
        }
    }

    /// Each line of `text`, wrapped, each row in `style` (none when `None`); while results are
    /// cut, at most `limit` rows, then a note of how many more lines there are.
    fn text(&mut self, style: Option<Style>, text: &str, limit: Option<usize>) {
        let lines: Vec<String> = visible(text.trim_end())
            .lines()
            .map(str::to_owned)
            .collect();
        let mut shown = 0;
        for (index, line) in lines.iter().enumerate() {
            let mut wrap = Wrap::new(self.look.width).marking(self.look.marked);
            let rows = wrap.push(line) + &wrap.finish();
            for row in rows.split('\n') {
                if limit.is_some_and(|limit| shown == limit) && !self.look.full {
                    return self.more(lines.len() - index);
                }
                let row = match style {
                    Some(style) => self.paint(style, row),
                    None => row.to_owned(),
                };
                self.rows.push(row);
                shown += 1;
            }
        }
    }

    /// The note that `count` more lines are left out.
    fn more(&mut self, count: usize) {
        let lines = if count == 1 { "line" } else { "lines" };
        let note = format!("… ({count} more {lines}{})", self.look.hint);
        self.clipped(MUTED, &note);
    }

    /// One row, cut to the width.
    fn clipped(&mut self, style: Style, text: &str) {
        let row = self.paint(style, &clip(&printable(text), self.look.width));
        self.rows.push(row);
    }

    /// A blank row, unless the rows are empty or end with one.
    fn blank(&mut self) {
        if self.rows.last().is_some_and(|row| !row.is_empty()) {
            self.rows.push(String::new());
        }
    }

    /// A child's call as the look draws one: how it went, its name and what it acts on, indented.
    fn call(
        &mut self,
        run: &ChildRun,
        (name, summary): (&str, &str),
        failed: Option<bool>,
        since: Option<std::time::Instant>,
    ) {
        let (glyph, glyph_style) = match failed {
            Some(false) => (Outcome::Done.glyph(), Outcome::Done.style()),
            Some(true) => (Outcome::Failed.glyph(), Outcome::Failed.style()),
            None if run.state == ChildState::Running => {
                (Outcome::Running.glyph(), Outcome::Running.style())
            }
            // Saved before calls' outcomes were.
            None => ('·', MUTED),
        };
        let first = printable(summary.lines().next().unwrap_or_default());
        let mut row = format!(
            "  {} {} {first}",
            self.paint(glyph_style, &glyph.to_string()),
            self.paint(TOOL_NAME, &printable(name)),
        );
        row.truncate(row.trim_end().len());
        // A running call's time, a second at a time, as a running call's heading shows it.
        let seconds = since.map(|since| since.elapsed().as_secs());
        let time = (seconds.filter(|s| *s >= 1 && run.state == ChildState::Running))
            .map(|seconds| format!(" {}", super::terminal::elapsed(seconds)));
        match time {
            Some(time) => {
                let room = self.look.width.saturating_sub(columns(&time));
                let row = clip(&row, room) + &self.paint(MUTED, &time);
                self.rows.push(row);
            }
            None => self.rows.push(clip(&row, self.look.width)),
        }
    }

    /// The child's reply, rendered as a reply is; its first rows while results are cut.
    fn reply(&mut self, text: &str) {
        let mut markdown =
            Markdown::new(self.look.color, "", self.look.width).marking(self.look.marked);
        let text = markdown.push(visible(text).trim_end()) + &markdown.finish();
        let mut wrap = Wrap::new(self.look.width)
            .marking(self.look.marked)
            .keeping_gutters();
        let text = wrap.push(&text) + &wrap.finish();
        let rows: Vec<&str> = text.split('\n').collect();
        let shown = match self.look.full {
            true => rows.len(),
            false => rows.len().min(REPLY_LINES),
        };
        self.rows
            .extend(rows[..shown].iter().map(|row| row.to_string()));
        if shown < rows.len() {
            self.more(rows.len() - shown);
        }
    }

    /// Under its heading: the task once, how it failed, the latest `latest` calls, the reply
    /// and the usage; `among` several, no row between the task and the calls. A task not yet
    /// ended shows its first line.
    fn body(&mut self, run: &ChildRun, latest: usize, among: bool) {
        match run.state {
            ChildState::Running | ChildState::Waiting if !self.look.full => {
                let first = run.task.trim().lines().next().unwrap_or_default();
                let first = clip(&printable(&visible(first)), self.look.width);
                self.rows.push(first);
            }
            _ => self.text(None, &run.task, Some(TASK_LINES)),
        }
        let failure = match &run.state {
            ChildState::Failed { message, .. } => Some(message.trim()),
            _ => None,
        };
        if let Some(message) = failure {
            let message = match self.look.full {
                true => message.into(),
                false => super::provider_error::readable(message),
            };
            self.text(Some(TOOL_FAILED), &message, None);
        }
        if !run.warnings.is_empty() {
            let mut text = "Agent invocation warnings:".to_owned();
            for warning in &run.warnings {
                text += &format!("\n- {warning}");
            }
            self.text(Some(WARNING), &text, None);
        }
        // A text while it runs comes between calls, shown only with everything.
        let going = matches!(run.state, ChildState::Running | ChildState::Waiting);
        let reply = (run.output())
            .filter(|reply| Some(reply.trim()) != failure && !(going && !self.look.full));
        let reply_at = (run.items.iter()).rposition(|item| matches!(item, ChildItem::Text(_)));
        let calls = run
            .items
            .iter()
            .enumerate()
            .filter(|(index, item)| match item {
                ChildItem::Call { .. } => true,
                ChildItem::Text(_) => self.look.full && Some(*index) != reply_at,
            });
        let calls: Vec<_> = calls.map(|(_, item)| item).collect();
        let before = failure.is_some() && (reply.is_some() || !calls.is_empty());
        if before {
            self.blank();
            self.clipped(MUTED, "Before it failed:");
        }
        if !calls.is_empty() {
            if !before && !among {
                self.blank();
            }
            let count = calls
                .iter()
                .filter(|item| matches!(item, ChildItem::Call { .. }));
            let skipped = match self.look.full {
                true => 0,
                false => count.count().saturating_sub(latest),
            };
            if skipped > 0 {
                let what = if skipped == 1 { "call" } else { "calls" };
                let note = format!("  … {skipped} earlier {what}{}", self.look.hint);
                self.clipped(MUTED, &note);
            }
            for item in &calls[skipped..] {
                match item {
                    ChildItem::Call {
                        name,
                        summary,
                        failed,
                        since,
                    } => self.call(run, (name, summary), *failed, *since),
                    ChildItem::Text(text) => self.text(Some(TOOL_OUTPUT), text, None),
                }
            }
        }
        match reply {
            Some(reply) => {
                if !before || !calls.is_empty() {
                    self.blank();
                }
                self.reply(reply);
            }
            None if failure.is_none() && run.state == ChildState::Done => {
                self.blank();
                self.clipped(MUTED, "No reply");
            }
            None => {}
        }
        if let Some(note) = &run.worktree {
            self.blank();
            self.text(Some(WARNING), note, None);
        }
        let usage = usage_line(&run.usage, None);
        self.text(Some(MUTED), &usage, None);
    }

    /// A child's heading among several, a rule inset a column at each side: how it went, its
    /// step's number in a chain, its name, and at the right, muted, its model, effort and time,
    /// or that it waits.
    fn child_heading(&mut self, run: &ChildRun, step: Option<usize>) {
        let (glyph, glyph_style) = match (&run.state, self.ended) {
            (ChildState::Waiting, _) => ("·", MUTED),
            (state, _) => icon(state),
        };
        let number = step.map_or(String::new(), |step| format!("{step}. "));
        let mut right = vec![model(run)];
        right.push(match (&run.state, run.seconds) {
            (ChildState::Waiting, _) if self.ended => "not run".to_owned(),
            (ChildState::Waiting, _) => "waiting".to_owned(),
            (_, Some(seconds)) if seconds >= 1.0 => took(seconds),
            // A running child's time, a second at a time, as its running calls show theirs.
            (ChildState::Running, None) => (run.started)
                .map(|at| super::terminal::elapsed(at.elapsed().as_secs()))
                .map_or(String::new(), |time| time.trim_start().to_owned()),
            _ => String::new(),
        });
        right.retain(|part| !part.is_empty());
        let right = right.join(" · ");
        let name = visible(&run.agent);
        let left = 5 + columns(&number) + columns(&name);
        let room = self.look.width.saturating_sub(1);
        let right = match right.is_empty() {
            true => String::new(),
            false => clip(&right, room.saturating_sub(left + 3)),
        };
        let fill = room.saturating_sub(left + 1 + columns(&right) + (!right.is_empty()) as usize);
        let mut row = format!(
            " {} {} {number}{} {}",
            self.paint(MUTED, "─"),
            self.paint(glyph_style, glyph),
            self.paint(SUBAGENT_NAME, &name),
            self.paint(MUTED, &"─".repeat(fill.max(1))),
        );
        if !right.is_empty() {
            row += &format!(" {}", self.paint(MUTED, &right));
        }
        self.rows.push(clip(&row, self.look.width));
    }

    /// Each child under its heading, its body inset, then their usage in all.
    fn several(&mut self, mode: Delegation, runs: &[ChildRun]) {
        let mut total = ChildUsage {
            cost: Some(0.0),
            ..ChildUsage::default()
        };
        let look = Look {
            width: self.look.width.saturating_sub(INSET).max(10),
            hint: self.look.hint.clone(),
            ..*self.look
        };
        for (index, run) in runs.iter().enumerate() {
            total.turns += run.usage.turns;
            total.input_tokens += run.usage.input_tokens;
            total.cached_input_tokens += run.usage.cached_input_tokens;
            total.cache_write_tokens += run.usage.cache_write_tokens;
            total.output_tokens += run.usage.output_tokens;
            total.cost = match (total.cost, run.usage.cost) {
                (Some(total), Some(cost)) => Some(total + cost),
                (total, _) if run.usage.turns == 0 => total,
                _ => None,
            };
            let step = (mode == Delegation::Chain).then_some(index + 1);
            self.blank();
            self.child_heading(run, step);
            let mut body = Rows {
                look: &look,
                rows: Vec::new(),
                ended: self.ended,
            };
            body.body(run, CALLS_AMONG, true);
            let inset = " ".repeat(INSET);
            let rows = body.rows.into_iter().map(|row| match row.is_empty() {
                true => row,
                false => format!("{inset}{row}"),
            });
            self.rows.extend(rows);
        }
        let usage = usage_line(&total, None);
        if !usage.is_empty() && runs.len() > 1 {
            self.blank();
            self.text(Some(MUTED), &format!("Total: {usage}"), None);
        }
    }
}

/// The glyph showing how a child is going, and its style.
pub(super) fn icon(state: &ChildState) -> (&'static str, Style) {
    match state {
        ChildState::Waiting => ("·", MUTED),
        ChildState::Running => ("○", SUBAGENT_RUNNING),
        ChildState::Done => ("✓", SUBAGENT_DONE),
        ChildState::Failed { .. } => ("✗", SUBAGENT_FAILED),
    }
}

/// A child's tool call as Scramjet lists it: a command after `$`, else the tool's name and what
/// it acts on; only the first line.
pub(super) fn call(name: &str, summary: &str) -> String {
    let first = summary.lines().next().unwrap_or_default();
    match name {
        "bash" => format!("$ {first}"),
        name => format!("{name} {first}"),
    }
}

/// What a child used, in words: its turns, input neither read from the cache nor written to
/// it, output, cache reads and writes, the cost when it is known, and `model`.
pub(super) fn usage_line(usage: &ChildUsage, model: Option<&str>) -> String {
    let count = super::terminal::tokens;
    let mut parts = Vec::new();
    if usage.turns > 0 {
        let plural = if usage.turns > 1 { "s" } else { "" };
        parts.push(format!("{} turn{plural}", usage.turns));
    }
    let cache = usage.cached_input_tokens + usage.cache_write_tokens;
    let uncached = usage.input_tokens.saturating_sub(cache);
    if uncached > 0 {
        parts.push(format!("{} in", count(uncached)));
    }
    if usage.output_tokens > 0 {
        parts.push(format!("{} out", count(usage.output_tokens)));
    }
    if usage.cached_input_tokens > 0 {
        parts.push(format!("{} cached", count(usage.cached_input_tokens)));
    }
    if usage.cache_write_tokens > 0 {
        parts.push(format!(
            "{} written to cache",
            count(usage.cache_write_tokens)
        ));
    }
    if let Some(cost) = usage.cost.filter(|cost| *cost > 0.0) {
        parts.push(format!("${cost:.4}"));
    }
    parts.extend(model.map(str::to_owned));
    parts.join(" · ")
}

#[cfg(test)]
mod tests;
