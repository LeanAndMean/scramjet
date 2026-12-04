//! Drawing a frame: the conversation's lines in view with the scrollbar, and the dock under
//! it: the status line with what the agent does, queued messages, the prompt or a dialog, and
//! the footer.

use super::transcript::Look;
use super::{ALLOW, App, Open, Shown};
use crate::agent_cli::bottom::{self, Bottom, Pads};
use crate::agent_cli::design;
use crate::agent_cli::editor::{Draft, Note, terminal_size};
use crate::agent_cli::keymap::{self, Binding};
use crate::agent_cli::record::Event;
use crate::agent_cli::selection::{self, Line};
use crate::agent_cli::settings::{Layout, scramjet_level};
use crate::agent_cli::style::{self, Band};
use crate::agent_cli::terminal::{COOLING, elapsed, retrying, spinner, waiting_for};
use crate::agent_cli::text::{Wrap, clip, columns, one_line, visible};
use scramjet::agent::{Purpose, StreamProgress};
use std::{
    fmt::Write as _,
    io::{self, Write},
    sync::{PoisonError, atomic::Ordering},
    time::{Duration, Instant},
};

/// What the agent does now, as the status line says it.
pub(super) struct Activity {
    pub(super) what: String,
    since: Instant,
    /// Shows the seconds left of this wait instead of the elapsed seconds.
    pub(super) countdown: Option<Duration>,
    /// What Escape does meanwhile, as Scramjet's status says: `interrupt` or `cancel`; `None`
    /// while the turn waits for the user's answer, when no spinner turns either.
    escape: Option<&'static str>,
}

impl Activity {
    /// Part of a turn, which Escape interrupts.
    pub(super) fn new(what: impl Into<String>) -> Self {
        Self {
            what: what.into(),
            since: Instant::now(),
            countdown: None,
            escape: Some("interrupt"),
        }
    }
    /// A summary or a wait to retry, which Escape cancels.
    fn cancellable(what: impl Into<String>) -> Self {
        Self {
            escape: Some("cancel"),
            ..Self::new(what)
        }
    }
    /// The turn waits for the user to answer a question.
    pub(super) fn asking() -> Self {
        Self {
            escape: None,
            ..Self::new("Waiting for you")
        }
    }
    pub(super) fn asks(&self) -> bool {
        self.escape.is_none()
    }
    /// What the status line says once `event` happened, if that changes it.
    pub(super) fn after(event: &Event) -> Option<Self> {
        Some(match event {
            Event::Waiting(Purpose::Reply) => Self::new(waiting_for(Purpose::Reply)),
            Event::Waiting(purpose) => Self::cancellable(waiting_for(*purpose)),
            Event::Progress(StreamProgress::Reasoning(_)) => Self::new("Thinking"),
            Event::Progress(StreamProgress::Text(_)) => Self::new("Responding"),
            Event::Progress(StreamProgress::Call(name)) => Self::new(format!("Preparing {name}")),
            Event::ToolRunning(since) => Self {
                since: *since,
                ..Self::new("Running")
            },
            Event::CommandStarted(..) => Self::new("Running"),
            Event::ToolResult(..) | Event::CommandResult(..) => Self::new("Working"),
            Event::Retrying(_, attempt, retries, delay) => Self {
                countdown: Some(*delay),
                ..Self::cancellable(retrying(*attempt, *retries))
            },
            Event::Cooling(delay) => Self {
                countdown: Some(*delay),
                ..Self::cancellable(COOLING)
            },
            _ => return None,
        })
    }
    /// The status line's text, with what Escape does when `escape` says it does that now.
    fn line(&self, escape: bool) -> String {
        let hint = (self.escape.filter(|_| escape))
            .and_then(|does| {
                keymap::key(Binding::Interrupt).map(|key| format!(" ({key} to {does})"))
            })
            .unwrap_or_default();
        match self.countdown {
            Some(wait) => {
                let left = wait.saturating_sub(self.since.elapsed()).as_secs_f64();
                format!("{} {}s{hint}", self.what, left.ceil())
            }
            None => format!(
                "{}{}{hint}",
                self.what,
                elapsed(self.since.elapsed().as_secs())
            ),
        }
    }
    /// The status line's text after the spinner, while the agent works.
    fn shown(&self, escape: bool) -> String {
        let color = match self.countdown {
            Some(_) => style::SPINNER_RETRYING,
            None => style::SPINNER,
        };
        match self.escape {
            // Out of the status line's dim style, as Scramjet's accent color shows it.
            Some(_) => format!(
                "{}{}{} {}",
                style::RESET,
                spinner(color),
                style::STATUS,
                self.line(escape)
            ),
            None => self.line(escape),
        }
    }
}

/// Where an editor's rows are on screen, for the mouse to place its cursor by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Area {
    /// The dock's row and the screen's column where the first row shown starts.
    pub(super) at: (usize, usize),
    /// How many of the draft's rows show, and the first of them.
    pub(super) rows: usize,
    pub(super) top: usize,
    /// The width they were wrapped to.
    pub(super) width: usize,
}

/// The prompt's rows, at most the `layout`'s share of `room` around the cursor, then its
/// completion list; where the cursor is in them, how many of the draft's rows are hidden
/// above and below, and where the draft's rows are in them. With `spelled`, misspelled words
/// are marked.
fn prompt_rows(
    draft: &Draft,
    (width, room): (usize, usize),
    layout: Layout,
    spelled: bool,
) -> (Vec<String>, (usize, usize), (usize, usize), Area) {
    let (text, row, column) = draft.rows(width, spelled);
    let most = (room * layout.editor_share / 100).max(1);
    draft.shown(most);
    let shown = most.min(text.len());
    let top = draft.view_top(row, shown, text.len());
    let mut rows = text[top..top + shown].to_vec();
    rows.extend(draft.completion_rows(width, layout.completion_rows));
    let hidden = (top, text.len() - top - shown);
    let area = Area {
        at: (0, 0),
        rows: shown,
        top,
        width,
    };
    (rows, (row - top, column), hidden, area)
}

/// What the dock shows in the prompt's place, or the prompt, each row in at most `width - 1`
/// columns of the width it was made for.
struct Held {
    /// A dialog's title, over its rows.
    title: Option<String>,
    rows: Vec<String>,
    /// Where the cursor is in `rows`.
    cursor: Option<(usize, usize)>,
    /// For the prompt, its border's style and how many of its rows are hidden above and below.
    prompt: Option<(style::Style, (usize, usize))>,
    /// The style of the rule under a dialog.
    rule: style::Style,
    /// Whether `rows` are a draft's, the first with the editor's `> `.
    typed: bool,
    /// Where the draft's rows are in `rows`.
    area: Option<Area>,
}

/// The prompt's rule, `width` columns of it, saying how many of the draft's rows are hidden
/// past it (`↑` above, `↓` below) as Scramjet's editor border does.
fn prompt_rule(border: style::Style, width: usize, hidden: Option<(char, usize)>) -> Line {
    let width = width.saturating_sub(1);
    let indicator = match hidden {
        Some((arrow, count)) if count > 0 => format!("─── {arrow} {count} more "),
        _ => String::new(),
    };
    let indicator = clip(&indicator, width);
    let rest = "─".repeat(width.saturating_sub(columns(&indicator)));
    Line::rule(&format!("{border}{indicator}{rest}{}", style::RESET))
}

/// The style of the prompt's rules, as Scramjet's editor border: the bash-mode color while
/// `draft` is a command, else the color of the thinking level `effort`, off for a model that
/// does not reason or a level Scramjet does not know.
fn prompt_border(effort: Option<&str>, draft: &Draft) -> style::Style {
    if draft.text().trim_start().starts_with('!') {
        return style::PROMPT_COMMAND;
    }
    level_style(effort)
}

/// The style of the thinking level `effort`, off for a model that does not reason or a level
/// Scramjet does not know.
fn level_style(effort: Option<&str>) -> style::Style {
    match effort.map(scramjet_level) {
        Some("minimal") => style::PROMPT_MINIMAL,
        Some("low") => style::PROMPT_LOW,
        Some("medium") => style::PROMPT_MEDIUM,
        Some("high") => style::PROMPT_HIGH,
        Some("xhigh" | "max") => style::PROMPT_XHIGH,
        _ => style::PROMPT_OFF,
    }
}

/// The status line's rows, `width` columns wide: `activity`, then `note`, and at the right, as
/// the footer places the model, the `below` lines past the view and the keys that go back
/// (`back`), shortened to `↓N`, then left out, where the left needs the room. A note that does
/// not fit after the activity goes on rows of its own, wrapped, so that it stays in place as the
/// seconds go by.
fn status_rows(
    activity: Option<String>,
    note: Option<&str>,
    below: usize,
    back: &str,
    width: usize,
) -> Vec<String> {
    let room = width.saturating_sub(1);
    let wrapped = |text: &str| {
        let mut wrap = Wrap::new(room.max(10));
        let text = wrap.push(text) + &wrap.finish();
        text.split('\n').map(str::to_owned).collect::<Vec<_>>()
    };
    let line = [activity.as_deref(), note].into_iter().flatten();
    let line = line.collect::<Vec<_>>().join(" · ");
    let mut rows = match (activity, note) {
        (_, None) => vec![clip(&line, room)],
        (_, Some(note)) if !note.contains('\n') && columns(&line) <= room => vec![line],
        (None, Some(note)) => wrapped(note),
        (Some(activity), Some(note)) => [clip(&activity, room)]
            .into_iter()
            .chain(wrapped(note))
            .collect(),
    };
    if below > 0 {
        let first = &mut rows[0];
        let used = columns(first);
        // Two columns apart, as the footer's model.
        let gap = if used == 0 { 0 } else { 2 };
        let right = [
            format!("{below} more lines below{back}"),
            format!("↓{below}"),
        ]
        .into_iter()
        .find(|right| used + gap + columns(right) <= room);
        if let Some(right) = right {
            *first += &" ".repeat(room - used - columns(&right));
            *first += &right;
        }
    }
    (rows.into_iter())
        .map(|row| format!("{}{row}{}", style::STATUS, style::RESET))
        .collect()
}

impl App {
    /// The status line: what a running turn does and the note, and how far the view is from
    /// the end.
    fn status(&self, width: usize) -> Vec<String> {
        // Escape goes back to the end, lets a selection go or closes completion first.
        let escape = self.top.is_none() && self.selection.is_none() && !self.draft.completing();
        let handed = self.handed.as_ref().map(|(waiting, _)| waiting);
        let activity = (self.activity.as_ref().or(handed)).map(|activity| activity.shown(escape));
        let below = self.last.saturating_sub(self.shown_top());
        // A list takes PgDn, and a dialog or the completion list Escape, but not from a selection.
        let page = !matches!(
            self.dialog,
            Some(Open {
                shown: Shown::Pick(_),
                ..
            })
        );
        let escape =
            self.selection.is_some() || (self.dialog.is_none() && !self.draft.completing());
        // A report's own keys are in its dock, and the view below is the report's, not the end.
        let report = matches!(
            self.dialog,
            Some(Open {
                shown: Shown::Report(_),
                ..
            })
        );
        let page = page.then(|| keymap::key(Binding::PageDown)).flatten();
        let escape = escape.then(|| keymap::key(Binding::Interrupt)).flatten();
        let back = match (page, escape) {
            _ if report => String::new(),
            (Some(page), Some(escape)) => format!(" · {page} or {escape} to go back"),
            (Some(key), None) | (None, Some(key)) => format!(" · {key} to go back"),
            (None, None) => String::new(),
        };
        let note = self.shown_draft().note();
        status_rows(activity, note.as_deref(), below, &back, width)
    }

    /// The draft whose note the status line shows: a text dialog's, else the prompt's.
    pub(super) fn shown_draft(&self) -> &Draft {
        match &self.dialog {
            Some(Open {
                shown: Shown::Text(text),
                ..
            }) => &text.draft,
            _ => &self.draft,
        }
    }

    /// Sets the note of the draft the status line shows.
    pub(super) fn note(&mut self, note: Note) {
        match self.editing() {
            Some((_, draft)) => draft.set_note(note),
            None => self.draft.set_note(note),
        }
    }

    /// The queued messages' rows and the key that edits them, after the last one where it
    /// fits there when `beside`.
    fn queued(&self, width: usize, beside: bool) -> Vec<String> {
        let room = width.saturating_sub(1);
        let queue = self.queue();
        let queued = [
            ("Steering", &queue.messages.steering),
            ("Follow-up", &queue.messages.follow_ups),
        ];
        let mut rows = Vec::new();
        for (kind, messages) in queued {
            for message in messages {
                rows.push(clip(&format!("{kind}: {}", one_line(message)), room));
            }
        }
        for command in &queue.commands {
            rows.push(clip(&format!("Command: {}", one_line(command)), room));
        }
        if !queue.messages.is_empty()
            && let Some(key) = keymap::key(Binding::Dequeue)
        {
            let edit = format!("{key} to edit all queued messages");
            match rows.last_mut() {
                Some(last) if beside && columns(last) + 2 + columns(&edit) <= room => {
                    *last += &" ".repeat(room - columns(last) - columns(&edit));
                    *last += &edit;
                }
                _ => rows.push(clip(&format!("↳ {edit}"), room)),
            }
        }
        (rows.iter())
            .map(|row| format!("{}{row}{}", style::MUTED, style::RESET))
            .collect()
    }

    /// What the dock shows in the prompt's place, made for `width` columns, in `room` rows.
    fn held(&self, width: usize, room: usize) -> Held {
        let mut held = Held {
            title: None,
            rows: Vec::new(),
            cursor: None,
            prompt: None,
            rule: style::DIALOG_RULE,
            typed: false,
            area: None,
        };
        match &self.dialog {
            Some(Open {
                shown: Shown::Pick(picker),
                ..
            }) => held.rows = picker.lines((width, room)),
            Some(Open {
                shown: Shown::Theme(editor),
                ..
            }) => {
                held.rows = editor.lines((width, room));
                held.rule = editor.rule();
            }
            Some(Open {
                shown: Shown::Report(view),
                ..
            }) => held.rows = view.lines(width),
            Some(Open {
                shown: Shown::Approve(question),
                ..
            }) => {
                let mut wrap = Wrap::new(width.saturating_sub(1).max(10)).marking(true);
                let text = wrap.push(&visible(question)) + &wrap.finish();
                held.rows = text.split('\n').map(str::to_owned).collect();
                held.rows.push(format!("{ALLOW} "));
                held.cursor = Some((held.rows.len() - 1, ALLOW.len() + 1));
            }
            Some(Open {
                shown: Shown::Text(text),
                ..
            }) => {
                let keys = keymap::hint([
                    keymap::part(&[Binding::Submit], "submit"),
                    keymap::part(&[Binding::SelectCancel], "cancel"),
                ]);
                let title = format!(
                    "{}{}{}  {}{keys}{}",
                    style::SELECTOR_TITLE,
                    text.title,
                    style::RESET,
                    style::MUTED,
                    style::RESET
                );
                held.title = Some(clip(&title, width.saturating_sub(1)));
                let (rows, cursor, _, area) =
                    prompt_rows(&text.draft, (width, room), self.layout, false);
                (held.rows, held.cursor, held.typed) = (rows, Some(cursor), true);
                held.area = Some(area);
            }
            Some(Open {
                shown: Shown::Press(title, note) | Shown::Wait(title, note),
                ..
            }) => {
                // A key pressed for `/hotkeys` is taken as it is: Escape is not remapped there.
                let cancel = match &self.dialog {
                    Some(Open {
                        shown: Shown::Wait(..),
                        ..
                    }) => keymap::hint([keymap::part(&[Binding::SelectCancel], "cancel")]),
                    _ => "Esc cancels".to_owned(),
                };
                let title = format!(
                    "{}{title}{}  {}{cancel}{}",
                    style::SELECTOR_TITLE,
                    style::RESET,
                    style::MUTED,
                    style::RESET
                );
                held.title = Some(clip(&title, width.saturating_sub(1)));
                let mut wrap = Wrap::new(width.saturating_sub(3).max(10));
                let note = wrap.push(&visible(note)) + &wrap.finish();
                held.rows = (note.split('\n'))
                    .map(|line| format!("  {}{line}{}", style::MUTED, style::RESET))
                    .collect();
            }
            None => {
                let border = prompt_border(self.footer.shown.effort.as_deref(), &self.draft);
                let (rows, cursor, hidden, area) =
                    prompt_rows(&self.draft, (width, room), self.layout, true);
                (held.rows, held.cursor, held.typed) = (rows, Some(cursor), true);
                held.area = Some(area);
                held.prompt = Some((border, hidden));
            }
        }
        held
    }

    /// The rows under the conversation, and where the cursor goes in them.
    pub(super) fn dock(
        &self,
        (width, height): (usize, usize),
    ) -> (Vec<Line>, Option<(usize, usize)>, Option<Area>) {
        let mut rows = selection::rows(&self.status(width));
        rows.extend(selection::rows(
            &self.queued(width, self.bottom != Bottom::Pi),
        ));
        match self.bottom {
            Bottom::Pi => self.pi(rows, (width, height)),
            Bottom::Boxed => self.boxed(rows, (width, height)),
            Bottom::Composer => self.composer(rows, (width, height)),
            Bottom::Bar => self.bar(rows, (width, height)),
        }
    }

    /// Scramjet's dock: the prompt between rules, or a dialog over a rule, then the footer.
    fn pi(
        &self,
        rows: Vec<Line>,
        (width, height): (usize, usize),
    ) -> (Vec<Line>, Option<(usize, usize)>, Option<Area>) {
        self.held_over(rows, self.footer.lines(width).to_vec(), (width, height))
    }

    /// After `rows`, the prompt between rules or a dialog over a rule, as Scramjet's, then
    /// `footer`.
    fn held_over(
        &self,
        mut rows: Vec<Line>,
        footer: Vec<String>,
        (width, height): (usize, usize),
    ) -> (Vec<Line>, Option<(usize, usize)>, Option<Area>) {
        // The rule above the footer, and the footer.
        let under = 1 + footer.len();
        let room = height.saturating_sub(rows.len() + 1 + under).max(1);
        let held = self.held(width, room);
        if let Some(title) = &held.title {
            rows.push(selection::row(title));
        }
        let start = rows.len() + usize::from(held.prompt.is_some());
        let cursor = held.cursor.map(|(row, column)| (start + row, column));
        let area = (held.area).map(|area| Area {
            at: (start, 0),
            ..area
        });
        match held.prompt {
            Some((border, (above, below))) => {
                rows.push(prompt_rule(border, width, Some(('↑', above))));
                rows.extend(selection::rows(&held.rows));
                rows.push(prompt_rule(border, width, Some(('↓', below))));
            }
            None => {
                rows.extend(selection::rows(&held.rows));
                // As Scramjet's lists end with a rule over the footer.
                if !(rows.last()).is_some_and(|row| bottom::is_rule(&row.shown)) {
                    rows.push(Line::rule(&format!(
                        "{}{}{}",
                        held.rule,
                        "─".repeat(width.saturating_sub(1)),
                        style::RESET
                    )));
                }
            }
        }
        rows.extend(selection::rows(&footer));
        (rows, cursor, area)
    }

    /// Scramjet's prompt between rules, or a dialog over a rule, then the footer as a status bar.
    fn bar(
        &self,
        rows: Vec<Line>,
        (width, height): (usize, usize),
    ) -> (Vec<Line>, Option<(usize, usize)>, Option<Area>) {
        let level = level_style(self.footer.shown.effort.as_deref());
        let footer = bottom::bar(&self.footer.parts(), level, width.saturating_sub(1));
        self.held_over(rows, footer, (width, height))
    }

    /// After Gemini CLI: the prompt on its band between half rows of it, or a dialog in a
    /// rounded box with its title inside, then the footer as labelled columns.
    fn boxed(
        &self,
        mut rows: Vec<Line>,
        (width, height): (usize, usize),
    ) -> (Vec<Line>, Option<(usize, usize)>, Option<Area>) {
        // As Gemini CLI's, the footer and the prompt's `>` one column in.
        let room = width.saturating_sub(3);
        let (place, used) = self.footer.columns();
        let all: Vec<_> = place.iter().chain(&used).cloned().collect();
        let labelled = match bottom::labelled(&all, room) {
            Some(row) => Some(row.to_vec()),
            None => (bottom::labelled(&place, room))
                .zip(bottom::labelled(&used, room))
                .map(|(place, used)| place.into_iter().chain(used).collect()),
        };
        // Where the labelled columns take more than two rows of them, the values alone, wrapped.
        let footer = labelled.unwrap_or_else(|| {
            let parts = self.footer.parts();
            let mut footer = bottom::spread(&parts.place, &parts.modes, room);
            footer.extend(bottom::spread(
                &parts.figures(),
                std::slice::from_ref(&parts.model),
                room,
            ));
            footer
        });
        let footer: Vec<String> = footer.iter().map(|row| format!(" {row}")).collect();
        let more = |arrow, count| match count {
            0 => String::new(),
            count => format!("{arrow} {count} more"),
        };
        let space = height.saturating_sub(rows.len() + 2 + footer.len()).max(1);
        if self.dialog.is_none() {
            let held = self.held(width.saturating_sub(2), space);
            let (mark, (above, below)) = held.prompt.unwrap_or((style::PROMPT_MARK, (0, 0)));
            let mut content = held.rows.clone();
            if let Some(first) = content.first_mut()
                && let Some(rest) = first.strip_prefix("> ")
            {
                *first = format!("{mark}>{} {rest}", style::RESET);
            }
            let ink = design::ink(Band::Prompt);
            let pads = match &ink {
                Some(ink) => Pads::Halves(ink),
                None if Band::Prompt.painted() => Pads::Band,
                None => Pads::Rules(mark),
            };
            // The band takes the whole row, the scrollbar's column too, and so do its halves.
            let across = match pads {
                Pads::Halves(_) => width,
                _ => width.saturating_sub(1),
            };
            let start = rows.len() + 1;
            let labels = (more('↑', above), more('↓', below));
            rows.extend(selection::rows(&bottom::banded(
                &content,
                (&labels.0, &labels.1),
                (1, across),
                pads,
            )));
            let cursor = (held.cursor).map(|(row, column)| (start + row, column + 1));
            let area = (held.area).map(|area| Area {
                at: (start, 1),
                ..area
            });
            rows.extend(selection::rows(&footer));
            return (rows, cursor, area);
        }
        // A row less for the title, which goes inside the box.
        let held = self.held(width.saturating_sub(4), space.saturating_sub(1).max(1));
        let border = held.rule;
        // The box's edges take the place of a dialog's own rules at its ends.
        let mut own = &held.rows[..];
        let mut skipped = 0;
        while own.first().is_some_and(|row| bottom::is_rule(row)) {
            (own, skipped) = (&own[1..], skipped + 1);
        }
        while own.last().is_some_and(|row| bottom::is_rule(row)) {
            own = &own[..own.len() - 1];
        }
        let mut content: Vec<String> = held.title.clone().into_iter().collect();
        let titled = content.len();
        content.extend(own.iter().cloned());
        rows.push(Line::rule(&bottom::edge(border, ('╭', '╮'), "", room + 2)));
        let start = rows.len() + titled;
        for row in &content {
            rows.push(match bottom::is_rule(row) {
                true => Line::rule(&bottom::edge(border, ('├', '┤'), "", room + 2)),
                false => {
                    selection::row(&bottom::sides(border, std::slice::from_ref(row), room + 2)[0])
                }
            });
        }
        rows.push(Line::rule(&bottom::edge(border, ('╰', '╯'), "", room + 2)));
        let cursor = (held.cursor)
            .filter(|(row, _)| *row >= skipped)
            .map(|(row, column)| (start + row - skipped, column + 2));
        let area = (held.area).map(|area| Area {
            at: (start, 2),
            ..area
        });
        rows.extend(selection::rows(&footer));
        (rows, cursor, area)
    }

    /// The prompt or a dialog on the prompt's band, then the footer's figures and place.
    fn composer(
        &self,
        mut rows: Vec<Line>,
        (width, height): (usize, usize),
    ) -> (Vec<Line>, Option<(usize, usize)>, Option<Area>) {
        // The footer two columns in, as Codex's; the prompt's `›` at the edge, a dialog two
        // columns in, so that both put their text where the footer's starts.
        let room = width.saturating_sub(3);
        let parts = self.footer.parts();
        let mut footer = bottom::spread(&parts.figures(), std::slice::from_ref(&parts.model), room);
        footer.extend(bottom::spread(&parts.place, &parts.modes, room));
        let footer: Vec<String> = footer.iter().map(|row| format!("  {row}")).collect();
        let space = height.saturating_sub(rows.len() + 2 + footer.len()).max(1);
        let margin = if self.dialog.is_none() { 0 } else { 2 };
        let held = self.held(width.saturating_sub(margin), space);
        let (mark, (above, below)) = match held.prompt {
            Some((border, hidden)) => (border, hidden),
            None => (style::PROMPT_MARK, (0, 0)),
        };
        let more = |arrow, count| match count {
            0 => String::new(),
            count => format!("{arrow} {count} more"),
        };
        let mut content: Vec<String> = held.title.clone().into_iter().collect();
        let mut skipped = 0;
        let mut own = &held.rows[..];
        while own.first().is_some_and(|row| bottom::is_rule(row)) {
            (own, skipped) = (&own[1..], skipped + 1);
        }
        while own.last().is_some_and(|row| bottom::is_rule(row)) {
            own = &own[..own.len() - 1];
        }
        let titled = content.len();
        content.extend(own.iter().cloned());
        // Codex's bold `›`, here in the thinking level's color (the command's for `!`).
        if held.typed
            && let Some(first) = content.get_mut(titled)
            && let Some(rest) = first.strip_prefix("> ")
        {
            *first = format!("\x1b[1m{mark}›{} {rest}", style::RESET);
        }
        let labels = (more('↑', above), more('↓', below));
        let start = rows.len() + 1 + titled;
        let pads = match Band::Prompt.painted() {
            true => Pads::Band,
            false => Pads::Rules(held.rule),
        };
        let shown = bottom::banded(
            &content,
            (&labels.0, &labels.1),
            (margin, width.saturating_sub(1)),
            pads,
        );
        rows.extend(selection::rows(&shown));
        let cursor = (held.cursor)
            .filter(|(row, _)| *row >= skipped)
            .map(|(row, column)| (start + row - skipped, column + margin));
        let area = (held.area).map(|area| Area {
            at: (start, margin),
            ..area
        });
        rows.extend(selection::rows(&footer));
        (rows, cursor, area)
    }

    /// How the conversation looks on a screen `width` columns wide. As Scramjet's, the last
    /// column is the scrollbar's, whether it shows or not, so that the conversation does not
    /// wrap again when it grows taller than the screen.
    /// Shows the `!` commands run during the turn at the conversation's end, where the session
    /// adds them once they and the turn end, so that they scroll and Ctrl+O expands them
    /// meanwhile, running or ended. At most one runs, the last.
    fn show_shells(&mut self) {
        let queue = self.queue.clone();
        let queue = queue.lock().unwrap_or_else(PoisonError::into_inner);
        let shown = (queue.shells.iter()).filter(|_| self.conversation.is_none());
        let serials: Vec<usize> = shown.clone().map(|side| side.serial).collect();
        let running =
            (shown.clone().find(|side| side.ended.is_none())).map(|side| side.output.as_str());
        if (serials.as_slice(), running) != self.transcript.tailed() {
            let mut events = Vec::new();
            for side in shown {
                match &side.ended {
                    Some(shell) => events.push(Event::CommandResult(shell.shown())),
                    None => events.extend([
                        Event::CommandStarted(side.command.clone(), side.include),
                        Event::ToolOutput(side.output.clone()),
                    ]),
                }
            }
            self.transcript
                .tail(serials, running.map(str::to_owned), events);
        }
    }

    pub(super) fn look(&self, width: usize) -> Look {
        Look {
            width: width.saturating_sub(1).max(1),
            hide_thinking: self.hide_thinking.load(Ordering::Relaxed),
            whole: self.whole,
            markdown_reads: self.markdown_reads,
            theme: style::generation(),
            design: self.design,
            banner: self.banner,
        }
    }

    /// The whole conversation and the dock under it, each row ended, for the terminal's own
    /// screen once the full screen is left for good, as Scramjet's `retainTranscriptOnExit`
    /// leaves them.
    pub(super) fn retained(&mut self) -> String {
        self.preview();
        self.show_shells();
        let (width, height) = terminal_size();
        let (dock, _, _) = self.dock((width, height));
        self.transcript
            .render(self.look(width), &self.hide_thinking);
        let base = style::base();
        let rows = self.transcript.window(0, self.transcript.len());
        (rows.iter().chain(&dock))
            .map(|line| painted(&line.shown, line.band.map_or(base, Band::get)) + "\r\n")
            .collect()
    }

    pub(super) fn draw(&mut self) -> io::Result<()> {
        self.preview();
        self.show_shells();
        let (width, height) = terminal_size();
        let mut out = String::from("\x1b[?2026h\x1b[?25l");
        // Some terminals move what they show on a resize.
        if (width, height) != self.size {
            self.size = (width, height);
            self.drawn.clear();
            self.thumb = None;
            out.push_str("\x1b[2J");
        }
        let base = style::base();
        if base != self.base {
            self.base = base;
            self.drawn.clear();
        }
        // Given again with a whole frame, as after the screen was left, which clears it.
        let title = self.footer.title();
        let titled = self.drawn.is_empty() || title != self.title;
        if titled {
            write!(out, "\x1b]0;{title}\x07").unwrap();
            self.title = title;
        }
        let (dock, cursor, area) = self.dock((width, height));
        let rows = height.saturating_sub(dock.len()).max(1);
        let look = self.look(width);
        self.rendering = (self.transcript).render_shown(look, &self.hide_thinking, self.top, rows);
        let last = self.transcript.len().saturating_sub(rows);
        (self.rows, self.last) = (rows, last);
        let top = self.shown_top();
        if top == last && self.selection.is_none() {
            self.top = None;
        }
        self.docked = dock;
        self.area = area;
        let selected = self.selected();
        // A row on a band is erased and painted on it rather than on the base.
        let shown = |line: &Line, at: usize| {
            let columns = selected.as_ref().and_then(|s| s.columns(at));
            let shown = match columns.and_then(|(left, right)| line.copied(left, right)) {
                Some((left, right)) => {
                    let mut shown = selection::highlight(&line.shown, left, right);
                    let used = selection::width(&line.shown);
                    if right == usize::MAX && line.breaks() && used + 1 < width {
                        shown += style::RESET;
                        shown += style::SELECTION.get();
                        shown += " ";
                        shown += style::RESET;
                    }
                    shown
                }
                None => line.shown.clone(),
            };
            (shown, line.band.map_or(base, Band::get))
        };
        let window = self.transcript.window(top, rows);
        let mut frame: Vec<(String, &str)> = (window.iter().zip(top..))
            .map(|(line, at)| shown(line, at))
            .collect();
        frame.resize(rows, (String::new(), base));
        // The thumb is a reverse-video space: a `█` shows gaps between rows in some fonts.
        if let Some((size, first)) = self.thumb() {
            for (row, (line, _)) in frame.iter_mut().enumerate() {
                let cell = match (first..first + size).contains(&row) {
                    true => "\x1b[7m \x1b[27m",
                    false => "│",
                };
                write!(line, "{}\x1b[{};{width}H{cell}", style::RESET, row + 1).unwrap();
            }
        }
        let length = self.transcript.len();
        frame.extend((self.docked.iter().zip(length..)).map(|(line, at)| shown(line, at)));
        frame.truncate(height);
        let frame: Vec<String> = (frame.into_iter())
            .map(|(row, base)| painted(&row, base))
            .collect();
        let cursor = cursor.map(|(row, column)| (rows + row, column));
        if frame == self.drawn && cursor == self.cursor && !titled {
            return Ok(());
        }
        for (index, row) in frame.iter().enumerate() {
            if self.drawn.get(index) != Some(row) {
                write!(out, "\x1b[{};1H{row}", index + 1).unwrap();
            }
        }
        if let Some((row, column)) = cursor.filter(|(row, _)| *row < height) {
            write!(out, "\x1b[{};{}H\x1b[?25h", row + 1, column + 1).unwrap();
        }
        out.push_str("\x1b[?2026l");
        let mut stderr = io::stderr().lock();
        stderr.write_all(out.as_bytes())?;
        stderr.flush()?;
        self.drawn = frame;
        self.cursor = cursor;
        self.drawn_at = Instant::now();
        Ok(())
    }
}

/// `row` painted on `base`, erased first: without autowrap, a row as wide as the screen leaves
/// the cursor on its last cell, which erasing after it would take. Erasing fills the row with
/// the background it is painted on.
fn painted(row: &str, base: &str) -> String {
    format!("{base}\x1b[2K{}{}", style::painted(row, base), style::RESET)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_cli::text::plain;
    use scramjet::agent::AutoCompaction;

    #[test]
    fn the_status_line_says_what_runs_and_what_escape_does() {
        let said = |event: Event, escape| Activity::after(&event).unwrap().line(escape);
        assert_eq!(
            said(Event::Waiting(Purpose::Reply), true),
            "Waiting for reply (Esc to interrupt)"
        );
        assert_eq!(
            said(Event::Waiting(Purpose::Reply), false),
            "Waiting for reply"
        );
        // What arrives says what the model does.
        let progress = |update| said(Event::Progress(update), true);
        assert_eq!(
            [
                progress(StreamProgress::Reasoning("Let me see".into())),
                progress(StreamProgress::Text("Sure".into())),
                progress(StreamProgress::Call("bash".into())),
            ],
            [
                "Thinking (Esc to interrupt)",
                "Responding (Esc to interrupt)",
                "Preparing bash (Esc to interrupt)",
            ]
        );
        let compaction = |reason| Event::Waiting(Purpose::Compaction(reason));
        assert_eq!(
            [
                said(compaction(None), true),
                said(compaction(Some(AutoCompaction::Threshold)), true),
                said(compaction(Some(AutoCompaction::Overflow)), true),
                said(Event::Waiting(Purpose::BranchSummary), true),
            ],
            [
                "Compacting context (Esc to cancel)",
                "Auto-compacting (Esc to cancel)",
                "Context overflow, compacting (Esc to cancel)",
                "Summarizing branch (Esc to cancel)",
            ]
        );
        assert_eq!(
            said(Event::ToolRunning(Instant::now()), true),
            "Running (Esc to interrupt)"
        );
        let retry = Event::Retrying("busy".into(), 2, 3, Duration::from_secs(2));
        assert_eq!(said(retry, true), "Retrying (2/3) in 2s (Esc to cancel)");
        let cooling = Event::Cooling(Duration::from_secs(5));
        assert_eq!(
            said(cooling, true),
            "Provider asked to wait, sending in 5s (Esc to cancel)"
        );
        assert_eq!(Activity::asking().line(true), "Waiting for you");
    }

    #[test]
    fn the_prompts_rules_take_the_thinking_levels_color_and_a_commands() {
        use crate::agent_cli::editor::Editor;
        use std::sync::{Arc, atomic::AtomicBool};
        let editor = Editor::dialog(Arc::new(AtomicBool::new(false)));
        let prompt = editor.draft("Fix the test".into());
        let levels = [
            (None, style::PROMPT_OFF),
            (Some("none"), style::PROMPT_OFF),
            (Some("off"), style::PROMPT_OFF),
            (Some("minimal"), style::PROMPT_MINIMAL),
            (Some("low"), style::PROMPT_LOW),
            (Some("medium"), style::PROMPT_MEDIUM),
            (Some("high"), style::PROMPT_HIGH),
            (Some("xhigh"), style::PROMPT_XHIGH),
            (Some("max"), style::PROMPT_XHIGH),
            (Some("ultra"), style::PROMPT_OFF),
        ];
        for (effort, border) in levels {
            assert_eq!(prompt_border(effort, &prompt), border, "{effort:?}");
        }
        for text in ["!cargo test", "  !!git status"] {
            let command = editor.draft(text.into());
            assert_eq!(prompt_border(Some("high"), &command), style::PROMPT_COMMAND);
        }
        let mentioned = editor.draft("Why did !cargo test fail?".into());
        assert_eq!(prompt_border(Some("high"), &mentioned), style::PROMPT_HIGH);
    }

    #[test]
    fn the_prompts_rules_say_how_many_of_its_rows_are_hidden_above_and_below() {
        use crate::agent_cli::editor::Editor;
        use std::sync::{Arc, atomic::AtomicBool};
        let editor = Editor::dialog(Arc::new(AtomicBool::new(false)));
        let lines: Vec<String> = (1..=10).map(|n| format!("line {n}")).collect();
        let draft = editor.draft(lines.join("\n"));
        let (rows, _, hidden, _) = prompt_rows(&draft, (40, 10), Layout::default(), false);
        assert_eq!(hidden, (7, 0));
        assert_eq!(plain(&selection::row(&rows[0]).shown).trim(), "line 8");
        let rule = |hidden, width| plain(&prompt_rule(style::PROMPT_OFF, width, hidden).shown);
        assert_eq!(
            rule(Some(('↑', 7)), 20),
            format!("─── ↑ 7 more {}", "─".repeat(6))
        );
        assert_eq!(rule(Some(('↓', 0)), 20), "─".repeat(19));
        assert_eq!(rule(None, 20), "─".repeat(19));
        assert_eq!(rule(Some(('↓', 1234)), 12), "─── ↓ 1234…");
    }

    #[test]
    fn a_spinner_turns_before_what_the_agent_does_but_not_while_it_waits_for_you() {
        let working = plain(&Activity::new("Working").shown(true));
        let (frame, rest) = working.split_at(working.chars().next().unwrap().len_utf8());
        assert!("⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏".contains(frame), "{working}");
        assert_eq!(rest, " Working (Esc to interrupt)");
        let retry = Event::Retrying("busy".into(), 1, 3, Duration::from_secs(2));
        let retrying = Activity::after(&retry).unwrap().shown(true);
        assert!(
            retrying.contains(style::SPINNER_RETRYING.get()),
            "{retrying:?}"
        );
        assert_eq!(plain(&Activity::asking().shown(true)), "Waiting for you");
    }

    #[test]
    fn the_status_line_puts_the_note_after_the_activity_and_the_view_at_the_right() {
        let rows = |activity: Option<&str>, note, below, width| {
            let back = " · PgDn or Esc to go back";
            let rows = status_rows(activity.map(str::to_owned), note, below, back, width);
            rows.iter().map(|row| plain(row)).collect::<Vec<_>>()
        };
        // `left`, then `right` ending in the last column but the scrollbar's.
        let apart = |left: &str, right: &str, width: usize| {
            let padding = width - 1 - columns(left) - columns(right);
            format!("{left}{}{right}", " ".repeat(padding))
        };
        let working = "⠹ Working 2s (Esc to interrupt)";
        assert_eq!(rows(Some(working), None, 0, 60), [working]);
        assert_eq!(
            rows(Some(working), Some("Copied"), 0, 60),
            ["⠹ Working 2s (Esc to interrupt) · Copied"]
        );
        assert_eq!(rows(None, Some("Copied"), 0, 60), ["Copied"]);
        assert_eq!(rows(None, None, 0, 60), [""]);
        let all = "18 more lines below · PgDn or Esc to go back";
        assert_eq!(rows(None, None, 18, 60), [apart("", all, 60)]);
        assert_eq!(
            rows(Some("⠹ Working 2s"), None, 18, 80),
            [apart("⠹ Working 2s", all, 80)]
        );
        // Narrower, the activity and the note keep their room, and the view's place is cut short,
        // then left out.
        assert_eq!(
            rows(Some(working), Some("Copied"), 18, 60),
            [apart("⠹ Working 2s (Esc to interrupt) · Copied", "↓18", 60)]
        );
        assert_eq!(
            rows(Some(working), Some("Copied"), 18, 40),
            [apart(working, "↓18", 40).as_str(), "Copied"]
        );
        assert_eq!(rows(Some(working), None, 18, 34), [working]);
        assert_eq!(rows(Some(working), None, 0, 20), ["⠹ Working 2s (Esc …"]);
        // A note that does not fit after the activity goes under it, wrapped.
        let long = "A bash command is already running. Press Esc to cancel it first.";
        assert_eq!(
            rows(Some(working), Some(long), 18, 60),
            [
                apart(working, "↓18", 60).as_str(),
                "A bash command is already running. Press Esc to cancel it",
                "first."
            ]
        );
        assert_eq!(
            rows(None, Some(long), 0, 60),
            [
                "A bash command is already running. Press Esc to cancel it",
                "first."
            ]
        );
    }
}
