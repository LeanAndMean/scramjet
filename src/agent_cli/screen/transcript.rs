//! The conversation the screen shows, in parts that each render on their own.

use crate::agent_cli::banner::Banner;
use crate::agent_cli::design::{self, Design};
use crate::agent_cli::record::{self, Event};
use crate::agent_cli::selection::{self, Line};
use crate::agent_cli::settings::MarkdownReads;
use crate::agent_cli::terminal::Terminal;
use crate::agent_cli::text::plain;
use scramjet::agent::{Purpose, StreamProgress};
use std::sync::{Arc, atomic::AtomicBool};
use std::time::{Duration, Instant};

/// How long a frame renders parts out of view before it is drawn: a look changed in a long
/// conversation renders it over many frames, while keys and the spinner go on.
const SLICE: Duration = Duration::from_millis(10);

/// How the conversation is rendered.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Look {
    pub(super) width: usize,
    pub(super) hide_thinking: bool,
    /// Tool results are shown whole.
    pub(super) whole: bool,
    pub(super) markdown_reads: MarkdownReads,
    /// `style::generation()`: the theme's.
    pub(super) theme: usize,
    pub(super) design: Design,
    pub(super) banner: Banner,
}

/// A line of the conversation by its part, so that it stays in view as parts before it or it
/// render to more or fewer lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Place {
    part: usize,
    line: usize,
}

impl Place {
    /// The conversation's first line.
    pub(super) const START: Place = Place { part: 0, line: 0 };
}

/// The conversation shown, in parts that each render on their own: a turn, or what came
/// between turns. Each part is rendered again only when it or the look changes.
#[derive(Default)]
pub(super) struct Transcript {
    parts: Vec<Part>,
    /// Where the calls running at the same time are, by part and event: what the session says
    /// while they run, such as a command's result, shows under them.
    calls: Option<(usize, usize)>,
    /// Where the turn's latest reply has got to, by part and event: what the session says
    /// while it streams shows under it.
    reply: Option<(usize, usize)>,
    /// Shown after the parts until the session adds them: the `!` commands run during the
    /// turn, by their serial numbers, with the output of the one still running.
    tail: (Vec<usize>, Option<String>, Part),
}

#[derive(Default)]
struct Part {
    events: Vec<Event>,
    version: usize,
    lines: Vec<Line>,
    rendered: Option<(Look, usize)>,
    /// The rows of the part's first events, which `lines` starts with, kept while those events
    /// and the look stay: a long turn renders again only from its latest response.
    settled: Option<Settled>,
    /// The first event changed since the part last rendered.
    changed: usize,
    /// The whole seconds its calls still running had run when it last rendered, as their
    /// headings show them.
    clock: Option<Vec<u64>>,
    /// Its rendering in the look shown before, while the part stays as it was: changing back
    /// to that look, as Ctrl+O does, shows it at once.
    spare: Option<Rendering>,
}

#[derive(Default)]
struct Rendering {
    lines: Vec<Line>,
    rendered: Option<(Look, usize)>,
    settled: Option<Settled>,
}

struct Settled {
    look: Look,
    /// How many of the part's events it holds, and the rows they take before `pad`.
    events: usize,
    rows: usize,
    /// The blank rows it ends with, which show only when rows follow.
    pad: Vec<Line>,
}

impl Part {
    /// Event `from` or a later one is about to change or be added.
    fn touch(&mut self, from: usize) {
        self.version += 1;
        self.changed = self.changed.min(from);
    }

    /// Its lines are those of its events as they are now, in `look`.
    fn current(&self, look: Look) -> bool {
        self.rendered == Some((look, self.version))
    }

    fn render(&mut self, look: Look, hide_thinking: &Arc<AtomicBool>, now: Instant) {
        // A running call's time goes on in its heading, a second at a time.
        if let Some(shown) = &self.clock {
            match record::clock(&self.events, now) {
                Some((from, seconds)) if seconds != *shown => self.touch(from),
                _ => {}
            }
        }
        if self.current(look) {
            return;
        }
        let spare = self.spare.take();
        if self
            .rendered
            .is_some_and(|(_, version)| version == self.version)
        {
            self.spare = Some(Rendering {
                lines: std::mem::take(&mut self.lines),
                rendered: self.rendered.take(),
                settled: self.settled.take(),
            });
        }
        if let Some(spare) = spare.filter(|spare| spare.rendered == Some((look, self.version))) {
            (self.lines, self.rendered, self.settled) =
                (spare.lines, spare.rendered, spare.settled);
            return;
        }
        let kept = (self.settled.take())
            .filter(|settled| settled.look == look && settled.events <= self.changed);
        let Settled {
            mut events,
            mut rows,
            mut pad,
            ..
        } = kept.unwrap_or(Settled {
            look,
            events: 0,
            rows: 0,
            pad: Vec::new(),
        });
        self.lines.truncate(rows);
        let cut = cut(&self.events, events);
        if cut > events {
            let (text, replies) =
                captured(&self.events[events..cut], look, hide_thinking.clone(), now);
            if let Some((mut more, count)) = selection::settled(&text) {
                selection::sourced(&mut more, &replies);
                if count > 0 {
                    self.lines.append(&mut pad);
                }
                let mut more = more.into_iter();
                self.lines.extend(more.by_ref().take(count));
                pad.extend(more);
                (events, rows) = (cut, self.lines.len());
            }
        }
        let (text, replies) = captured(&self.events[events..], look, hide_thinking.clone(), now);
        let mut shown = selection::lines(&text);
        selection::sourced(&mut shown, &replies);
        if !shown.is_empty() {
            self.lines.extend(pad.iter().cloned());
            self.lines.extend(shown);
        }
        // Each block ends with a blank line, which separates it from the next part.
        if !self.lines.is_empty() {
            self.lines.push(Line::default());
        }
        if look.design == Design::Timeline {
            spined(&mut self.lines);
        }
        self.settled = (events > 0).then_some(Settled {
            look,
            events,
            rows,
            pad,
        });
        self.rendered = Some((look, self.version));
        self.changed = usize::MAX;
        self.clock = (look.design != Design::Classic)
            .then(|| record::clock(&self.events, now))
            .flatten()
            .map(|(_, seconds)| seconds);
        #[cfg(test)]
        assert_eq!(
            self.lines,
            render(&self.events, look, hide_thinking.clone(), now),
            "a part rendered from its settled rows differs from one rendered whole"
        );
    }
}

impl Transcript {
    pub(super) fn push(&mut self, event: Event) {
        if let Event::Sent(typed, sent) = event {
            let shown =
                |event: &Event| matches!(event, Event::UserPrompt(shown) if *shown == typed);
            for part in self.parts.iter_mut().rev() {
                if let Some(at) = part.events.iter().rposition(shown) {
                    part.touch(at);
                    part.events[at] = Event::CommandPrompt(typed.clone(), sent);
                    break;
                }
            }
            return;
        }
        if self.parts.is_empty() {
            self.parts.push(Part::default());
        }
        // A resumed conversation's turns render apart, as each turn does as it runs.
        if matches!(event, Event::UserPrompt(_) | Event::CommandPrompt(..)) && self.reply.is_none()
        {
            self.split();
        }
        let calls = matches!(event, Event::Calls(_));
        let streamed = matches!(
            event,
            Event::Progress(_) | Event::Retrying(..) | Event::Cooling(_) | Event::Assistant(_)
        );
        if streamed && let Some((part, at)) = self.reply {
            return self.insert(part, at, event);
        }
        let replying = matches!(event, Event::Waiting(Purpose::Reply));
        let index = self.parts.len() - 1;
        let part = &mut self.parts[index];
        part.touch(part.events.len().saturating_sub(1));
        add(&mut part.events, event);
        if calls {
            self.calls = Some((index, part.events.len() - 1));
        }
        if replying {
            self.reply = Some((index, part.events.len() - 1));
        }
    }

    /// The turn ended: what follows is no reply's.
    pub(super) fn turn_ended(&mut self) {
        self.reply = None;
    }

    /// Adds `event` after event `at` of part `part`, the reply's latest.
    fn insert(&mut self, part: usize, at: usize, event: Event) {
        self.parts[part].touch(at);
        let events = &mut self.parts[part].events;
        let (before, after) = (events.len(), events.split_off(at + 1));
        add(events, event);
        let added = events.len() + after.len() - before;
        self.reply = Some((part, events.len() - 1));
        events.extend(after);
        if let Some((calls, index)) = &mut self.calls
            && *calls == part
            && *index > at
        {
            *index += added;
        }
    }

    /// Adds `event` to call `index` of the calls running at the same time, shown last.
    pub(super) fn push_call(&mut self, index: usize, event: Event) {
        match self.calls_mut().and_then(|calls| calls.get_mut(index)) {
            Some(events) => add(events, event),
            None => return self.push(event),
        }
        let (part, at) = self.calls.expect("has the calls");
        self.parts[part].touch(at);
    }

    /// The calls running at the same time last.
    pub(super) fn calls(&self) -> Option<&[Vec<Event>]> {
        let (part, event) = self.calls?;
        match self.parts.get(part)?.events.get(event)? {
            Event::Calls(calls) => Some(calls),
            _ => None,
        }
    }

    fn calls_mut(&mut self) -> Option<&mut Vec<Vec<Event>>> {
        let (part, event) = self.calls?;
        match self.parts.get_mut(part)?.events.get_mut(event)? {
            Event::Calls(calls) => Some(calls),
            _ => None,
        }
    }

    /// Starts a new part, unless the last one is empty.
    pub(super) fn split(&mut self) {
        if self.parts.last().is_none_or(|part| !part.events.is_empty()) {
            self.parts.push(Part::default());
        }
    }

    /// Opens or closes the earlier session `id`, or with `None` opens them all unless all are
    /// open, then closes them; returns whether any changed.
    pub(super) fn open_earlier(&mut self, id: Option<usize>) -> bool {
        let openable = |event: &Event| match event {
            Event::Earlier(earlier) if !earlier.events.is_empty() => Some(earlier.open),
            _ => None,
        };
        let events = self.parts.iter().flat_map(|part| &part.events);
        let open = !events.filter_map(openable).all(|open| open);
        let mut changed = false;
        for part in &mut self.parts {
            let mut first = None;
            for (at, event) in part.events.iter_mut().enumerate() {
                if let Event::Earlier(earlier) = event
                    && !earlier.events.is_empty()
                    && id.is_none_or(|id| id == earlier.id)
                {
                    let open = id.map_or(open, |_| !earlier.open);
                    if earlier.open != open {
                        earlier.open = open;
                        first.get_or_insert(at);
                    }
                }
            }
            if let Some(at) = first {
                part.touch(at);
                changed = true;
            }
        }
        changed
    }

    /// The earlier session whose heading line `line` shows, if any.
    pub(super) fn heading(&self, line: usize) -> Option<usize> {
        self.all().flat_map(|part| &part.lines).nth(line)?.heading
    }

    /// The serial numbers of the `!` commands `tail` shows, and the running one's output.
    pub(super) fn tailed(&self) -> (&[usize], Option<&str>) {
        (&self.tail.0, self.tail.1.as_deref())
    }

    /// Shows `events` after the conversation: the `!` commands numbered `serials`, the last
    /// still running with `running` its output so far.
    pub(super) fn tail(
        &mut self,
        serials: Vec<usize>,
        running: Option<String>,
        events: Vec<Event>,
    ) {
        self.tail.0 = serials;
        self.tail.1 = running;
        self.tail.2.touch(0);
        self.tail.2.events = events;
    }

    fn all(&self) -> impl Iterator<Item = &Part> {
        self.parts.iter().chain([&self.tail.2])
    }

    pub(super) fn render(&mut self, look: Look, hide_thinking: &Arc<AtomicBool>) {
        let now = Instant::now();
        for part in self.parts.iter_mut().chain([&mut self.tail.2]) {
            part.render(look, hide_thinking, now);
        }
    }

    fn part_mut(&mut self, index: usize) -> &mut Part {
        match index < self.parts.len() {
            true => &mut self.parts[index],
            false => &mut self.tail.2,
        }
    }

    /// Renders the parts that `rows` rows from `top` show (the end's, without one), then the
    /// others, nearest first, for as long as `SLICE` lasts. Those left keep their lines in
    /// the look before, out of view, and `top` keeps its place; returns whether any are left.
    pub(super) fn render_shown(
        &mut self,
        look: Look,
        hide_thinking: &Arc<AtomicBool>,
        top: Option<Place>,
        rows: usize,
    ) -> bool {
        let now = Instant::now();
        let count = self.parts.len() + 1;
        let (start, skip) = match top {
            Some(place) if place.part < count => (place.part, place.line),
            _ => (count - 1, 0),
        };
        let (mut first, mut last, mut shown) = (start, start, 0);
        for at in start..count {
            let part = self.part_mut(at);
            part.render(look, hide_thinking, now);
            let lines = part.lines.len();
            shown += lines.saturating_sub(if at == start { skip } else { 0 });
            last = at;
            if shown >= rows {
                break;
            }
        }
        // Near the end, the view shows the last rows, which may start before `top`.
        while shown < rows && first > 0 {
            first -= 1;
            let part = self.part_mut(first);
            part.render(look, hide_thinking, now);
            shown += part.lines.len();
        }
        let nearest = (1..count).flat_map(|distance| {
            let after = (last + distance < count).then_some(last + distance);
            [after, first.checked_sub(distance)]
        });
        for at in nearest.flatten() {
            if self.part_mut(at).current(look) {
                continue;
            }
            if now.elapsed() >= SLICE {
                return true;
            }
            self.part_mut(at).render(look, hide_thinking, now);
        }
        false
    }

    pub(super) fn len(&self) -> usize {
        self.all().map(|part| part.lines.len()).sum()
    }

    /// The part that line `line` is in, and where in it.
    pub(super) fn locate(&self, mut line: usize) -> Place {
        for (part, lines) in self.all().map(|part| part.lines.len()).enumerate() {
            if line < lines {
                return Place { part, line };
            }
            line -= lines;
        }
        Place {
            part: self.parts.len() + 1,
            line,
        }
    }

    /// The line at `place`, as near as the part's lines now reach.
    pub(super) fn line(&self, place: Place) -> usize {
        let before: usize = (self.all().take(place.part))
            .map(|part| part.lines.len())
            .sum();
        let within = match self.all().nth(place.part) {
            Some(part) => place.line.min(part.lines.len().saturating_sub(1)),
            None => place.line,
        };
        before + within
    }

    /// `count` lines from `top`, as far as there are.
    pub(super) fn window(&self, top: usize, count: usize) -> Vec<Line> {
        let lines = self.all().flat_map(|part| &part.lines);
        lines.skip(top).take(count).cloned().collect()
    }

    /// The lines of the reply line `line` shows, and the first's number.
    pub(super) fn reply(&self, line: usize) -> (usize, Vec<Line>) {
        let lines: Vec<&Line> = self.all().flat_map(|part| &part.lines).collect();
        let Some(&shown) = lines.get(line) else {
            return (line, Vec::new());
        };
        let first = (lines[..line].iter())
            .rposition(|other| !other.same_reply(shown))
            .map_or(0, |before| before + 1);
        let end = (lines[line..].iter())
            .position(|other| !other.same_reply(shown))
            .map_or(lines.len(), |after| line + after);
        (
            first,
            lines[first..end].iter().map(|&line| line.clone()).collect(),
        )
    }

    /// Line `line` as drawn, empty past the end.
    pub(super) fn shown(&self, line: usize) -> String {
        let line = self.window(line, 1).pop();
        line.map(|line| line.shown).unwrap_or_default()
    }
}

/// Adds `event` to `events`, keeping streamed text whole, and only a running tool's latest
/// output and children.
fn add(events: &mut Vec<Event>, event: Event) {
    match (events.last_mut(), event) {
        (Some(Event::ToolOutput(last)), Event::ToolOutput(output)) => *last = output,
        (Some(Event::Subagents(last)), Event::Subagents(shown)) => *last = shown,
        (
            Some(Event::Progress(StreamProgress::Text(last))),
            Event::Progress(StreamProgress::Text(delta)),
        )
        | (
            Some(Event::Progress(StreamProgress::Reasoning(last))),
            Event::Progress(StreamProgress::Reasoning(delta)),
        ) => last.push_str(&delta),
        (_, event) => events.push(event),
    }
}

/// Where the events from `from` can be cut, rendered apart from those after: the latest
/// response's start after calls that all ended, or `from`.
fn cut(events: &[Event], from: usize) -> usize {
    let ended = |event: &Event| match event {
        Event::ToolResult(..) => true,
        Event::Calls(calls) => calls
            .iter()
            .all(|call| call.is_empty() || record::ended(call)),
        _ => false,
    };
    (from + 1..events.len())
        .rev()
        .find(|&at| matches!(events[at], Event::Waiting(Purpose::Reply)) && ended(&events[at - 1]))
        .unwrap_or(from)
}

/// The lines of `events` as `Terminal` renders them at the look's width.
#[cfg(test)]
fn render(events: &[Event], look: Look, hide_thinking: Arc<AtomicBool>, now: Instant) -> Vec<Line> {
    let (text, replies) = captured(events, look, hide_thinking, now);
    let mut lines = selection::lines(&text);
    selection::sourced(&mut lines, &replies);
    // Each block ends with a blank line, which separates it from the next part.
    if !lines.is_empty() {
        lines.push(Line::default());
    }
    if look.design == Design::Timeline {
        spined(&mut lines);
    }
    lines
}

/// The timeline's spine carried on through the blank rows after a row on it, so that one line
/// runs down the conversation from its first block on.
fn spined(lines: &mut [Line]) {
    for at in 1..lines.len() {
        let (before, after) = lines.split_at_mut(at);
        let (previous, line) = (&before[at - 1], &mut after[0]);
        // A row on it has a gutter, unlike the banner's.
        let gutter = previous
            .copied(0, usize::MAX)
            .is_some_and(|(from, _)| from >= 2);
        if plain(&line.shown).is_empty() && gutter && design::on_spine(&plain(&previous.shown)) {
            *line = selection::row(&design::spine(true));
        }
    }
}

/// `events` as `Terminal` renders them at the look's width, with the lines each reply takes
/// and its markdown, and each error shown other than it came.
fn captured(
    events: &[Event],
    look: Look,
    hide_thinking: Arc<AtomicBool>,
    now: Instant,
) -> (String, selection::Sources) {
    let mut ui = Terminal::capture_shown(look.width, hide_thinking, look.whole);
    ui.markdown_reads = look.markdown_reads;
    ui.design = look.design;
    ui.banner = look.banner;
    ui.outcomes = record::outcomes(events, now).into();
    ui.delegated = record::delegated(events).into();
    for (index, event) in events.iter().enumerate() {
        record::replay(event, &mut ui);
        // Calls still running end their block before what was said under them.
        if let Event::Calls(calls) = event
            && index + 1 < events.len()
            && (calls.iter().rfind(|events| !events.is_empty()))
                .is_some_and(|events| !record::ended(events))
        {
            ui.blank_line();
        }
    }
    record::running(events.last(), &mut ui);
    ui.captured_replies()
}

#[cfg(test)]
mod tests;
