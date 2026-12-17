//! Scrolling and the mouse: the wheel and the scrollbar, selecting text, copying it and pasting.

use super::transcript::Place;
use super::{App, CLICKS, DRAG, LEFT, Open, RIGHT, Shown, WHEEL_DOWN, WHEEL_UP, to_terminal};
use crate::agent_cli::editor::{Draft, Editor, Note};
use crate::agent_cli::keys::{Key, Mouse};
use crate::agent_cli::selection::{self, Line};
use crate::agent_cli::{clipboard, keys, source};
use std::{
    io,
    ops::Range,
    sync::mpsc::{self, TryRecvError},
    time::Instant,
};

/// Where a point of a selection is: a line of the conversation, or a row of the dock under it.
#[derive(Clone, Copy, PartialEq)]
enum At {
    Line(Place),
    Dock(usize),
}

/// A point between two cells: before column `column` of the line or row at `at`.
#[derive(Clone, Copy, PartialEq)]
struct Mark {
    at: At,
    column: usize,
}

/// Text selected with the mouse, from where the left button was pressed to where it went.
pub(super) struct Selection {
    /// Which of the selections made this is, counted from 1.
    id: u64,
    anchor: Mark,
    head: Mark,
    /// The button is held, and moved since it was pressed.
    pub(super) held: bool,
    dragged: bool,
    /// The view followed the end when the selection started, and goes back to it when the
    /// selection ends, unless the user scrolled meanwhile.
    follow: bool,
    /// It started in the dock, which it then reaches wherever the view is.
    in_dock: bool,
    /// The column Shift+Up and Down keep to while they alone move the end there.
    goal: Option<(Mark, usize)>,
}

/// What is selected, by line and column, from its start to before its end; the dock's rows are
/// counted on from `length`, the conversation's.
pub(super) struct Selected {
    start: (usize, usize),
    end: (usize, usize),
    length: usize,
    /// The conversation's lines from here on are not selected: as in Scramjet, a selection
    /// that reaches into the dock takes the conversation only as far as it is shown.
    seam: usize,
}

impl Selected {
    /// The columns selected of line `line`, from and before, if any.
    pub(super) fn columns(&self, line: usize) -> Option<(usize, usize)> {
        let taken = (line < self.seam || line >= self.length)
            && (self.start.0..=self.end.0).contains(&line);
        taken.then(|| {
            let left = (line == self.start.0).then_some(self.start.1);
            let right = (line == self.end.0).then_some(self.end.1);
            (left.unwrap_or(0), right.unwrap_or(usize::MAX))
        })
    }
}

/// Where the pointer is while a selection is dragged at the top (-1) or bottom (1) edge of the
/// conversation, which then scrolls on.
pub(super) struct Edge {
    direction: isize,
    column: usize,
    row: usize,
    pub(super) scrolled: Instant,
}

/// The scrollbar's thumb being dragged, as Scramjet's: the row within it that was pressed, and
/// the rows it can move and the last top line, both kept from when it was pressed.
#[derive(Clone, Copy)]
pub(super) struct Thumb {
    grab: usize,
    travel: usize,
    last: usize,
}

/// A copy under way, of the selection `selection`, or of the prompt's when `None`.
pub(super) struct Copying {
    /// The terminal's sequence that copies, if any, or the failure.
    outcome: mpsc::Receiver<Result<Option<String>, String>>,
    selection: Option<u64>,
    /// Whether a selection whose two forms differ went as markdown, noted once copied.
    markdown: Option<bool>,
}

/// The clipboard read for a right click, or an image's path for Ctrl+V, pasted only into the
/// editor it was for, unchanged.
pub(super) struct Pasting {
    /// A text dialog's editor, rather than the prompt's.
    dialog: bool,
    text: String,
    read: mpsc::Receiver<Result<String, String>>,
}

/// The last press of the left button, which the next one may repeat as a double or triple click.
pub(super) struct Click {
    count: u8,
    at: Instant,
    /// The screen's column and row.
    cell: (usize, usize),
    mark: Mark,
    /// The line pressed, as shown.
    line: String,
    /// Released where it was pressed.
    released: bool,
}

/// The left button pressed on an editor's text: what the press took, and what tells a double
/// or triple click from the next press.
pub(super) struct Pressing {
    /// A text dialog's editor, rather than the prompt's.
    dialog: bool,
    /// The place pressed, or the word or line a double or triple click took.
    taken: Range<usize>,
    count: u8,
    at: Instant,
    /// The screen's column and row.
    cell: (usize, usize),
    /// The draft's revision once pressed: an edit or a key's move since starts a new click.
    revision: u64,
    held: bool,
    dragged: bool,
    /// Released where it was pressed, without a drag.
    released: bool,
}

impl App {
    /// The place in the text of the editor shown at the screen's `column` and `row`, if its
    /// rows are there; while `dragging`, a row above or below them takes the draft's row next to
    /// those shown, which then scroll.
    fn typed_at(&self, column: usize, row: usize, dragging: bool) -> Option<usize> {
        let area = self.area?;
        let first = self.rows + area.at.0;
        let row = match dragging {
            false if (first..first + area.rows).contains(&row) => area.top + row - first,
            false => return None,
            true if row < first => area.top.saturating_sub(1),
            true => area.top + (row - first).min(area.rows),
        };
        let column = column.saturating_sub(area.at.1);
        Some(self.shown_draft().offset_at(area.width, (row, column)))
    }

    /// A press of the left button at `cell` on the editor's text at `offset`: the cursor goes
    /// there, and a double or triple click selects the word or the line there.
    fn press_text(&mut self, offset: usize, cell: (usize, usize)) {
        self.click = None;
        self.clear_selection();
        let dialog = self.dialog.is_some();
        let previous = self.pressing.take();
        let Some((_, draft)) = self.editing() else {
            return;
        };
        let count = match previous {
            Some(pressing)
                if pressing.released
                    && pressing.dialog == dialog
                    && pressing.at.elapsed() <= CLICKS
                    && pressing.cell == cell
                    && pressing.revision == draft.revision() =>
            {
                pressing.count % 3 + 1
            }
            _ => 1,
        };
        let taken = match count {
            2 => draft.word_at(offset).unwrap_or(offset..offset),
            3 => draft.line_at(offset),
            _ => offset..offset,
        };
        draft.place(taken.start, taken.end);
        self.pressing = Some(Pressing {
            dialog,
            taken,
            count,
            at: Instant::now(),
            cell,
            revision: draft.revision(),
            held: true,
            dragged: false,
            released: false,
        });
    }

    /// The button pressed on the editor's text dragged to `cell`: the selection runs from the
    /// place, word or line pressed to there, kept to the editor's text.
    fn drag_text(&mut self, cell: (usize, usize)) {
        let Some(pressing) = self.pressing.as_ref().filter(|pressing| pressing.held) else {
            return;
        };
        // A press reported again where it was is not yet a drag.
        if !pressing.dragged && pressing.cell == cell {
            return;
        }
        let (dialog, taken) = (pressing.dialog, pressing.taken.clone());
        let offset = self.typed_at(cell.0, cell.1, true);
        let (Some(offset), true) = (offset, dialog == self.dialog.is_some()) else {
            return;
        };
        let (anchor, cursor) = match offset < taken.start {
            true => (taken.end, offset),
            false => (taken.start, offset.max(taken.end)),
        };
        if let Some((_, draft)) = self.editing() {
            draft.place(anchor, cursor);
            let revision = draft.revision();
            if let Some(pressing) = &mut self.pressing {
                (pressing.dragged, pressing.revision) = (true, revision);
            }
        }
    }

    /// The text selected in the editor shown, if any.
    fn typed_selection(&mut self) -> Option<String> {
        let (_, draft) = self.editing()?;
        draft.selected().map(str::to_owned)
    }

    /// The first line of the conversation shown: where the user scrolled to, else the end's. A
    /// selection keeps the view where it is, also at the end.
    pub(super) fn shown_top(&self) -> usize {
        match self.top.map(|top| self.transcript.line(top)) {
            Some(top) if top < self.last || self.selection.is_some() => top.min(self.last),
            _ => self.last,
        }
    }

    /// Scrolls by `lines`, up when negative; returns whether the view moved.
    fn scroll(&mut self, lines: isize) -> bool {
        let top = self.shown_top();
        let next = top.saturating_add_signed(lines).min(self.last);
        if next != top {
            self.top = Some(self.transcript.locate(next));
        }
        next != top
    }

    /// Shows the conversation from line `line`, or its end.
    fn scroll_to(&mut self, line: usize) {
        let line = line.min(self.last);
        self.top = (line < self.last).then(|| self.transcript.locate(line));
    }

    /// Whether `column` is the last, the scrollbar's, which shows nothing else.
    fn on_scrollbar(&self, column: usize) -> bool {
        self.size.0 > 1 && column + 1 >= self.size.0
    }

    /// The scrollbar's thumb, its rows and the first of them, while the conversation is taller
    /// than its rows. As Scramjet's, sized to the share of the conversation shown, and while it
    /// is dragged, the size it had when taken.
    pub(super) fn thumb(&self) -> Option<(usize, usize)> {
        let (rows, length) = (self.rows, self.transcript.len());
        if length <= rows || self.size.0 <= 1 {
            return None;
        }
        let share = |line: usize, of: usize, travel: usize| {
            (line as f64 / of.max(1) as f64 * travel as f64).round() as usize
        };
        let top = self.shown_top();
        let (size, first) = match self.thumb {
            Some(Thumb { travel, last, .. }) => {
                let size = rows.saturating_sub(travel).max(1);
                (size, share(top, last, travel))
            }
            None => {
                let size = (rows * rows / length).clamp(1, rows);
                (size, share(top, self.last, rows - size))
            }
        };
        Some((size, first.min(rows - size)))
    }

    /// Scrolls as the thumb taken is dragged to the conversation's row `row`.
    fn drag_thumb(&mut self, row: usize) {
        let Some(Thumb { grab, travel, last }) = self.thumb else {
            return;
        };
        let moved = row.saturating_sub(grab).min(travel);
        let line = (moved as f64 / travel.max(1) as f64 * last as f64).round() as usize;
        self.scroll_to(line);
    }

    /// Scrolls as the user asks, which leaves the view there when a selection ends.
    pub(super) fn navigate(&mut self, lines: isize) {
        if let Some(selection) = &mut self.selection {
            selection.follow = false;
        }
        self.scroll(lines);
    }

    /// Whether the selection reaches into the dock, as in Scramjet: it started there, or the
    /// view is at the end.
    fn reaches_dock(&self) -> bool {
        (self.selection.as_ref()).is_some_and(|selection| selection.in_dock)
            || self.shown_top() == self.last
    }

    /// The point at the screen's `column` and `row`: in the dock if `row` is there and `dock`,
    /// else in the conversation, kept to the lines shown.
    fn mark(&self, column: usize, row: usize, dock: bool) -> Mark {
        if dock && row >= self.rows && !self.docked.is_empty() {
            let row = (row - self.rows).min(self.docked.len() - 1);
            let column = selection::snap(&self.docked[row].shown, column);
            return Mark {
                at: At::Dock(row),
                column,
            };
        }
        let line = self.shown_top() + row.min(self.rows.saturating_sub(1));
        let line = line.min(self.transcript.len().saturating_sub(1));
        let text = self.transcript.shown(line);
        Mark {
            at: At::Line(self.transcript.locate(line)),
            column: selection::snap(&text, column),
        }
    }

    /// The line or row at `at`, as drawn.
    fn shown(&self, at: At) -> String {
        match at {
            At::Line(place) => self.transcript.shown(self.transcript.line(place)),
            At::Dock(row) => {
                (self.docked.get(row)).map_or_else(String::new, |line| line.shown.clone())
            }
        }
    }

    pub(super) fn selected(&self) -> Option<Selected> {
        let selection = self.selection.as_ref()?;
        let length = self.transcript.len();
        let point = |mark: Mark| match mark.at {
            At::Line(place) => (self.transcript.line(place), mark.column),
            At::Dock(row) => {
                let row = row.min(self.docked.len().saturating_sub(1));
                (length + row, mark.column)
            }
        };
        let (anchor, head) = (point(selection.anchor), point(selection.head));
        let (start, end) = (anchor.min(head), anchor.max(head));
        let seam = match end.0 >= length {
            true => (self.shown_top() + self.rows).min(length),
            false => length,
        };
        (anchor != head).then_some(Selected {
            start,
            end,
            length,
            seam,
        })
    }

    pub(super) fn clear_selection(&mut self) {
        self.edge = None;
        if self
            .selection
            .take()
            .is_some_and(|selection| selection.follow)
        {
            self.top = None;
        }
    }

    /// As Scramjet's retained view: the wheel scrolls; the left button selects from where it is
    /// pressed in the conversation to where it is dragged, a drag to an edge scrolling on, and
    /// pressed twice or three times selects a word or the line; a right click copies what is
    /// selected, else pastes. In the last column, the scrollbar's, a press scrolls to that place
    /// and dragging the thumb scrolls with it.
    pub(super) fn mouse(&mut self, mouse: Mouse) {
        let Mouse {
            button,
            column,
            row,
            release,
        } = mouse;
        if release {
            // Dragged to the end, it follows the conversation again, however far it grew.
            if let Some(thumb) = self.thumb.take()
                && self.shown_top() >= thumb.last
            {
                self.top = None;
            }
            if let Some(click) = &mut self.click
                && button == LEFT
                && click.cell == (column, row)
            {
                click.released = true;
            }
            // A click, not a double or triple one, on an earlier session's heading opens or
            // closes it, the heading staying where it is.
            let heading = (self.click.as_ref())
                .filter(|click| click.released && click.count == 1 && click.cell == (column, row))
                .and_then(|click| match click.mark.at {
                    At::Line(place) => self.transcript.heading(self.transcript.line(place)),
                    At::Dock(_) => None,
                });
            if let Some(id) = heading {
                let top = self.shown_top();
                self.selection = None;
                self.transcript.open_earlier(Some(id));
                self.top = Some(self.transcript.locate(top));
                return;
            }
            self.edge = None;
            if let Some(pressing) = self.pressing.as_mut().filter(|pressing| pressing.held) {
                pressing.held = false;
                pressing.released =
                    button == LEFT && !pressing.dragged && pressing.cell == (column, row);
                if self.copy_on_select
                    && let Some(text) = self.typed_selection()
                {
                    self.copy_text(text, None);
                }
            }
            if let Some(selection) = &mut self.selection {
                let completed = selection.held;
                selection.held = false;
                if selection.anchor == selection.head {
                    self.clear_selection();
                } else if completed && self.copy_on_select {
                    self.copy();
                }
            }
            return;
        }
        if button != LEFT && button != DRAG {
            self.click = None;
            self.pressing.take_if(|pressing| !pressing.held);
        }
        match button {
            WHEEL_UP | WHEEL_DOWN => {
                let step = self.layout.wheel_step as isize;
                self.navigate(if button == WHEEL_UP { -step } else { step });
                let head = self.mark(column, row, self.reaches_dock());
                if let Some(selection) = &mut self.selection
                    && selection.held
                    && selection.dragged
                {
                    selection.head = head;
                }
            }
            RIGHT if self.selection.is_some() => self.copy(),
            RIGHT => match self.typed_selection() {
                Some(text) => self.copy_text(text, None),
                None if self.copying.is_none() && !self.on_scrollbar(column) => {
                    self.paste(clipboard::paste);
                }
                None => {}
            },
            LEFT if row < self.rows && self.on_scrollbar(column) => {
                self.click = None;
                self.clear_selection();
                if let Some((size, first)) = self.thumb() {
                    let grab = match (first..first + size).contains(&row) {
                        true => row - first,
                        false => size / 2,
                    };
                    self.thumb = Some(Thumb {
                        grab,
                        travel: self.rows - size,
                        last: self.last,
                    });
                    self.drag_thumb(row);
                }
            }
            DRAG if self.thumb.is_some() => self.drag_thumb(row),
            LEFT if let Some(offset) = self.typed_at(column, row, false) => {
                self.press_text(offset, (column, row));
            }
            DRAG if (self.pressing.as_ref()).is_some_and(|pressing| pressing.held) => {
                self.drag_text((column, row));
            }
            LEFT => {
                let previous = self.click.take();
                self.clear_selection();
                let top = self.shown_top();
                let in_dock = row >= self.rows && row - self.rows < self.docked.len();
                if in_dock || (row < self.rows && top + row < self.transcript.len()) {
                    let follow = self.top.is_none();
                    self.top = Some(self.transcript.locate(top));
                    let mark = self.mark(column, row, in_dock);
                    let line = self.shown(mark.at);
                    let count = match previous {
                        Some(click)
                            if click.released
                                && click.at.elapsed() <= CLICKS
                                && click.cell == (column, row)
                                && click.mark == mark
                                && click.line == line =>
                        {
                            click.count % 3 + 1
                        }
                        _ => 1,
                    };
                    let at = |column| Mark { column, ..mark };
                    let (anchor, head) = match count {
                        2 => selection::word(&line, column)
                            .map_or((mark, mark), |(start, end)| (at(start), at(end))),
                        3 => (at(0), at(selection::width(&line))),
                        _ => (mark, mark),
                    };
                    self.selections += 1;
                    self.selection = Some(Selection {
                        id: self.selections,
                        anchor,
                        head,
                        held: true,
                        dragged: false,
                        follow,
                        in_dock,
                        goal: None,
                    });
                    self.click = Some(Click {
                        count,
                        at: Instant::now(),
                        cell: (column, row),
                        mark,
                        line,
                        released: false,
                    });
                }
            }
            DRAG => {
                // A press reported again where it was is not yet a drag.
                if self
                    .click
                    .as_ref()
                    .is_some_and(|click| click.cell == (column, row))
                {
                    return;
                }
                self.click = None;
                let head = self.mark(column, row, self.reaches_dock());
                let Some(selection) = self.selection.as_mut().filter(|selection| selection.held)
                else {
                    return;
                };
                selection.dragged = true;
                selection.head = head;
                let direction = match row {
                    0 => -1,
                    row if row + 1 >= self.rows && !selection.in_dock => 1,
                    _ => 0,
                };
                let scrolled = (self.edge.as_ref())
                    .filter(|edge| edge.direction == direction)
                    .map_or_else(Instant::now, |edge| edge.scrolled);
                self.edge = (direction != 0).then_some(Edge {
                    direction,
                    column,
                    row,
                    scrolled,
                });
            }
            _ => {}
        }
    }

    /// With nothing selected and nothing in the prompt, a key that selects backwards starts a
    /// selection at the end of the conversation's last line shown with text, and moves its end
    /// as it says; returns whether it did.
    pub(super) fn start_selection(&mut self, key: &Key) -> bool {
        use crate::agent_cli::keymap::Binding as B;
        let backwards = [
            B::SelectLineUp,
            B::SelectPageAbove,
            B::SelectLeft,
            B::SelectWordLeft,
            B::SelectLineStart,
        ];
        let length = self.transcript.len();
        // A report shows in the conversation's place, the prompt hidden.
        let report = matches!(
            self.dialog,
            Some(Open {
                shown: Shown::Report(_),
                ..
            })
        );
        if self.selection.is_some()
            || (self.dialog.is_some() && !report)
            || (!report && !self.draft.text().is_empty())
            || length == 0
            || !backwards.iter().any(|&binding| key.is(binding))
        {
            return false;
        }
        let top = self.shown_top();
        let bottom = (top + self.rows.saturating_sub(1)).min(length - 1);
        let line = (top..=bottom)
            .rev()
            .find(|&line| !self.transcript.shown(line).trim().is_empty())
            .unwrap_or(bottom);
        let mark = Mark {
            at: At::Line(self.transcript.locate(line)),
            column: selection::width(&self.transcript.shown(line)),
        };
        let follow = self.top.is_none();
        self.top = Some(self.transcript.locate(top));
        self.selections += 1;
        self.selection = Some(Selection {
            id: self.selections,
            anchor: mark,
            head: mark,
            held: false,
            dragged: false,
            follow,
            in_dock: false,
            goal: None,
        });
        self.extend_selection(key)
    }

    /// Moves the end of the mouse's selection as `key` says, if it is a key that selects, and
    /// scrolls to keep it shown; returns whether it moved. As the mouse's, it starts and ends at
    /// cells' edges, and a line up or down goes between the conversation and the dock.
    pub(super) fn extend_selection(&mut self, key: &Key) -> bool {
        use crate::agent_cli::keymap::Binding as B;
        let Some((head, goal)) = (self.selection.as_ref()).map(|selection| {
            let goal = selection.goal.filter(|&(mark, _)| mark == selection.head);
            (
                selection.head,
                goal.map_or(selection.head.column, |(_, goal)| goal),
            )
        }) else {
            return false;
        };
        let line = self.shown(head.at);
        let length = self.transcript.len();
        // The dock is reached from the conversation's end when the view is there, or by a page,
        // which then scrolls to the end.
        let step = |at: At, up: bool, dock: bool| -> At {
            match at {
                At::Line(place) => {
                    let line = self.transcript.line(place);
                    match up {
                        true if line > 0 => At::Line(self.transcript.locate(line - 1)),
                        false if line + 1 < length => At::Line(self.transcript.locate(line + 1)),
                        false if !self.docked.is_empty() && dock => At::Dock(0),
                        _ => at,
                    }
                }
                At::Dock(row) => match up {
                    true if row > 0 => At::Dock(row - 1),
                    true if length > 0 => At::Line(self.transcript.locate(length - 1)),
                    false if row + 1 < self.docked.len() => At::Dock(row + 1),
                    _ => at,
                },
            }
        };
        let row = |up: bool| step(head.at, up, self.reaches_dock());
        let page = |up: bool| {
            let mut at = head.at;
            for _ in 0..self.rows.saturating_sub(1).max(1) {
                match step(at, up, true) {
                    next if next == at => break,
                    next => at = next,
                }
            }
            at
        };
        let moved = |at: At| Mark {
            at,
            column: selection::snap(&self.shown(at), goal),
        };
        let within = |column| Mark { column, ..head };
        // A step that cannot move within the row goes on to the row before or after, as in the
        // prompt: a character step to that row's edge, a word step on from there.
        let crossed = |forward: bool, word: bool| -> Mark {
            let step = |line: &str, column| match word {
                true => selection::word_step(line, column, forward),
                false => selection::step(line, column, forward),
            };
            let column = step(&line, head.column);
            if column != head.column {
                return within(column);
            }
            let at = row(!forward);
            if at == head.at {
                return head;
            }
            let shown = self.shown(at);
            let edge = if forward { 0 } else { selection::width(&shown) };
            let column = match word {
                true => step(&shown, edge),
                false => edge,
            };
            Mark { at, column }
        };
        let next = if key.is(B::SelectLeft) {
            crossed(false, false)
        } else if key.is(B::SelectRight) {
            crossed(true, false)
        } else if key.is(B::SelectWordLeft) {
            crossed(false, true)
        } else if key.is(B::SelectWordRight) {
            crossed(true, true)
        } else if key.is(B::SelectLineStart) {
            within(0)
        } else if key.is(B::SelectLineEnd) {
            within(selection::width(&line))
        } else if key.is(B::SelectLineUp) {
            moved(row(true))
        } else if key.is(B::SelectLineDown) {
            moved(row(false))
        } else if key.is(B::SelectPageAbove) {
            moved(page(true))
        } else if key.is(B::SelectPageBelow) {
            moved(page(false))
        } else {
            return false;
        };
        let vertical = [
            B::SelectLineUp,
            B::SelectLineDown,
            B::SelectPageAbove,
            B::SelectPageBelow,
        ]
        .iter()
        .any(|&binding| key.is(binding));
        if let Some(selection) = &mut self.selection {
            selection.head = next;
            selection.goal = vertical.then_some((next, goal));
        }
        match next.at {
            At::Line(place) => {
                let (line, top) = (self.transcript.line(place), self.shown_top());
                if line < top {
                    self.navigate(line as isize - top as isize);
                } else if line >= top + self.rows {
                    self.navigate((line + 1 - top - self.rows) as isize);
                }
            }
            At::Dock(_) if matches!(head.at, At::Line(_)) => self.navigate(isize::MAX),
            At::Dock(_) => {}
        }
        true
    }

    /// Scrolls on while a selection is dragged at an edge, until the view can go no further.
    pub(super) fn edge_scroll(&mut self) {
        let Some(Edge {
            direction,
            column,
            row,
            ..
        }) = self.edge
        else {
            return;
        };
        if let Some(selection) = &mut self.selection {
            selection.follow = false;
        }
        let scrolled = self.scroll(direction);
        // At the end, the pointer may be on the dock's rows.
        let head = self.mark(column, row, self.reaches_dock());
        if let Some(selection) = &mut self.selection {
            selection.head = head;
        }
        match (scrolled, &mut self.edge) {
            (true, Some(edge)) => edge.scrolled = Instant::now(),
            _ => self.edge = None,
        }
    }

    /// Copies the text selected, in the form `copyMarkdown` chooses, on a thread of its own: a
    /// clipboard tool may take a while.
    pub(super) fn copy(&mut self) {
        self.copy_as(self.copy_markdown);
    }

    /// Copies the text selected in the form `copyMarkdown` does not choose.
    pub(super) fn copy_other(&mut self) {
        self.copy_as(!self.copy_markdown);
    }

    /// Copies the text selected, a reply's part as its `markdown` or as shown.
    fn copy_as(&mut self, markdown: bool) {
        if self.copying.is_some() {
            return;
        }
        let Some((id, text)) = self.selected_text(markdown) else {
            return;
        };
        let differs = self
            .selected_text(!markdown)
            .is_some_and(|(_, other)| other != text);
        self.edge = None;
        self.copy_text(text, Some(id));
        if let Some(copying) = &mut self.copying {
            copying.markdown = differs.then_some(markdown);
        }
    }

    /// Copies the selection, as `copy` does, and puts it in the editor shown at the cursor as a
    /// markdown quote, then a blank line to reply on; the selection goes.
    pub(super) fn quote(&mut self) {
        let Some((id, text)) = self.selected_text(self.copy_markdown) else {
            return;
        };
        let Some((editor, draft)) = self.editing() else {
            return;
        };
        let quoted = quoted(&text, draft.at_line_start());
        editor.key(draft, Key::Paste(keys::clean(&quoted)), false);
        self.edge = None;
        self.copy_text(text, Some(id));
        self.clear_selection();
    }

    /// The selection's id and its text as copied, a reply's part as its `markdown` or as shown,
    /// if it holds any.
    fn selected_text(&self, markdown: bool) -> Option<(u64, String)> {
        let id = self.selection.as_ref()?.id;
        let selected = self.selected()?;
        let Selected {
            start,
            end,
            length,
            seam,
        } = selected;
        let shown = start.0.min(seam)..(end.0 + 1).min(seam);
        let mut lines = self.transcript.window(shown.start, shown.len());
        if end.0 >= length {
            let rows = start.0.max(length) - length..=end.0 - length;
            lines.extend(self.docked.get(rows).into_iter().flatten().cloned());
        }
        let left = match start.0 < seam || start.0 >= length {
            true => start.1,
            false => 0,
        };
        let text = self.copied_text(&lines, shown.start, left, end.1, markdown);
        (!text.is_empty()).then_some((id, text))
    }

    /// The text selected in `lines`, the conversation's from line `top` on: an error shown
    /// other than it came as it came, whole, the rest as `markdown_text` or `selection::text`
    /// holds it, as `markdown` says.
    fn copied_text(
        &self,
        lines: &[Line],
        top: usize,
        left: usize,
        right: usize,
        markdown: bool,
    ) -> String {
        let mut pieces = Vec::new();
        let mut at = 0;
        while at < lines.len() {
            let original = lines[at].original.as_ref();
            let same = |line: &Line| match (&line.original, original) {
                (Some(one), Some(other)) => std::sync::Arc::ptr_eq(one, other),
                (one, other) => one.is_none() && other.is_none(),
            };
            let run = lines[at..].iter().take_while(|line| same(line)).count();
            let from = if at == 0 { left } else { 0 };
            let to = if at + run == lines.len() {
                right
            } else {
                usize::MAX
            };
            let part = &lines[at..at + run];
            pieces.push(match (original, markdown) {
                (Some(original), _) => original.to_string(),
                (None, true) => self.markdown_text(part, top + at, from, to),
                (None, false) => selection::text(part, from, to),
            });
            at += run;
        }
        pieces.join("\n")
    }

    /// The text selected in `lines`, the conversation's from line `top` on, as `selection::text`
    /// holds it, but for a reply's part of it, which is the reply's markdown there.
    fn markdown_text(&self, lines: &[Line], top: usize, left: usize, right: usize) -> String {
        let mut pieces = Vec::new();
        let mut at = 0;
        while at < lines.len() {
            let run = (lines[at..].iter())
                .take_while(|line| line.same_reply(&lines[at]))
                .count();
            let from = if at == 0 { left } else { 0 };
            let to = if at + run == lines.len() {
                right
            } else {
                usize::MAX
            };
            let part = &lines[at..at + run];
            let shown = || selection::text(part, from, to);
            pieces.push(match &lines[at].source {
                None => shown(),
                Some(source) => {
                    let (first, whole) = self.transcript.reply(top + at);
                    let within = top + at - first;
                    let all = selection::text(&whole, 0, usize::MAX);
                    let after = selection::text(&whole[within..], from, usize::MAX);
                    let before = selection::text(&whole[..within + run], 0, to);
                    let start = all.len().saturating_sub(after.len());
                    source::copied(source, &all, start, before.len()).unwrap_or_else(shown)
                }
            });
            at += run;
        }
        pieces.join("\n")
    }

    /// Copies `text`, that of the selection `selection` or the prompt's, as `copy` does.
    pub(super) fn copy_text(&mut self, text: String, selection: Option<u64>) {
        if self.copying.is_some() {
            return;
        }
        let (done, outcome) = mpsc::channel();
        let started = std::thread::Builder::new()
            .name("clipboard".into())
            .spawn(move || {
                let _ = done.send(clipboard::copy(&text, true));
            });
        match started {
            Ok(_) => {
                self.copying = Some(Copying {
                    outcome,
                    selection,
                    markdown: None,
                })
            }
            Err(error) => self.note(Note::Error(format!("Copy failed: {error}"))),
        }
    }

    /// Ends a copy that has finished: the selection copied goes, and stays if it failed. With
    /// copy-on-select, a selection completed meanwhile is copied next.
    pub(super) fn copied(&mut self) -> io::Result<()> {
        let Some(copying) = &self.copying else {
            return Ok(());
        };
        let outcome = match copying.outcome.try_recv() {
            Err(TryRecvError::Empty) => return Ok(()),
            Ok(outcome) => outcome,
            Err(TryRecvError::Disconnected) => Err("the clipboard failed".to_owned()),
        };
        let copied = copying.selection;
        let markdown = copying.markdown;
        self.copying = None;
        match outcome {
            Ok(sequence) => {
                if let Some(sequence) = sequence {
                    to_terminal(&sequence)?;
                }
                if let Some(markdown) = markdown {
                    let form = if markdown { "markdown" } else { "shown" };
                    self.note(Note::Info(format!("Copied as {form}")));
                }
                if self
                    .selection
                    .as_ref()
                    .is_some_and(|s| Some(s.id) == copied)
                {
                    self.clear_selection();
                }
            }
            Err(error) => self.note(Note::Error(format!("Copy failed: {error}"))),
        }
        let waiting = (self.selection.as_ref())
            .is_some_and(|selection| !selection.held && Some(selection.id) != copied);
        if waiting && self.copy_on_select {
            self.copy();
        }
        Ok(())
    }

    /// The editor shown, if any: a text dialog's, or the prompt's when no dialog is open.
    pub(super) fn editing(&mut self) -> Option<(&mut Editor, &mut Draft)> {
        match &mut self.dialog {
            None => Some((&mut self.editor, &mut self.draft)),
            Some(Open {
                shown: Shown::Text(text),
                ..
            }) => Some((&mut text.editor, &mut text.draft)),
            Some(_) => None,
        }
    }

    /// Reads the `clipboard`, on a thread of its own, for the editor shown.
    pub(super) fn paste(&mut self, clipboard: fn() -> Result<String, String>) {
        if self.pasting.is_some() {
            return;
        }
        let dialog = self.dialog.is_some();
        let Some((_, draft)) = self.editing() else {
            return;
        };
        let text = draft.text().to_owned();
        let (done, read) = mpsc::channel();
        let started = std::thread::Builder::new()
            .name("clipboard".into())
            .spawn(move || {
                let _ = done.send(clipboard());
            });
        match started {
            Ok(_) => self.pasting = Some(Pasting { dialog, text, read }),
            Err(error) => {
                if let Some((_, draft)) = self.editing() {
                    draft.set_note(Note::Error(format!("Paste failed: {error}")));
                }
            }
        }
    }

    /// Ends a paste whose clipboard was read: as Scramjet's, it goes into the editor only if
    /// that is still shown and unchanged, as if pasted from the terminal.
    pub(super) fn pasted(&mut self) {
        let read = match self.pasting.as_ref().map(|pasting| pasting.read.try_recv()) {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(Ok(read)) => read,
            Some(Err(TryRecvError::Disconnected)) => Err("the clipboard failed".to_owned()),
        };
        let pasting = self.pasting.take().expect("checked above");
        if self.exiting || self.dialog.is_some() != pasting.dialog {
            return;
        }
        let Some((editor, draft)) = self
            .editing()
            .filter(|(_, draft)| draft.text() == pasting.text)
        else {
            return;
        };
        match read {
            Ok(text) => {
                editor.key(draft, Key::Paste(keys::clean(&text)), false);
            }
            Err(error) => draft.set_note(Note::Error(format!("Paste failed: {error}"))),
        }
    }
}

/// `text` as a CommonMark quote, `> ` before each line and `>` for a blank one, then a blank
/// line; on a line of its own unless `at_line_start`.
fn quoted(text: &str, at_line_start: bool) -> String {
    let mut quoted = String::new();
    if !at_line_start {
        quoted.push('\n');
    }
    for line in text.trim_end_matches('\n').split('\n') {
        match line.trim_end() {
            "" => quoted.push('>'),
            _ => quoted.extend(["> ", line]),
        }
        quoted.push('\n');
    }
    quoted.push('\n');
    quoted
}

#[cfg(test)]
mod tests;
