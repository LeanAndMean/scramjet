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
mod tests {
    use super::*;

    fn run(agent: &str, state: ChildState, items: Vec<ChildItem>) -> ChildRun {
        ChildRun {
            agent: agent.into(),
            source: "user".into(),
            model: "gpt-6-luna".into(),
            effort: Some("low".into()),
            task: "Look at the parser\nand say what breaks.".into(),
            state,
            items,
            usage: ChildUsage {
                turns: 3,
                input_tokens: 12_400,
                cached_input_tokens: 8_000,
                cache_write_tokens: 0,
                output_tokens: 950,
                cost: None,
            },
            responses: Vec::new(),
            warnings: Vec::new(),
            worktree: None,
            seconds: Some(4.25),
            started: None,
        }
    }

    fn call(name: &str, summary: &str) -> ChildItem {
        ran(name, summary, Some(false))
    }

    fn ran(name: &str, summary: &str, failed: Option<bool>) -> ChildItem {
        ChildItem::Call {
            name: name.into(),
            summary: summary.into(),
            failed,
            since: None,
        }
    }

    fn shown(children: &Children, full: bool) -> Vec<String> {
        let look = Look {
            width: 50,
            color: false,
            marked: false,
            full,
            hint: ", Ctrl+O to expand".to_owned(),
            design: Design::default(),
        };
        rows(children, &look, true)
    }

    fn single(run: ChildRun) -> Children {
        Children {
            mode: Delegation::Single,
            runs: vec![run],
        }
    }

    #[test]
    fn usage_is_said_in_words_with_the_cost_when_it_is_known() {
        let usage = ChildUsage {
            turns: 2,
            input_tokens: 12_400,
            cached_input_tokens: 8_000,
            cache_write_tokens: 2_400,
            output_tokens: 950,
            cost: Some(0.01234),
        };
        assert_eq!(
            usage_line(&usage, Some("claude-haiku-5-5")),
            "2 turns · 2.0k in · 950 out · 8.0k cached · 2.4k written to cache · $0.0123 · \
             claude-haiku-5-5"
        );
        let priced = |cost| ChildRun {
            usage: ChildUsage { cost, ..usage },
            ..run("scout", ChildState::Done, Vec::new())
        };
        let total = |runs| {
            let children = Children {
                mode: Delegation::Parallel,
                runs,
            };
            let rows = shown(&children, false);
            let at = rows
                .iter()
                .position(|row| row.starts_with("Total: "))
                .unwrap();
            rows[at..].join(" ")
        };
        assert_eq!(
            total(vec![priced(Some(0.01)), priced(Some(0.02))]),
            "Total: 4 turns · 4.0k in · 1.9k out · 16k cached · 4.8k written to cache · $0.0300"
        );
        // A child whose cost is not known leaves the total's out.
        assert!(!total(vec![priced(Some(0.01)), priced(None)]).contains('$'));
    }

    #[test]
    fn the_heading_names_the_agent_its_model_and_effort_or_how_far_several_got() {
        let done = run("scout", ChildState::Done, Vec::new());
        let heading = |mode, runs, summary| heading(&Children { mode, runs }, summary);
        assert_eq!(
            heading(Delegation::Single, vec![done.clone()], ""),
            ("scout".into(), "gpt-6-luna · low".into())
        );
        let unknown = ChildRun {
            model: String::new(),
            effort: None,
            ..done.clone()
        };
        assert_eq!(
            heading(Delegation::Single, vec![unknown], "").1,
            String::new()
        );
        let running = run("critic", ChildState::Running, Vec::new());
        let both = vec![done.clone(), running.clone()];
        assert_eq!(
            heading(Delegation::Parallel, both.clone(), ""),
            ("parallel".into(), "1 of 2 done".into())
        );
        assert_eq!(
            heading(Delegation::Parallel, vec![done.clone(), done.clone()], "").1,
            "2 tasks"
        );
        let chain = "chain (3 steps)\n1. scout one\n2. critic two\n3. scout three";
        assert_eq!(
            heading(Delegation::Chain, both, chain),
            ("chain".into(), "step 2 of 3".into())
        );
        let failed = ChildRun {
            state: ChildState::Failed {
                reason: None,
                message: "No".into(),
            },
            ..running
        };
        assert_eq!(
            heading(Delegation::Chain, vec![done.clone(), failed], chain).1,
            "stopped at step 2 of 3"
        );
        assert_eq!(
            heading(Delegation::Chain, vec![done; 3], chain).1,
            "3 steps"
        );
    }

    fn found() -> Vec<ChildItem> {
        vec![
            call("read", "src/parser.rs:1-40"),
            ChildItem::Text("First look.".into()),
            call("bash", "rg -n parse src\n| head"),
            ChildItem::Text(
                "**Tabs** break it.\nLine 2\nLine 3\nLine 4\nLine 5\nLine 6\nLine 7".into(),
            ),
        ]
    }

    #[test]
    fn a_child_shows_its_task_latest_calls_and_reply_until_expanded() {
        let mut items: Vec<ChildItem> = (1..=4).map(|n| call("ls", &format!("d{n}"))).collect();
        items.extend(found());
        let child = single(run("scout", ChildState::Done, items));
        assert_eq!(
            shown(&child, false),
            [
                "Look at the parser",
                "and say what breaks.",
                "",
                "  … 1 earlier call, Ctrl+O to expand",
                "  ✓ ls d2",
                "  ✓ ls d3",
                "  ✓ ls d4",
                "  ✓ read src/parser.rs:1-40",
                "  ✓ bash rg -n parse src",
                "",
                "**Tabs** break it.",
                "Line 2",
                "Line 3",
                "Line 4",
                "Line 5",
                "Line 6",
                "… (1 more line, Ctrl+O to expand)",
                "3 turns · 4.4k in · 950 out · 8.0k cached",
            ]
        );
        // Expanded: every call and the texts between them, then the whole reply.
        let rows = shown(&child, true);
        assert_eq!(
            rows[2..11],
            [
                "",
                "  ✓ ls d1",
                "  ✓ ls d2",
                "  ✓ ls d3",
                "  ✓ ls d4",
                "  ✓ read src/parser.rs:1-40",
                "First look.",
                "  ✓ bash rg -n parse src",
                ""
            ]
        );
        assert_eq!(rows[rows.len() - 2], "Line 7");
        let long = ChildRun {
            task: "1\n2\n3\n4\n5".into(),
            ..run("scout", ChildState::Done, Vec::new())
        };
        assert_eq!(
            shown(&single(long), false)[..4],
            ["1", "2", "3", "… (2 more lines, Ctrl+O to expand)"]
        );
    }

    #[test]
    fn a_failed_running_or_silent_child_says_so() {
        let mut failed = run(
            "scout",
            ChildState::Failed {
                reason: Some("aborted".into()),
                message: "Subagent was aborted".into(),
            },
            Vec::new(),
        );
        failed.warnings = vec!["write: left out".into()];
        failed.usage = ChildUsage::default();
        assert_eq!(
            shown(&single(failed.clone()), false),
            [
                "Look at the parser",
                "and say what breaks.",
                "Subagent was aborted",
                "Agent invocation warnings:",
                "- write: left out",
            ]
        );
        // What came before the failure follows it.
        failed.items = vec![
            ran("bash", "make", Some(true)),
            ChildItem::Text("Half done.".into()),
        ];
        assert_eq!(
            shown(&single(failed), false)[5..],
            ["", "Before it failed:", "  ✗ bash make", "", "Half done."]
        );
        let running = ChildRun {
            usage: ChildUsage::default(),
            ..run("scout", ChildState::Running, vec![ran("ls", ".", None)])
        };
        assert_eq!(shown(&single(running), false)[1..], ["", "  ○ ls ."]);
        // A provider's error body shows its message, and whole once results are.
        let mut busy = run(
            "scout",
            ChildState::Failed {
                reason: None,
                message: "provider: p/m: HTTP 503 Service Unavailable: \
                    {\"error\":{\"message\":\"Busy.\",\"type\":\"overloaded\"}}"
                    .into(),
            },
            Vec::new(),
        );
        busy.usage = ChildUsage::default();
        assert_eq!(
            shown(&single(busy.clone()), false)[2..],
            [
                "provider: p/m: HTTP 503 Service Unavailable: Busy.",
                "(overloaded)"
            ]
        );
        assert!(shown(&single(busy), true).concat().contains("{\"error\""));
        let silent = ChildRun {
            usage: ChildUsage::default(),
            ..run("scout", ChildState::Done, Vec::new())
        };
        assert_eq!(shown(&single(silent), false)[2..], ["", "No reply"]);
    }

    #[test]
    fn a_child_names_the_worktree_it_kept() {
        let note = "Worktree kept with 1 commits: /s/wt/a, branch worktree-a from 0123abcd.";
        let kept = ChildRun {
            worktree: Some(note.into()),
            usage: ChildUsage::default(),
            ..run(
                "writer",
                ChildState::Done,
                vec![ChildItem::Text("Done.".into())],
            )
        };
        let tail = [
            "Worktree kept with 1 commits: /s/wt/a, branch",
            "worktree-a from 0123abcd.",
        ];
        for full in [false, true] {
            assert_eq!(
                shown(&single(kept.clone()), full)[2..],
                ["", "Done.", "", tail[0], tail[1]]
            );
        }
        let chain = Children {
            mode: Delegation::Chain,
            runs: vec![run("scout", ChildState::Done, Vec::new()), kept],
        };
        // A chain's shared worktree shows once, under the step that ran last.
        for full in [false, true] {
            let rows = shown(&chain, full);
            let step = rows
                .iter()
                .position(|row| row.starts_with(" ─ ✓ 2. writer"));
            let at = rows.iter().position(|row| row.trim() == tail[0]);
            assert!(step < at && step.is_some(), "{rows:?}");
            assert_eq!(rows.iter().filter(|row| row.trim() == tail[0]).count(), 1);
        }
    }

    #[test]
    fn each_of_several_children_is_under_a_rule_with_its_latest_calls_live() {
        let unknown = ChildRun {
            source: "unknown".into(),
            model: String::new(),
            effort: None,
            usage: ChildUsage::default(),
            seconds: Some(0.01),
            started: None,
            task: "Do nothing".into(),
            ..run(
                "nope",
                ChildState::Failed {
                    reason: None,
                    message: "Unknown agent: \"nope\".".into(),
                },
                Vec::new(),
            )
        };
        let mut items = found();
        items.insert(0, call("ls", "."));
        items.push(ChildItem::Call {
            name: "grep".into(),
            summary: "parse src".into(),
            failed: None,
            since: Some(std::time::Instant::now() - std::time::Duration::from_secs(3)),
        });
        let running = ChildRun {
            seconds: None,
            started: Some(std::time::Instant::now() - std::time::Duration::from_secs(12)),
            usage: ChildUsage::default(),
            ..run("scout", ChildState::Running, items)
        };
        let waiting = ChildRun {
            agent: "critic".into(),
            seconds: None,
            started: None,
            usage: ChildUsage::default(),
            ..run("critic", ChildState::Waiting, Vec::new())
        };
        let parallel = Children {
            mode: Delegation::Parallel,
            runs: vec![running, unknown.clone(), waiting.clone()],
        };
        let look = Look {
            width: 50,
            color: false,
            marked: false,
            full: false,
            hint: ", Ctrl+O to expand".to_owned(),
            design: Design::default(),
        };
        // While it runs: the task's first line and the latest three calls, the running one
        // with its time; the texts between them, and the reply, only once expanded or ended.
        assert_eq!(
            rows(&parallel, &look, false),
            [
                " ─ ○ scout ─────────────── gpt-6-luna · low · 12s",
                "  Look at the parser",
                "    … 1 earlier call, Ctrl+O to expand",
                "    ✓ read src/parser.rs:1-40",
                "    ✓ bash rg -n parse src",
                "    ○ grep parse src  3s",
                "",
                " ─ ✗ nope ───────────────────────────────────────",
                "  Do nothing",
                "  Unknown agent: \"nope\".",
                "",
                " ─ · critic ────────── gpt-6-luna · low · waiting",
                "  Look at the parser",
            ]
        );
        let full = Look {
            full: true,
            ..look.clone()
        };
        let expanded = rows(&parallel, &full, false);
        assert!(
            expanded.contains(&"  First look.".to_owned()),
            "{expanded:?}"
        );
        assert!(
            expanded.contains(&"  and say what breaks.".to_owned()),
            "{expanded:?}"
        );
        // A chain's steps after the one that failed were not run.
        let chain = Children {
            mode: Delegation::Chain,
            runs: vec![
                run("scout", ChildState::Done, found()),
                ChildRun {
                    agent: "critic".into(),
                    ..unknown
                },
                waiting,
            ],
        };
        let rows = shown(&chain, false);
        assert_eq!(rows[0], " ─ ✓ 1. scout ─────────── gpt-6-luna · low · 4.2s");
        assert!(
            rows.contains(&" ─ ✗ 2. critic ──────────────────────────────────".to_owned()),
            "{rows:?}"
        );
        assert!(
            rows.contains(&" ─ · 3. critic ─────── gpt-6-luna · low · not run".to_owned()),
            "{rows:?}"
        );
        assert_eq!(heading(&chain, "").1, "stopped at step 2 of 3");
        // Narrow, the right is cut before the name is.
        let narrow = Look {
            width: 24,
            ..look.clone()
        };
        let rows = super::rows(&chain, &narrow, true);
        assert_eq!(rows[0], " ─ ✓ 1. scout ─ gpt-6-…");
        assert_eq!(
            activity(&parallel, 30),
            ["○ scout → grep parse src", "✗ nope", "· critic"]
        );
    }

    #[test]
    fn rows_are_styled_and_marked_for_the_full_screen() {
        let child = single(run("scout", ChildState::Done, found()));
        let look = Look {
            width: 12,
            color: true,
            marked: true,
            full: true,
            hint: String::new(),
            design: Design::default(),
        };
        let rows = rows(&child, &look, true);
        assert!(
            rows.iter()
                .any(|row| row.starts_with("  \x1b[32m✓\x1b[0m \x1b[1mread")),
            "{rows:?}"
        );
        // A wrapped row is marked as joined to the one before.
        assert!(
            rows.iter()
                .any(|row| row.contains(super::super::text::JOINED)),
            "{rows:?}"
        );
        assert!(
            rows.iter().any(|row| row.contains("\x1b[1mTabs\x1b[0m")),
            "{rows:?}"
        );
        // Each row of a wrapped note keeps its style.
        let kept = single(ChildRun {
            worktree: Some("Worktree kept with uncommitted changes".into()),
            ..run("scout", ChildState::Done, found())
        });
        let warning = Design::default().tone(WARNING).to_string();
        let kept = super::rows(&kept, &look, true);
        let noted: Vec<&String> = (kept.iter())
            .filter(|row| {
                ["Worktree", "kept", "uncommitted", "changes"]
                    .iter()
                    .any(|w| row.contains(w))
            })
            .collect();
        assert_eq!(noted.len(), 4, "{noted:?}");
        assert!(
            noted.iter().all(|row| row.starts_with(&warning)),
            "{noted:?}"
        );
    }
}
