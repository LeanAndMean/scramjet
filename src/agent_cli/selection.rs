//! Text selected with the mouse in the full screen's conversation and the dock under it, as
//! Scramjet's retained view selects it: between the starts of the cells pressed and dragged to,
//! shown reversed, copied as displayed but for gutters, rules and the line breaks of wrapping.
//! Lines are the screen's (`lines`), which hold only style sequences besides the text.

use super::style::{self, Band};
use super::text::{FROM, JOINED, RULE, SPACE, UNTIL};
use std::ops::Range;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// A line of the screen, and what a copy of it holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Line {
    /// Its text and style sequences.
    pub(super) shown: String,
    /// The column its copy starts at; the cells before are a gutter.
    from: usize,
    /// The column its copy ends at, if not its end.
    until: Option<usize>,
    /// When the next line continues it, what goes between them in a copy.
    joined: Option<String>,
    /// A rule between blocks, which a copy leaves out.
    rule: bool,
    /// The background it is drawn on across the screen, if not the base.
    pub(super) band: Option<Band>,
    /// The markdown of the reply it shows, which its other lines share.
    pub(super) source: Option<Arc<str>>,
    /// The error it shows other than it came, as it came, which its other lines share and a
    /// copy of any of them holds.
    pub(super) original: Option<Arc<str>>,
    /// The page whose address it shows, which its cells after the gutter link to.
    pub(super) page: Option<Arc<str>>,
    /// The earlier session whose heading it shows, which a click on it opens or closes.
    pub(super) heading: Option<usize>,
}

impl Line {
    /// The columns within `left..right` that a copy of it holds, which a selection shows: none
    /// of a rule, nor of its gutter or what is at its right.
    pub(super) fn copied(&self, left: usize, right: usize) -> Option<(usize, usize)> {
        let right = right.min(self.until.unwrap_or(usize::MAX));
        (!self.rule).then_some((left.max(self.from), right))
    }
    /// `shown`, a rule that a copy leaves out.
    pub(super) fn rule(shown: &str) -> Self {
        Self {
            rule: true,
            ..row(shown)
        }
    }

    /// Whether a copy that goes on past its end puts something there, a line break or the
    /// space its wrapping took, which a selection then shows as one cell.
    pub(super) fn breaks(&self) -> bool {
        !self.rule && self.joined.as_ref().is_none_or(|joined| !joined.is_empty())
    }

    /// Whether it shows the same reply as `other`, or as it, none.
    pub(super) fn same_reply(&self, other: &Line) -> bool {
        match (&self.source, &other.source) {
            (Some(one), Some(other)) => Arc::ptr_eq(one, other),
            (one, other) => one.is_none() && other.is_none(),
        }
    }
}

/// The lines each reply of a rendering takes, with the reply's markdown, and those each error
/// shown other than it came takes, with the error as it came.
#[derive(Debug, Default)]
pub(super) struct Sources {
    pub(super) replies: Vec<(Range<usize>, Arc<str>)>,
    pub(super) originals: Vec<(Range<usize>, Arc<str>)>,
    pub(super) pages: Vec<(Range<usize>, Arc<str>)>,
    pub(super) headings: Vec<(Range<usize>, usize)>,
}

/// Gives the lines of `lines` in each of the ranges of `sources` what a copy of them takes.
pub(super) fn sourced(lines: &mut [Line], sources: &Sources) {
    let mut give = |ranges: &[(Range<usize>, Arc<str>)], original: bool| {
        for (range, source) in ranges {
            let end = range.end.min(lines.len());
            for line in lines
                .get_mut(range.start.min(end)..end)
                .into_iter()
                .flatten()
            {
                match original {
                    true => line.original = Some(source.clone()),
                    false => line.source = Some(source.clone()),
                }
            }
        }
    };
    give(&sources.replies, false);
    give(&sources.originals, true);
    for (range, page) in &sources.pages {
        let end = range.end.min(lines.len());
        for line in &mut lines[range.start.min(end)..end] {
            line.page = Some(page.clone());
        }
    }
    for (range, id) in &sources.headings {
        let end = range.end.min(lines.len());
        for line in &mut lines[range.start.min(end)..end] {
            line.heading = Some(*id);
        }
    }
}

/// `shown`, a row of `line`, its cells from `line`'s gutter on an OSC 8 link to its page, which
/// a terminal that knows them opens on a click, the address wrapped or not. An address with
/// anything but printable ASCII in it, which could end the sequence, is left unlinked.
pub(super) fn linked(shown: String, line: &Line) -> String {
    let Some(page) = line
        .page
        .as_deref()
        .filter(|page| !page.is_empty() && page.bytes().all(|byte| byte.is_ascii_graphic()))
    else {
        return shown;
    };
    let (mut linked, mut at, mut opened) = (String::new(), 0, false);
    for piece in pieces(&shown) {
        match piece {
            Piece::Style(sequence) => linked += sequence,
            Piece::Cell(cell, width) => {
                if !opened && at >= line.from && !cell.trim().is_empty() {
                    linked += &format!("\x1b]8;;{page}\x1b\\");
                    opened = true;
                }
                linked += cell;
                at += width;
            }
        }
    }
    if opened {
        linked += "\x1b]8;;\x1b\\";
    }
    linked
}

/// The lines of rendered text, each ending its styles and starting with those still on from the
/// lines before, so that any of them can be drawn first. Only style sequences are kept of the
/// escape sequences, and no other control characters; the marks of `text::FROM` say what a
/// copy holds.
pub(super) fn lines(text: &str) -> Vec<Line> {
    let text = text.trim_end_matches('\n');
    match text.is_empty() {
        true => Vec::new(),
        false => split(text.split('\n')),
    }
}

/// As `lines`, a line for each of `rows`.
pub(super) fn rows(rows: &[impl AsRef<str>]) -> Vec<Line> {
    split(rows.iter().map(AsRef::as_ref))
}

/// As `lines`, the line of a row.
pub(super) fn row(shown: &str) -> Line {
    split(std::iter::once(shown)).pop().unwrap_or_default()
}

/// As `lines`, for `text` that what follows can be split apart from: it ends a row and leaves no
/// style on. Also the blank rows it ends with, which `lines` leaves out, as a count of the
/// lines `lines` gives.
pub(super) fn settled(text: &str) -> Option<(Vec<Line>, usize)> {
    let rows = match text.strip_suffix('\n') {
        Some(rows) => rows,
        None if text.is_empty() => return Some((Vec::new(), 0)),
        None => return None,
    };
    let (lines, active) = split_open(rows.split('\n'));
    let trimmed = text.trim_end_matches('\n');
    let count = match trimmed.is_empty() {
        true => 0,
        false => trimmed.split('\n').count(),
    };
    active.is_empty().then_some((lines, count))
}

fn split<'a>(rows: impl Iterator<Item = &'a str>) -> Vec<Line> {
    split_open(rows).0
}

/// As `split`, with the style sequences still on after the last row.
fn split_open<'a>(rows: impl Iterator<Item = &'a str>) -> (Vec<Line>, String) {
    let mut active = String::new();
    let mut lines: Vec<Line> = Vec::new();
    for line in rows {
        let mut shown = active.clone();
        let (mut column, mut from, mut joined, mut rule) = (0, 0, None::<String>, false);
        let (mut band, mut until) = (None, None);
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\x1b' if chars.peek() == Some(&'[') => {
                    chars.next();
                    let mut sequence = String::from("\x1b[");
                    for c in chars.by_ref() {
                        sequence.push(c);
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                    if sequence.ends_with('m') {
                        if sequence == style::RESET || sequence == "\x1b[m" {
                            active.clear();
                        } else {
                            active += &sequence;
                        }
                        shown += &sequence;
                    }
                }
                '\t' => {
                    shown += "    ";
                    column += 4;
                }
                FROM => from = column,
                RULE => rule = true,
                UNTIL => until = Some(column),
                JOINED => {
                    from = column;
                    joined = Some(String::new());
                }
                SPACE => joined.iter_mut().for_each(|joined| joined.push(' ')),
                c if let Some(marked) = Band::marked(c) => band = Some(marked),
                c if c.is_control() => {}
                c => {
                    shown.push(c);
                    column += c.width().unwrap_or(0);
                }
            }
        }
        if !active.is_empty() {
            shown += style::RESET;
        }
        if let Some(previous) = lines.last_mut().filter(|_| joined.is_some()) {
            previous.joined = joined;
        }
        lines.push(Line {
            shown,
            from,
            until,
            joined: None,
            rule,
            band,
            source: None,
            original: None,
            page: None,
            heading: None,
        });
    }
    (lines, active)
}

enum Piece<'a> {
    /// A style sequence, which takes no columns.
    Style(&'a str),
    /// A grapheme and the columns it takes.
    Cell(&'a str, usize),
}

fn pieces(line: &str) -> Vec<Piece<'_>> {
    let mut pieces = Vec::new();
    let mut rest = line;
    while !rest.is_empty() {
        let length = match rest.strip_prefix("\x1b[") {
            Some(sequence) => {
                let end = sequence.find(|c: char| ('@'..='~').contains(&c));
                2 + end.map_or(sequence.len(), |end| end + 1)
            }
            None if rest.starts_with('\x1b') => 1,
            None => {
                let text = &rest[..rest.find('\x1b').unwrap_or(rest.len())];
                pieces.extend(
                    text.graphemes(true)
                        .map(|cell| Piece::Cell(cell, cell.width())),
                );
                rest = &rest[text.len()..];
                continue;
            }
        };
        pieces.push(Piece::Style(&rest[..length]));
        rest = &rest[length..];
    }
    pieces
}

/// Where a press or drag at `column` falls in `line`: the start of the cell under it, or the
/// line's end past it.
pub(super) fn snap(line: &str, column: usize) -> usize {
    let mut at = 0;
    for piece in pieces(line) {
        if let Piece::Cell(_, width) = piece {
            if at + width > column {
                break;
            }
            at += width;
        }
    }
    at
}

/// The columns `line`'s cells take.
pub(super) fn width(line: &str) -> usize {
    (pieces(line).into_iter())
        .map(|piece| match piece {
            Piece::Cell(_, width) => width,
            Piece::Style(_) => 0,
        })
        .sum()
}

/// What a double click at `column` selects in `line`, as in Scramjet: the run of cells of the
/// same kind (whitespace, punctuation or other) around the cell there, from its first column
/// to after its last; `None` past the line's end.
pub(super) fn word(line: &str, column: usize) -> Option<(usize, usize)> {
    let cells = cells(line);
    let index = cells
        .iter()
        .position(|&(start, end, _)| start <= column && column < end)?;
    let same = cells[index].2;
    let first = (cells[..index].iter())
        .rposition(|cell| cell.2 != same)
        .map_or(0, |before| before + 1);
    let last = (cells[index..].iter())
        .position(|cell| cell.2 != same)
        .map_or(cells.len(), |after| index + after)
        - 1;
    Some((cells[first].0, cells[last].1))
}

/// The cells of `line`: their first column, the column after them and their kind.
fn cells(line: &str) -> Vec<(usize, usize, u8)> {
    let mut cells = Vec::new();
    let mut at = 0;
    for piece in pieces(line) {
        if let Piece::Cell(cell, width) = piece {
            cells.push((at, at + width, kind(cell)));
            at += width;
        }
    }
    cells
}

/// The edge of the cell after (`forward`) or before `column` in `line`.
pub(super) fn step(line: &str, column: usize, forward: bool) -> usize {
    let cells = cells(line);
    match forward {
        true => (cells.iter())
            .find(|&&(_, end, _)| end > column)
            .map_or(column, |&(_, end, _)| end),
        false => (cells.iter().rev())
            .find(|&&(start, _, _)| start < column)
            .map_or(0, |&(start, _, _)| start),
    }
}

/// Where a move by a word from `column` in `line` goes, as in editors: past the whitespace,
/// then past the run of cells of the kind after it (`forward`) or before it.
pub(super) fn word_step(line: &str, column: usize, forward: bool) -> usize {
    let cells = cells(line);
    let mut ahead: Vec<_> = match forward {
        true => (cells.iter()).filter(|cell| cell.0 >= column).collect(),
        false => (cells.iter().rev())
            .filter(|cell| cell.1 <= column)
            .collect(),
    };
    let blank = ahead.iter().take_while(|cell| cell.2 == 0).count();
    let rest = ahead.split_off(blank);
    let kind = rest.first().map(|cell| cell.2);
    let taken = rest.iter().take_while(|cell| Some(cell.2) == kind).count();
    match (
        forward,
        ahead
            .into_iter()
            .chain(rest)
            .nth((blank + taken).max(1) - 1),
    ) {
        (_, None) => column,
        (true, Some(cell)) => cell.1,
        (false, Some(cell)) => cell.0,
    }
}

/// Scramjet's kinds of cell for a double click: 0 whitespace, 1 punctuation, 2 other.
pub(super) fn kind(cell: &str) -> u8 {
    const PUNCTUATION: &str = "(){}[]<>.,;:'\"!?+-=*/\\|&%^$#@~`";
    if cell.chars().any(char::is_whitespace) {
        0
    } else if cell.chars().any(|c| PUNCTUATION.contains(c)) {
        1
    } else {
        2
    }
}

/// The text of `line`'s cells that start from `left` and before `right`.
fn cut(line: &str, left: usize, right: usize) -> String {
    let mut at = 0;
    let mut text = String::new();
    for piece in pieces(line) {
        if let Piece::Cell(cell, width) = piece {
            if (left..right).contains(&at) {
                text.push_str(cell);
            }
            at += width;
        }
    }
    text
}

/// `line` with its cells from `left` and before `right` shown selected: reversed, without their
/// own styles, which come back after them.
pub(super) fn highlight(line: &str, left: usize, right: usize) -> String {
    let mut shown = String::new();
    // The styles in effect where the selection ends.
    let mut active = String::new();
    let (mut at, mut opened, mut closed) = (0, false, false);
    for piece in pieces(line) {
        match piece {
            Piece::Style(sequence) => {
                if sequence == style::RESET || sequence == "\x1b[m" {
                    active.clear();
                } else {
                    active.push_str(sequence);
                }
                if !opened || closed {
                    shown.push_str(sequence);
                }
            }
            Piece::Cell(cell, width) => {
                if !opened && (left..right).contains(&at) {
                    shown += style::RESET;
                    shown += style::SELECTION.get();
                    opened = true;
                }
                if opened && !closed && at >= right {
                    shown += style::RESET;
                    shown += &active;
                    closed = true;
                }
                shown.push_str(cell);
                at += width;
            }
        }
    }
    if opened && !closed {
        shown += style::RESET;
    }
    shown
}

/// The text selected in `lines`, from column `left` of the first to before column `right` of
/// the last, without gutters and rules: a line each, without their trailing spaces, but for a
/// line that the next continues, which they join as it says.
pub(super) fn text(lines: &[Line], left: usize, right: usize) -> String {
    let last = lines.len().saturating_sub(1);
    let mut text = String::new();
    // What goes between the line copied last and the next.
    let mut between = "";
    for (index, line) in lines.iter().enumerate().filter(|(_, line)| !line.rule) {
        let from = if index == 0 { left } else { 0 }.max(line.from);
        let to = if index == last { right } else { usize::MAX };
        let to = to.min(line.until.unwrap_or(usize::MAX));
        let cut = cut(&line.shown, from, to);
        text += between;
        match &line.joined {
            Some(joined) if index < last => {
                text += &cut;
                between = joined;
            }
            _ => {
                text += cut.trim_end();
                between = "\n";
            }
        }
    }
    text
}

#[cfg(test)]
mod tests;
