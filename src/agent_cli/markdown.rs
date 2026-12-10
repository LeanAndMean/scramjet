//! Turns the markdown of streamed replies into terminal styles, as Scramjet renders them: strong,
//! emphasized and struck text, code spans, links, headings, lists, block quotes, rules, fenced and
//! indented code blocks, highlighted when they name their language, tables and line breaks. A
//! marker is shown as typed unless its span closes in the same paragraph, so text after an
//! opening marker waits until the span closes or the paragraph ends. A table's lines wait until it ends, as its
//! columns are fitted to all its rows, and so does a highlighted code line. A blank line waits for
//! the next, as Scramjet shows a run of them as one, and none between a list's items; and, as
//! Scramjet's, blocks the text did not separate are shown with a blank line between them.

use super::highlight::{self, Highlighter};
use super::selection;
use super::style::{
    CODE, CODE_BLOCK, CODE_FENCE, EMPHASIS, HEADING, HORIZONTAL_RULE, LINK, LINK_URL, LIST_BULLET,
    QUOTE, QUOTE_BORDER, RESET, STRONG, STRONG_EMPHASIS, STRUCK, TITLE,
};
use super::text::{FROM, HANG, JOINED, RULE, SPACE, Wrap, columns, plain};
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, PartialEq)]
enum Line {
    /// Not yet known what the line is.
    Start,
    /// Text in the style of a paragraph (none), a heading or a quote.
    Text(&'static str),
    Code,
    /// A fence line, shown once it ends.
    Fence,
    /// A table's line, or one that may start a table, kept whole until the table ends.
    Held,
    /// A horizontal rule, already shown.
    Rule,
    /// A line whose text goes on in the open quote, its `>` taken off; and whether the space
    /// after the `>` may still come.
    Quote(bool),
}

/// What the start of a line shows it is.
enum Kind {
    Text,
    Heading(usize),
    Quote,
    /// A line of text that goes on in the open quote's paragraph, as CommonMark's lazy lines.
    Lazy,
    Item,
    Rule,
    Held,
    Code,
    Fence,
    /// The first line of a code block indented by four columns.
    Indented,
}

/// The block a line is in, as far as the blank lines between blocks go.
#[derive(Clone, Copy, PartialEq)]
enum Block {
    Paragraph,
    Heading,
    Quote,
    List,
    Rule,
    Code,
    Table,
}

/// Whether Scramjet shows a blank line between a block after `previous` and the `next` the text
/// did not separate: after anything but a list, unless a paragraph or quote goes on, or a list
/// follows a paragraph.
fn separated(previous: Option<Block>, next: Block) -> bool {
    match previous {
        None | Some(Block::List) => false,
        Some(Block::Paragraph) => !matches!(next, Block::Paragraph | Block::List),
        Some(Block::Quote) => next != Block::Quote,
        Some(_) => true,
    }
}

/// What a task item's text starts with.
const TASKS: [&str; 3] = ["[ ] ", "[x] ", "[X] "];

/// Where an open code block's lines start, as Scramjet indents them under their fence.
const CODE_INDENT: &str = "  ";

/// The fence of an open code block.
#[derive(Clone, Copy)]
struct Fence {
    marker: char,
    length: usize,
    /// The spaces before it, which its lines lose as many of theirs.
    indent: usize,
    /// The spaces before it as shown, which its lines are shown after.
    shown: usize,
    /// A block of lines indented by `indent`, which has no fence and ends at a line indented
    /// less; its blank lines wait, as Scramjet shows only those between its lines.
    indented: bool,
    /// An indented block a quote's lazy line opened, as marked's, which keeps the quote's next
    /// lazy lines in the quote.
    lazy: bool,
}

/// An open list. As Scramjet's, each level is four columns in, an ordered list is numbered from
/// its first item, and its items' other lines are under their text.
struct List {
    /// What its items' markers end with: `-`, `*`, `+`, or the `.` or `)` after a number.
    marker: char,
    /// The current item's number, in an ordered list.
    number: Option<u64>,
    /// The column the current item's text starts at, as written and as shown.
    written: usize,
    shown: usize,
}

pub struct Markdown {
    enabled: bool,
    /// Code lines' indents are marked as a gutter for the full screen's copy (`text::FROM`).
    marked: bool,
    /// The style of the whole block, restored after each styled part.
    base: &'static str,
    /// The columns rules and tables fit in; zero leaves them unbounded.
    width: usize,
    line: Line,
    /// The part of the current line not yet rendered.
    pending: String,
    /// The character before `pending` on its line, which decides whether a marker opens a span.
    before: Option<char>,
    /// The open code block, and its highlighter if it names a language.
    block: Option<Fence>,
    code: Option<Highlighter>,
    /// The current line was ended (`end_line`) and its newline not yet pushed; and it was held.
    ended: bool,
    held: bool,
    table: Option<Table>,
    lists: Vec<List>,
    /// The line before can go on in a line not indented under its item's text, as a paragraph.
    lazy: bool,
    /// The current line came to this quote's renderer without its `>`, as a lazy line. As
    /// Scramjet's, it ends a table's rows, and is no delimiter under a header that had its `>`.
    lazily: bool,
    /// The current line came lazily, as each since the last line with its `>`, all indented by
    /// four columns or more: as marked's, indented code going on with the quote's paragraph.
    folding: bool,
    /// The current line's indent as written.
    indent: usize,
    /// The ended line was blank; and the blank lines whose newlines wait for the next line.
    blank: bool,
    blanks: usize,
    /// The block of the line before, outside the lines of a table not yet shown.
    previous: Option<Block>,
    /// The line starting may be shown after a blank line between blocks: none came before it and
    /// it is not in a list.
    separable: bool,
    /// The open block quote, whose lines go on in a renderer of their own.
    quote: Option<Box<Quote>>,
    /// The current line, or the ended one whose newline has not come, goes on in the quote.
    quoting: bool,
    /// The style of paragraphs and items: none, or a quote's.
    plain: &'static str,
    /// The line before ended in a backslash, a line break if the next line goes on with its
    /// text and shown otherwise: the style it is shown in, and whether its newline came.
    broken: Option<(&'static str, bool)>,
    /// The end of the paragraph's line before, from a span it did not close, which waits for
    /// the next line to close it.
    carry: Option<Carry>,
}

struct Carry {
    text: String,
    /// The character before `text`, as `Markdown::before`.
    before: Option<char>,
    style: &'static str,
    /// Its line's newline came.
    newline: bool,
}

/// A block quote: its content rendered as blocks of their own, as Scramjet's, each line shown
/// after `lead`, the indent of the item it is in and a border.
struct Quote {
    inner: Markdown,
    lead: String,
    /// The bullet of the item it opens, which its first line shows in place of `lead`'s indent,
    /// the border starting at `border` in `lead`.
    bullet: Option<String>,
    border: usize,
    /// A line of the quote started and its lead is not shown yet.
    owed: bool,
}

impl Quote {
    /// The quote's rendered `text`, each line after its lead.
    fn show(&mut self, text: &str) -> String {
        let mut out = String::new();
        for c in text.chars() {
            if std::mem::take(&mut self.owed) {
                match self.bullet.take() {
                    Some(bullet) => out += &(bullet + &self.lead[self.border..]),
                    None => out += &self.lead,
                }
                if c == '\n' {
                    out += &format!("{RESET}{}", self.inner.base);
                }
            }
            out.push(c);
            self.owed = c == '\n';
        }
        out
    }
}

/// A table's lines so far, or the one line that may start a table.
struct Table {
    /// The spaces its lines start with.
    indent: usize,
    /// Its lines as written, shown as they are when the table cannot fit.
    lines: Vec<String>,
    header: Vec<String>,
    /// Its rows' cells, once its delimiter row came.
    rows: Option<Vec<Vec<String>>>,
    /// A newline followed its last line.
    newline: bool,
    /// A blank line between blocks can go before it (`Markdown::separable`).
    separable: bool,
    /// Each of its lines came lazily (`Markdown::lazily`), so lazy lines go on in it.
    lazy: bool,
}

enum Span {
    Plain,
    /// More text is needed to decide.
    Wait,
    Literal(usize),
    /// A backslash before punctuation, which shows the punctuation as typed.
    Escaped,
    Code {
        content: String,
        end: usize,
    },
    Styled {
        style: &'static str,
        inner: (usize, usize),
        end: usize,
    },
    Link {
        text: (usize, usize),
        url: String,
        end: usize,
    },
    /// An address written as it is linked.
    Url {
        url: String,
        end: usize,
    },
}

impl Markdown {
    /// A disabled renderer passes text through unchanged.
    pub fn new(enabled: bool, base: &'static str, width: usize) -> Self {
        Self {
            enabled,
            marked: false,
            base,
            width,
            line: Line::Start,
            pending: String::new(),
            before: None,
            block: None,
            code: None,
            ended: false,
            held: false,
            table: None,
            lists: Vec::new(),
            lazy: false,
            lazily: false,
            folding: false,
            indent: 0,
            blank: false,
            blanks: 0,
            previous: None,
            separable: false,
            quote: None,
            quoting: false,
            plain: "",
            broken: None,
            carry: None,
        }
    }

    /// The renderer, marking the indent of code lines for a copy (`text::FROM`) if `marked`; the
    /// text it is given then loses its own marks.
    pub fn marking(self, marked: bool) -> Self {
        Self { marked, ..self }
    }

    pub fn push(&mut self, text: &str) -> String {
        if !self.enabled {
            return text.to_owned();
        }
        let text = match self.marked {
            true => text.replace([FROM, JOINED, SPACE, RULE, HANG], ""),
            false => text.replace(HANG, ""),
        };
        let mut out = String::new();
        let mut lines = text.split('\n');
        if let Some(first) = lines.next() {
            self.pending.push_str(first);
            out += &self.advance(false);
        }
        for line in lines {
            out += &self.end_line();
            out += &self.newline();
            self.pending.push_str(line);
            out += &self.advance(false);
        }
        out
    }

    /// Renders the rest of the current line, which a newline not yet pushed has ended.
    pub fn end_line(&mut self) -> String {
        if !self.enabled || self.ended {
            return String::new();
        }
        let backslashes = self
            .pending
            .chars()
            .rev()
            .take_while(|&c| c == '\\')
            .count();
        if let Line::Text(style) = self.line
            && backslashes % 2 == 1
            && self.previous != Some(Block::Heading)
        {
            self.pending.pop();
            self.broken = Some((style, false));
        }
        // As CommonMark's, a span goes on in the paragraph's next line.
        let mut out = String::new();
        if let Line::Text(style) = self.line
            && self.broken.is_none()
            && matches!(self.previous, Some(Block::Paragraph | Block::List))
        {
            out = self.inline(false, style);
            let mut chars: Vec<char> = self.before.into_iter().collect();
            let from = chars.len();
            chars.extend(self.pending.chars());
            let open = from < chars.len() && matches!(span(&chars, from, true), Span::Literal(_));
            if open && self.pending.starts_with(['`', '*', '_', '~']) {
                self.carry = Some(Carry {
                    text: std::mem::take(&mut self.pending),
                    before: self.before,
                    style,
                    newline: false,
                });
                return self.ended_line(out);
            }
        }
        out += &self.advance(true);
        match self.line {
            // A blank line, or one of spaces, which in a code block show after its indent.
            Line::Start => {
                out += &self.release();
                out += &self.flush_table();
                let mut line = std::mem::take(&mut self.pending);
                let Some(fence) = self.block.filter(|fence| !fence.indented) else {
                    out += &self.close_quote();
                    self.blank = true;
                    self.lazy = false;
                    return self.ended_line(out);
                };
                line.drain(..line.len().min(fence.indent));
                if !line.is_empty() {
                    out += &self.code_indent(fence);
                }
                match &mut self.code {
                    Some(code) => out += &code.line(&line),
                    None => out += &line,
                }
            }
            // As Scramjet's, a fence shows as ```, with the info after the opening one.
            Line::Fence => {
                let fence = std::mem::take(&mut self.pending);
                let marker = fence.trim_start();
                let c = marker.chars().next().unwrap_or('`');
                let length = marker.chars().take_while(|&m| m == c).count();
                let info = marker[length..].trim();
                let opened = Fence {
                    marker: c,
                    length,
                    indent: self.indent,
                    shown: fence.len() - marker.len(),
                    indented: false,
                    lazy: false,
                };
                let (shown, info) = match self.block.take() {
                    Some(open) => (open, ""),
                    None => {
                        self.block = Some(opened);
                        (opened, info)
                    }
                };
                let language = self.block.and_then(|_| highlight::named(info));
                self.code = language.map(|language| Highlighter::new(language, self.base));
                out += &self.fence(shown, info);
            }
            Line::Held => {
                let line = std::mem::take(&mut self.pending);
                out += &self.hold(line);
                self.held = true;
            }
            Line::Quote(_) => {
                if let Some(quote) = &mut self.quote {
                    let text = quote.inner.end_line();
                    out += &quote.show(&text);
                }
            }
            Line::Text("") | Line::Rule => {}
            Line::Code if self.code.is_some() => {}
            Line::Text(_) | Line::Code => out += &format!("{RESET}{}", self.base),
        }
        self.ended_line(out)
    }

    /// The carried text, its spans that did not close shown as typed, and its newline.
    fn release(&mut self) -> String {
        let Some(carry) = self.carry.take() else {
            return String::new();
        };
        let restore = format!("{RESET}{}{}", self.base, carry.style);
        let mut chars: Vec<char> = carry.before.into_iter().collect();
        let from = chars.len();
        chars.extend(carry.text.chars());
        let end = self.line_end(carry.style);
        let mut out = spans(&chars, from, true, &restore, Some(&end)).0 + &end;
        if carry.newline {
            out.push('\n');
        }
        out
    }

    /// What ends a text line in `style`.
    fn line_end(&self, style: &str) -> String {
        match style {
            "" => String::new(),
            _ => format!("{RESET}{}", self.base),
        }
    }

    fn ended_line(&mut self, out: String) -> String {
        self.line = Line::Start;
        self.before = None;
        self.ended = true;
        out
    }

    /// Renders what is left at the end of the block, and, as Scramjet's, the closing fence of a
    /// code block left open.
    pub fn finish(&mut self) -> String {
        let empty = !self.ended && self.line == Line::Start && self.pending.is_empty();
        let mut out = self.end_line();
        out += &self.release();
        out += &self.close_quote();
        self.quoting = false;
        if let Some((style, newline)) = self.broken.take() {
            out += &self.backslash(style);
            out += if newline { "\n" } else { "" };
        }
        out += &self.flush_table();
        if let Some(fence) = self.block.take() {
            if !empty {
                out.push('\n');
            }
            out += &self.fence(fence, "");
        }
        out += &"\n".repeat(self.blanks);
        self.code = None;
        self.ended = false;
        self.held = false;
        self.lists.clear();
        self.lazy = false;
        self.blank = false;
        self.blanks = 0;
        self.previous = None;
        out
    }

    /// Ends the open quote, without the blank lines it ended with, as Scramjet's.
    fn close_quote(&mut self) -> String {
        let Some(mut quote) = self.quote.take() else {
            return String::new();
        };
        // A table's lines held until this blank or lazy line show with it; a line not started
        // is not ended, so that a code block's fence closes on it, ending it as Scramjet's.
        let inner = &mut quote.inner;
        let fresh = !inner.ended && inner.line == Line::Start && inner.pending.is_empty();
        let mut text = match fresh {
            true => String::new(),
            false => inner.end_line(),
        };
        let closed = fresh && inner.block.is_some();
        // An item's quote that showed nothing still shows the item, as Scramjet's.
        let ended = inner.blank || inner.blanks > 0;
        inner.blanks = 0;
        text += &inner.finish();
        if closed {
            text.push('\n');
        }
        let shown = quote.show(&text);
        match quote.bullet {
            Some(bullet) => bullet + if ended { "\n" } else { "" },
            None => shown,
        }
    }

    /// Whether a line of text or a table's goes on in the paragraph or table the text before
    /// ended in, as CommonMark's lazy lines, in the innermost quote.
    fn continues(&self) -> bool {
        let lazy_code = |fence: Fence| fence.lazy && self.lazily;
        if self.blank || self.blanks > 0 || self.block.is_some_and(|fence| !lazy_code(fence)) {
            return false;
        }
        match &self.quote {
            Some(quote) => quote.inner.continues(),
            None if self.block.is_some() => true,
            // As Scramjet's, a quoted table's rows end there, and the line goes on in the quote.
            None if self.table.is_some() => true,
            // As marked's, whose quotes take lazy lines after a heading or rule too, as blocks.
            None if matches!(self.previous, Some(Block::Heading | Block::Rule)) => true,
            None => self.lazy && matches!(self.previous, Some(Block::Paragraph | Block::List)),
        }
    }

    /// The style in effect, to set again after other output reset it.
    pub fn reopen(&self) -> String {
        if !self.enabled {
            return String::new();
        }
        let line = match self.line {
            Line::Quote(_) => match &self.quote {
                Some(quote) => return quote.inner.reopen(),
                None => "",
            },
            Line::Text(style) => style,
            Line::Code if self.code.is_none() => CODE_BLOCK.get(),
            _ => "",
        };
        format!("{}{line}", self.base)
    }

    /// A line's last backslash, which did not break it, in the line's `style`.
    fn backslash(&self, style: &str) -> String {
        match style {
            "" => "\\".into(),
            style => format!("{style}\\{RESET}{}", self.base),
        }
    }

    /// A fence line: its indent, then ``` and the info string it was given.
    fn fence(&self, fence: Fence, info: &str) -> String {
        let indent = " ".repeat(fence.shown);
        format!("{indent}{CODE_FENCE}```{info}{RESET}{}", self.base)
    }

    /// What a line of the code block under `fence` starts with: its fence's indent and two
    /// columns more, a gutter for a copy.
    fn code_indent(&self, fence: Fence) -> String {
        let gutter = " ".repeat(fence.shown) + CODE_INDENT;
        match self.marked {
            true => format!("{gutter}{FROM}"),
            false => gutter,
        }
    }

    /// The newline after an ended line, which waits with a table's line or a blank line.
    fn newline(&mut self) -> String {
        self.ended = false;
        if std::mem::take(&mut self.quoting)
            && let Some(quote) = &mut self.quote
        {
            let text = quote.inner.push("\n");
            return quote.show(&text);
        }
        if let Some(carry) = &mut self.carry {
            carry.newline = true;
            return String::new();
        }
        if std::mem::take(&mut self.blank) {
            self.blanks += 1;
            return String::new();
        }
        if let Some((_, newline)) = &mut self.broken {
            *newline = true;
            return String::new();
        }
        if !std::mem::take(&mut self.held) {
            return "\n".into();
        }
        if let Some(table) = &mut self.table {
            table.newline = true;
        }
        String::new()
    }

    fn advance(&mut self, ended: bool) -> String {
        let mut out = String::new();
        if self.line == Line::Start {
            let Some(kind) = self.decide(ended) else {
                return out;
            };
            let joined = matches!(kind, Kind::Text) && self.blanks == 0 && self.carry.is_some();
            if !joined {
                out += &self.release();
            }
            let lazy = || (self.quote.as_ref()).is_some_and(|q| q.inner.continues());
            let kind = match kind {
                Kind::Text | Kind::Held if lazy() => Kind::Lazy,
                kind => kind,
            };
            if !matches!(kind, Kind::Quote | Kind::Lazy) {
                out += &self.close_quote();
            }
            // As CommonMark's hard line break: a backslash before a line its text goes on in.
            if let Some((style, newline)) = self.broken.take() {
                let goes_on = self.blanks == 0 && matches!(kind, Kind::Text);
                if !goes_on {
                    out += &self.backslash(style);
                }
                out += if newline { "\n" } else { "" };
            }
            // As marked's indented code, which takes the blank lines after it: an item shows
            // none before its next line, where the top level and a quote separate the blocks.
            let mut code_in_item = None;
            if let Some(fence) = self.block.filter(|fence| fence.indented) {
                match kind {
                    Kind::Code => out += &"\n".repeat(std::mem::take(&mut self.blanks)),
                    _ => {
                        out += &self.fence(fence, "");
                        out.push('\n');
                        self.block = None;
                        code_in_item = Some(self.lists.len()).filter(|&depth| depth > 0);
                    }
                }
            }
            if !matches!(kind, Kind::Held) {
                out += &self.flush_table();
            }
            let listed = !self.lists.is_empty();
            let block = self.block_of(&kind);
            let next_item = self.place(&kind);
            let mut blanks = std::mem::take(&mut self.blanks);
            if code_in_item.is_some_and(|depth| self.lists.len() >= depth) {
                blanks = 0;
            }
            self.separable = blanks == 0 && !listed;
            match blanks {
                0 if !listed && block.is_some_and(|b| separated(self.previous, b)) => {
                    out.push('\n')
                }
                0 => {}
                1 if next_item => {}
                _ => out.push('\n'),
            }
            if let Some(block) = block {
                self.previous = Some(block);
            }
            let shown = out.len();
            self.line = self.start(kind, &mut out);
            if let Some(carry) = self.carry.take() {
                let lead = out.split_off(shown);
                self.pending = format!("{}\n{lead}{}", carry.text, self.pending);
                self.before = carry.before;
            }
        }
        match self.line {
            Line::Start | Line::Fence | Line::Held | Line::Rule => {}
            Line::Code => match &mut self.code {
                None => out += &std::mem::take(&mut self.pending),
                Some(code) if ended => out += &code.line(&std::mem::take(&mut self.pending)),
                Some(_) => {}
            },
            Line::Text(style) => out += &self.inline(ended, style),
            Line::Quote(space) => {
                if space && !self.pending.is_empty() {
                    if self.pending.starts_with(' ') {
                        self.pending.remove(0);
                    }
                    self.line = Line::Quote(false);
                }
                let text = std::mem::take(&mut self.pending);
                if let Some(quote) = self.quote.as_mut().filter(|_| !text.is_empty()) {
                    let shown = quote.inner.push(&text);
                    out += &quote.show(&shown);
                }
            }
        }
        out
    }

    /// What the current line is, once its start shows it.
    fn decide(&self, ended: bool) -> Option<Kind> {
        let text = self.pending.trim_start_matches(' ');
        if text.is_empty() {
            return None;
        }
        let indent = self.pending.len() - text.len();
        match self.block {
            Some(fence) if fence.indented && indent >= fence.indent => return Some(Kind::Code),
            Some(fence) if fence.indented => {}
            Some(fence) => return self.fenced(fence, text, ended),
            None => {}
        }
        if text.starts_with("```") || text.starts_with("~~~") {
            return Some(Kind::Fence);
        }
        if !ended && ["`", "``", "~", "~~"].contains(&text) {
            return None;
        }
        let item = self.lists[..self.within(indent)].last();
        let relative = indent - item.map_or(0, |list| list.written);
        // As marked's tables, whose rows go on in any line that starts no other block.
        let rows = (self.table.as_ref()).filter(|table| table.rows.is_some());
        let row = rows.is_some_and(|table| table.lazy || !self.lazily);
        // As CommonMark's indented code, which cannot go on with a paragraph's text.
        if relative >= 4 && (!self.lazy || rows.is_some()) {
            return Some(Kind::Indented);
        }
        if relative < 4 {
            if text.starts_with('|') {
                return Some(Kind::Held);
            }
            if text.starts_with('>') {
                return Some(Kind::Quote);
            }
            let first = text.chars().next().filter(|c| matches!(c, '-' | '*' | '_'));
            if let Some(c) = first.filter(|&c| text.chars().all(|m| m == c || m == ' ')) {
                if !ended {
                    return None;
                }
                if text.matches(c).count() >= 3 {
                    return Some(Kind::Rule);
                }
            }
            let level = text.chars().take_while(|&c| c == '#').count();
            if (1..=6).contains(&level) {
                match text[level..].chars().next() {
                    None if !ended => return None,
                    Some(' ') => return Some(Kind::Heading(level)),
                    _ => {}
                }
            }
        }
        let digits = text.bytes().take_while(u8::is_ascii_digit).count();
        let marker = match text.as_bytes()[0] {
            b'-' | b'*' | b'+' => 1,
            _ if digits > 9 => 0,
            _ if digits == text.len() && !ended => return None,
            _ if digits > 0 && matches!(text.as_bytes().get(digits), Some(b'.' | b')')) => {
                digits + 1
            }
            _ => 0,
        };
        if marker > 0 {
            let content = text[marker..].trim_start_matches(' ');
            let after = |task: &&str| content.strip_prefix(task);
            let partial = content.is_empty()
                || (TASKS.iter())
                    .any(|task| task.len() > content.len() && task.starts_with(content))
                || (TASKS.iter().filter_map(after))
                    .any(|rest| rest.trim_start_matches(' ').is_empty());
            match text[marker..].chars().next() {
                Some(' ') if partial && !ended => return None,
                Some(' ') => return Some(Kind::Item),
                None if !ended => return None,
                _ => {}
            }
        }
        Some(if row { Kind::Held } else { Kind::Text })
    }

    /// What a line in the code block under `fence` is: its closing fence, or code.
    fn fenced(&self, fence: Fence, text: &str, ended: bool) -> Option<Kind> {
        let run = text.chars().take_while(|&m| m == fence.marker).count();
        if text[run..].trim_end_matches(' ').is_empty() && !ended {
            return None;
        }
        let closing = run >= fence.length && text[run..].trim_end_matches(' ').is_empty();
        Some(if closing { Kind::Fence } else { Kind::Code })
    }

    /// The block a line starting as `kind` is in, unless it is in a code block or may be in a
    /// table, which its next line decides.
    fn block_of(&self, kind: &Kind) -> Option<Block> {
        if self.block.is_some() {
            return None;
        }
        Some(match kind {
            Kind::Text => Block::Paragraph,
            Kind::Heading(_) => Block::Heading,
            Kind::Quote | Kind::Lazy => Block::Quote,
            Kind::Item => Block::List,
            Kind::Rule => Block::Rule,
            Kind::Fence | Kind::Code | Kind::Indented => Block::Code,
            Kind::Held => return None,
        })
    }

    /// How many of the open lists have a line indented by `indent` within their current item.
    fn within(&self, indent: usize) -> usize {
        let lists = self.lists.iter();
        lists.take_while(|list| indent >= list.written).count()
    }

    /// Places a line that starts as `kind` in the open lists, ending those it is not within, and
    /// puts it under the text of the item it is in; returns whether it is the next item of an
    /// open list.
    fn place(&mut self, kind: &Kind) -> bool {
        let text = self.pending.trim_start_matches(' ');
        let indent = self.pending.len() - text.len();
        self.indent = indent;
        if self.block.is_some() {
            return false;
        }
        let lazy = matches!(
            kind,
            Kind::Text | Kind::Lazy | Kind::Item | Kind::Quote | Kind::Held
        );
        let lazy = std::mem::replace(&mut self.lazy, lazy);
        let within = self.within(indent);
        let relative = indent - self.lists[..within].last().map_or(0, |list| list.written);
        match kind {
            Kind::Item => {
                let (marker, number, length) = marker(text);
                self.lists.truncate(within + 1);
                let next = match self.lists.get_mut(within) {
                    Some(list) if list.marker == marker => {
                        list.number = list.number.map(|number| number + 1);
                        true
                    }
                    _ => false,
                };
                if !next {
                    self.lists.truncate(within);
                    self.lists.push(List {
                        marker,
                        number,
                        written: 0,
                        shown: 0,
                    });
                }
                let content = text[length..].trim_start_matches(' ');
                let spaces = match text.len() - length - content.len() {
                    spaces if spaces > 4 || content.is_empty() => 1,
                    spaces => spaces,
                };
                if let Some(list) = self.lists.last_mut() {
                    list.written = indent + length + spaces;
                }
                return next;
            }
            Kind::Text | Kind::Lazy | Kind::Quote | Kind::Held if lazy => {}
            _ => self.lists.truncate(within),
        }
        let folded = std::mem::take(&mut self.folding) && relative >= 4;
        if matches!(kind, Kind::Indented) {
            return false;
        }
        // As marked's, a lazy line goes on in the quote with its columns past its item's text.
        if matches!(kind, Kind::Lazy) {
            self.pending.drain(..indent - relative);
            return false;
        }
        self.folding = folded && matches!(kind, Kind::Text);
        // As marked's, which keeps a text line's columns past its item's indent, but for four
        // it takes as indented code going on with the text.
        let kept = match (kind, relative) {
            (Kind::Text, 4..) if self.folding || !self.lists.is_empty() => relative - 4,
            (Kind::Text, _) => relative,
            _ => 0,
        };
        match self.lists.last() {
            Some(list) => self.pending = " ".repeat(list.shown + kept) + &self.pending[indent..],
            None if self.folding => self.pending = " ".repeat(kept) + &self.pending[indent..],
            None => {}
        }
        false
    }

    /// Renders the start of a line of `kind`, its heading marker, quote borders or bullet, and
    /// leaves the rest pending; returns what the line is.
    fn start(&mut self, kind: Kind, out: &mut String) -> Line {
        let text = self.pending.trim_start_matches(' ');
        let indent = self.pending.len() - text.len();
        let base = self.base;
        match kind {
            Kind::Lazy => {
                self.quoting = true;
                if let Some(quote) = &mut self.quote {
                    quote.inner.folding |= !quote.inner.lazily;
                    quote.inner.lazily = true;
                }
                Line::Quote(false)
            }
            // As Scramjet's, whose lines wrapped from a paragraph's start where it does, not
            // under a line's own indent.
            Kind::Text => {
                if self.width > 0 {
                    let start = self.lists.last().map_or(0, |list| list.shown).min(indent);
                    *out += &self.pending[..start];
                    out.push(HANG);
                    self.pending.drain(..start);
                }
                Line::Text(self.plain)
            }
            Kind::Code => {
                if let Some(fence) = self.block {
                    *out += &self.code_indent(fence);
                    self.pending.drain(..indent.min(fence.indent));
                }
                if self.code.is_none() {
                    *out += CODE_BLOCK.get();
                }
                Line::Code
            }
            Kind::Fence => Line::Fence,
            // As Scramjet's, between fences, its lines losing the four columns that made it.
            Kind::Indented => {
                let list = self.lists.last();
                let fence = Fence {
                    marker: ' ',
                    length: 0,
                    indent: list.map_or(0, |list| list.written) + 4,
                    shown: list.map_or(0, |list| list.shown),
                    indented: true,
                    lazy: self.lazily,
                };
                self.block = Some(fence);
                *out += &self.fence(fence, "");
                out.push('\n');
                *out += &self.code_indent(fence);
                self.pending.drain(..fence.indent);
                *out += CODE_BLOCK.get();
                Line::Code
            }
            Kind::Held => Line::Held,
            Kind::Heading(level) => {
                let style = if level == 1 { TITLE } else { HEADING }.get();
                *out += &self.pending[..indent];
                *out += style;
                if level > 2 {
                    *out += &text[..level];
                    out.push(' ');
                }
                self.pending = text[level..].trim_start().to_owned();
                Line::Text(style)
            }
            // As Scramjet's, a border before each line, the text in the quote's style.
            Kind::Quote => {
                if self.quote.is_none() {
                    let lead = match self.lists.is_empty() {
                        true => "",
                        false => &self.pending[..indent],
                    };
                    let width = match self.width {
                        0 => 0,
                        width => width.saturating_sub(lead.len() + 2).max(1),
                    };
                    let inner = Markdown {
                        plain: QUOTE.get(),
                        ..Markdown::new(true, base, width).marking(self.marked)
                    };
                    let border = format!("{RESET}{base}{QUOTE_BORDER}│{RESET}{base}{QUOTE} ");
                    self.quote = Some(Box::new(Quote {
                        inner,
                        lead: lead.to_owned() + &border,
                        bullet: None,
                        border: lead.len(),
                        owed: true,
                    }));
                }
                if let Some(quote) = &mut self.quote {
                    quote.inner.lazily = false;
                }
                let rest = &text[1..];
                let space = rest.is_empty();
                self.pending = rest.strip_prefix(' ').unwrap_or(rest).to_owned();
                self.quoting = true;
                Line::Quote(space)
            }
            // As Scramjet's, bullets show as `-`, numbers end with `.`, and a task's box is part
            // of its marker.
            Kind::Item => {
                let (_, _, length) = marker(text);
                let number = self.lists.last().and_then(|list| list.number);
                let mut bullet = number.map_or("-".into(), |number| format!("{number}."));
                let mut content = text[length..].trim_start_matches(' ');
                if let Some(task) = TASKS.iter().find(|&&task| content.starts_with(task)) {
                    bullet += &format!(" {}", task.trim_end().to_lowercase());
                    content = content[task.len()..].trim_start_matches(' ');
                }
                let depth = self.lists.len().saturating_sub(1);
                let lead = " ".repeat(4 * depth);
                let shown = lead.len() + bullet.len() + 1;
                if let Some(list) = self.lists.last_mut() {
                    list.shown = shown;
                }
                let item = format!("{lead}{LIST_BULLET}{bullet}{RESET}{base}{} ", self.plain);
                // As Scramjet's, an item opening with a quote shows its border after the bullet,
                // and the quote's other lines under it.
                if content.starts_with('>') {
                    self.pending = " ".repeat(shown) + content;
                    let line = self.start(Kind::Quote, out);
                    if let Some(quote) = &mut self.quote {
                        quote.bullet = Some(item);
                    }
                    return line;
                }
                *out += &item;
                self.pending = content.to_owned();
                Line::Text(self.plain)
            }
            Kind::Rule => {
                let lead = if self.lists.is_empty() { 0 } else { indent };
                let width = match self.width {
                    0 => 80,
                    width => width.saturating_sub(lead).min(80),
                };
                *out += &" ".repeat(lead);
                *out += &format!("{HORIZONTAL_RULE}{}{RESET}{base}", "─".repeat(width));
                self.pending.clear();
                Line::Rule
            }
        }
    }

    /// Renders the spans of a text line that are complete, keeping an unclosed one pending.
    fn inline(&mut self, ended: bool, style: &'static str) -> String {
        let restore = format!("{RESET}{}{style}", self.base);
        let mut chars: Vec<char> = self.before.into_iter().collect();
        let from = chars.len();
        chars.extend(self.pending.chars());
        let (out, at) = spans(&chars, from, ended, &restore, Some(&self.line_end(style)));
        if at > from {
            self.before = Some(chars[at - 1]);
        }
        self.pending = chars[at..].iter().collect();
        out
    }

    /// Takes a table's line, or one that may start a table; returns what shows now, the line
    /// before when it did not start a table.
    fn hold(&mut self, line: String) -> String {
        let lazily = self.lazily;
        match &mut self.table {
            Some(table) if table.lazy || !lazily => {
                table.lazy &= lazily;
                match &mut table.rows {
                    Some(rows) => {
                        let mut cells = cells(&line);
                        cells.resize(table.header.len(), String::new());
                        rows.push(cells);
                    }
                    None if delimiter(&line, table.header.len()) => table.rows = Some(Vec::new()),
                    None => return self.start_table(line),
                }
                table.lines.push(line);
                table.newline = false;
                return String::new();
            }
            _ => {}
        }
        self.start_table(line)
    }

    /// Shows the table or line held before, and holds `line` as one that may start a table.
    fn start_table(&mut self, line: String) -> String {
        let out = self.flush_table();
        let text = line.trim_start_matches(' ');
        self.table = Some(Table {
            indent: line.len() - text.len(),
            header: cells(text),
            lines: vec![line],
            rows: None,
            newline: false,
            separable: self.separable,
            lazy: self.lazily,
        });
        out
    }

    /// Shows the table so far, or the line that did not start one as text.
    fn flush_table(&mut self) -> String {
        let Some(table) = self.table.take() else {
            return String::new();
        };
        let block = match table.rows {
            Some(_) => Block::Table,
            None => Block::Paragraph,
        };
        let mut out = match table.separable && separated(self.previous, block) {
            true => "\n".to_owned(),
            false => String::new(),
        };
        self.previous = Some(block);
        let lines = match &table.rows {
            Some(rows) => self.table_lines(&table, rows),
            None => {
                let chars: Vec<char> = table.lines[0].chars().collect();
                vec![complete(&chars, &format!("{RESET}{}", self.base))]
            }
        };
        // As Scramjet's, a quote's style holds across the table's own styles, to each line's end.
        let restore = format!("{RESET}{}{}", self.base, self.plain);
        let lines: Vec<String> = match self.plain {
            "" => lines,
            _ => (lines.iter())
                .map(|line| line.replace(RESET, &restore) + &self.line_end(self.plain))
                .collect(),
        };
        out += &lines.join("\n");
        if table.newline {
            out.push('\n');
        }
        out
    }

    /// A table as Scramjet draws it: bordered, its header bold and a rule between its rows, its
    /// columns narrowed to fit with their cells wrapped; as written when even that cannot fit.
    fn table_lines(&self, table: &Table, rows: &[Vec<String>]) -> Vec<String> {
        let base = self.base;
        let indent = " ".repeat(table.indent);
        let count = table.header.len();
        let borders = 3 * count + 1;
        let room = match self.width {
            0 => usize::MAX,
            width => width.saturating_sub(table.indent),
        };
        if room < borders + count {
            return table.lines.clone();
        }
        let cell = |text: &str, style: &str| {
            let chars: Vec<char> = text.chars().collect();
            let restore = format!("{RESET}{base}{style}");
            format!("{style}{}", complete(&chars, &restore))
        };
        let header: Vec<String> = table
            .header
            .iter()
            .map(|text| cell(text, STRONG.get()))
            .collect();
        let body: Vec<Vec<String>> = (rows.iter())
            .map(|row| row.iter().map(|text| cell(text, "")).collect())
            .collect();
        let widths = column_widths(&header, &body, room - borders);
        let rule = |left: &str, middle: &str, right: &str| {
            let parts: Vec<String> = widths.iter().map(|&width| "─".repeat(width)).collect();
            format!(
                "{indent}{left}─{}─{right}",
                parts.join(&format!("─{middle}─"))
            )
        };
        let row = |cells: &[String], lines: &mut Vec<String>| {
            let wrapped: Vec<Vec<String>> = (cells.iter().zip(&widths))
                .map(|(text, &width)| cell_lines(text, width))
                .collect();
            let height = wrapped.iter().map(Vec::len).max().unwrap_or(1);
            for at in 0..height {
                let parts: Vec<String> = (wrapped.iter().zip(&widths))
                    .map(|(cell, &width)| {
                        let text = cell.get(at).map_or("", String::as_str);
                        let pad = " ".repeat(width.saturating_sub(columns(text)));
                        format!("{text}{base}{pad}")
                    })
                    .collect();
                lines.push(format!("{indent}│ {} │", parts.join(" │ ")));
            }
        };
        let mut lines = vec![rule("┌", "┬", "┐")];
        row(&header, &mut lines);
        lines.push(rule("├", "┼", "┤"));
        for (index, cells) in body.iter().enumerate() {
            if index > 0 {
                lines.push(rule("├", "┼", "┤"));
            }
            row(cells, &mut lines);
        }
        lines.push(rule("└", "┴", "┘"));
        lines
    }
}

/// The marker a list item's `text` starts with: what it ends with (`List::marker`), its number,
/// and its length.
fn marker(text: &str) -> (char, Option<u64>, usize) {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let end = text[digits..].chars().next().unwrap_or('-');
    (end, text[..digits].parse().ok(), digits + 1)
}

/// The cells of a table's line, between its unescaped `|`s.
fn cells(line: &str) -> Vec<String> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                cell.push('|');
                chars.next();
            }
            '|' => cells.push(std::mem::take(&mut cell).trim().to_owned()),
            c => cell.push(c),
        }
    }
    if !cell.trim().is_empty() {
        cells.push(cell.trim().to_owned());
    }
    cells
}

/// Whether `line` is the delimiter row of a header of `count` cells: `---`, `:--`, `--:` or
/// `:-:` in each.
fn delimiter(line: &str, count: usize) -> bool {
    let cells = cells(line);
    count > 0
        && cells.len() == count
        && cells.iter().all(|cell| {
            let dashes = cell.strip_prefix(':').unwrap_or(cell);
            let dashes = dashes.strip_suffix(':').unwrap_or(dashes);
            !dashes.is_empty() && dashes.bytes().all(|b| b == b'-')
        })
}

/// The widths of a table's columns, as Scramjet's: as wide as their cells when they fit in
/// `room`, else each narrowed toward its longest word (at most 30 columns), growing from there
/// in proportion to what more it needs.
fn column_widths(header: &[String], body: &[Vec<String>], room: usize) -> Vec<usize> {
    let count = header.len();
    let column =
        |at: usize| std::iter::once(&header[at]).chain(body.iter().map(move |row| &row[at]));
    let natural: Vec<usize> = (0..count)
        .map(|at| column(at).map(|cell| columns(cell)).max().unwrap_or(0))
        .collect();
    let words: Vec<usize> = (0..count)
        .map(|at| {
            column(at)
                .map(|cell| longest_word(cell))
                .max()
                .unwrap_or(0)
                .max(1)
        })
        .collect();
    let fitting: Vec<usize> = natural
        .iter()
        .zip(&words)
        .map(|(&n, &w)| n.max(w))
        .collect();
    if fitting.iter().sum::<usize>() <= room {
        return fitting;
    }
    let mut least = words.clone();
    if least.iter().sum::<usize>() > room {
        // Not even the longest words fit: one column each, the rest shared by their lengths.
        let spare = room - count;
        let weight: usize = words.iter().map(|word| word - 1).sum();
        least = (words.iter())
            .map(|word| 1 + (word - 1) * spare / weight.max(1))
            .collect();
        let left = room - least.iter().sum::<usize>();
        for width in least.iter_mut().take(left) {
            *width += 1;
        }
    }
    let wants: usize = natural
        .iter()
        .zip(&least)
        .map(|(n, l)| n.saturating_sub(*l))
        .sum();
    let spare = room.saturating_sub(least.iter().sum());
    let mut widths: Vec<usize> = (least.iter().zip(&natural))
        .map(|(&l, &n)| l + n.saturating_sub(l) * spare / wants.max(1))
        .collect();
    let mut left = room.saturating_sub(widths.iter().sum());
    while left > 0 {
        let mut grew = false;
        for (width, &n) in widths.iter_mut().zip(&natural) {
            if left > 0 && *width < n {
                *width += 1;
                left -= 1;
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    widths
}

/// The columns of the longest word of a rendered cell, at most 30.
fn longest_word(cell: &str) -> usize {
    let words = plain(cell);
    let longest = words.split_whitespace().map(UnicodeWidthStr::width).max();
    longest.unwrap_or(0).min(30)
}

/// A rendered cell wrapped to `width`, each line ending its styles and starting with those
/// still on from the lines before.
fn cell_lines(text: &str, width: usize) -> Vec<String> {
    let mut wrap = Wrap::new(width);
    let wrapped = wrap.push(text) + &wrap.finish();
    let lines: Vec<&str> = wrapped.split('\n').collect();
    (selection::rows(&lines).into_iter())
        .map(|line| line.shown)
        .collect()
}

/// The spans of `chars` from `from` that are complete, rendered, restoring `restore` after each,
/// and where the first that is not starts.
/// Before a line break at the top, `top` is what ends the line, as `end_line` does.
fn spans(
    chars: &[char],
    from: usize,
    ended: bool,
    restore: &str,
    top: Option<&str>,
) -> (String, usize) {
    let mut out = String::new();
    let mut at = from;
    while at < chars.len() {
        // A line break the paragraph went on after: the next line's start, its spans' styles
        // set again after it.
        if chars[at] == '\n' {
            let lead = lead(&chars[at + 1..]);
            out += top.unwrap_or(RESET);
            out.extend(&chars[at..at + 1 + lead]);
            if top.is_none() {
                out += restore;
            }
            at += 1 + lead;
            continue;
        }
        match span(chars, at, ended) {
            Span::Plain => {
                out.push(chars[at]);
                at += 1;
            }
            Span::Literal(n) => {
                out.extend(&chars[at..at + n]);
                at += n;
            }
            Span::Escaped => {
                out.push(chars[at + 1]);
                at += 2;
            }
            Span::Wait => break,
            Span::Code { content, end } => {
                out += &format!("{CODE}{content}{restore}");
                at = end;
            }
            Span::Styled { style, inner, end } => {
                out += style;
                out += &complete(&chars[inner.0..inner.1], &format!("{restore}{style}"));
                out += restore;
                at = end;
            }
            // As Scramjet shows a link where the terminal is not known to open one: its
            // address after its text when they differ.
            Span::Link { text, url, end } => {
                let inside = &chars[text.0..text.1];
                out += LINK.get();
                out += &complete(inside, &format!("{restore}{LINK}"));
                out += restore;
                let written: String = inside.iter().collect();
                if written != url && url.strip_prefix("mailto:") != Some(written.as_str()) {
                    out += &format!("{LINK_URL} ({url}){restore}");
                }
                at = end;
            }
            Span::Url { url, end } => {
                out += &format!("{LINK}{url}{restore}");
                at = end;
            }
        }
    }
    (out, at)
}

/// Complete text with its spans rendered.
fn complete(chars: &[char], restore: &str) -> String {
    spans(chars, 0, true, restore, None).0
}

/// The indent a line the paragraph went on in starts with.
fn lead(chars: &[char]) -> usize {
    chars.iter().take_while(|&&c| c == ' ' || c == HANG).count()
}

fn run(chars: &[char], at: usize) -> usize {
    chars[at..].iter().take_while(|&&c| c == chars[at]).count()
}

fn span(chars: &[char], at: usize, ended: bool) -> Span {
    match chars[at] {
        '\\' => match chars.get(at + 1) {
            None if !ended => Span::Wait,
            Some(c) if c.is_ascii_punctuation() => Span::Escaped,
            _ => Span::Plain,
        },
        '`' => code_span(chars, at, ended),
        '*' | '_' | '~' => delimited(chars, at, ended),
        '[' => link(chars, at, ended),
        // An image, of which Scramjet shows the description.
        '!' => match chars.get(at + 1) {
            None if !ended => Span::Wait,
            Some('[') => match link(chars, at + 1, ended) {
                Span::Wait => Span::Wait,
                Span::Link { text, end, .. } => Span::Styled {
                    style: "",
                    inner: text,
                    end,
                },
                _ => Span::Plain,
            },
            _ => Span::Plain,
        },
        '<' => autolink(chars, at, ended),
        'h' => bare_url(chars, at, ended),
        _ => Span::Plain,
    }
}

/// A run of backticks closed by the next run of the same length, as in CommonMark.
fn code_span(chars: &[char], at: usize, ended: bool) -> Span {
    let n = run(chars, at);
    if at + n == chars.len() && !ended {
        return Span::Wait;
    }
    let mut j = at + n;
    while j < chars.len() {
        if chars[j] != '`' {
            j += 1;
            continue;
        }
        let m = run(chars, j);
        if m == n {
            if j + m == chars.len() && !ended {
                return Span::Wait;
            }
            // As CommonMark's, a line break in a code span is a space.
            let mut content = String::new();
            let mut k = at + n;
            while k < j {
                match chars[k] {
                    '\n' => {
                        content.push(' ');
                        k += 1 + lead(&chars[k + 1..j]);
                    }
                    c => {
                        content.push(c);
                        k += 1;
                    }
                }
            }
            if content.len() > 2
                && content.starts_with(' ')
                && content.ends_with(' ')
                && !content.trim().is_empty()
            {
                content = content[1..content.len() - 1].to_owned();
            }
            return Span::Code {
                content,
                end: j + m,
            };
        }
        j += m;
    }
    if ended { Span::Literal(n) } else { Span::Wait }
}

/// Emphasis (`*` or `_`), strong (two) or both (three), or struck text (`~~`): a run of the
/// marker after a non-word character and before text, closed by the same run after text and
/// before a non-word character. Code spans and escapes inside are skipped.
fn delimited(chars: &[char], at: usize, ended: bool) -> Span {
    let marker = chars[at];
    let n = run(chars, at);
    if at + n == chars.len() && !ended {
        return Span::Wait;
    }
    let style = match (marker, n) {
        ('~', 2) => STRUCK,
        ('~', _) => return Span::Literal(n),
        (_, 1) => EMPHASIS,
        (_, 2) => STRONG,
        (_, 3) => STRONG_EMPHASIS,
        _ => return Span::Literal(n),
    }
    .get();
    let opens = (at == 0 || !chars[at - 1].is_alphanumeric())
        && chars.get(at + n).is_some_and(|c| !c.is_whitespace());
    if !opens {
        return Span::Literal(n);
    }
    let mut k = at + n;
    while k < chars.len() {
        match chars[k] {
            '`' => match code_span(chars, k, ended) {
                Span::Wait => return Span::Wait,
                Span::Code { end, .. } => k = end,
                _ => k += run(chars, k),
            },
            '\\' => k += 2,
            c if c == marker => {
                let m = run(chars, k);
                if k + m == chars.len() && !ended {
                    return Span::Wait;
                }
                let closes = m == n
                    && !chars[k - 1].is_whitespace()
                    && chars.get(k + m).is_none_or(|c| !c.is_alphanumeric());
                if closes {
                    return Span::Styled {
                        style,
                        inner: (at + n, k),
                        end: k + m,
                    };
                }
                k += m;
            }
            _ => k += 1,
        }
    }
    if ended { Span::Literal(n) } else { Span::Wait }
}

/// `[text](address)`, perhaps with a title after the address.
fn link(chars: &[char], at: usize, ended: bool) -> Span {
    let unclosed = if ended { Span::Literal(1) } else { Span::Wait };
    let mut depth = 0;
    let mut k = at;
    let close = loop {
        let Some(&c) = chars.get(k) else {
            return unclosed;
        };
        match c {
            '[' => depth += 1,
            ']' if depth == 1 => break k,
            ']' => depth -= 1,
            '\\' => k += 1,
            '`' => match code_span(chars, k, ended) {
                Span::Wait => return Span::Wait,
                Span::Code { end, .. } => {
                    k = end;
                    continue;
                }
                _ => k += run(chars, k) - 1,
            },
            _ => {}
        }
        k += 1;
    };
    match chars.get(close + 1) {
        None if !ended => return Span::Wait,
        Some('(') => {}
        _ => return Span::Literal(1),
    }
    let mut k = close + 2;
    let mut url = String::new();
    let mut parens = 0;
    loop {
        match chars.get(k) {
            None => return unclosed,
            Some(')') if parens == 0 => break,
            Some(c) if c.is_whitespace() => break,
            Some(&c) => {
                parens += usize::from(c == '(');
                parens -= usize::from(c == ')');
                url.push(c);
            }
        }
        k += 1;
    }
    if chars[k] != ')' {
        let skip = |k: &mut usize| {
            while chars.get(*k).is_some_and(|c| c.is_whitespace()) {
                *k += 1;
            }
        };
        skip(&mut k);
        if let Some(&quote) = chars.get(k).filter(|&&c| c == '"' || c == '\'') {
            k += 1;
            while chars.get(k).is_some_and(|&c| c != quote) {
                k += 1;
            }
            k += 1;
            skip(&mut k);
        }
        match chars.get(k) {
            Some(')') => {}
            None if !ended => return Span::Wait,
            _ => return Span::Literal(1),
        }
    }
    Span::Link {
        text: (at + 1, close),
        url,
        end: k + 1,
    }
}

const WEB: [&str; 2] = ["https://", "http://"];

/// `<address>`, of a web page or a mail address.
fn autolink(chars: &[char], at: usize, ended: bool) -> Span {
    let rest = &chars[at + 1..];
    let schemes = [WEB[0], WEB[1], "mailto:"];
    if !schemes.iter().any(|scheme| starts_with(rest, scheme)) {
        let partial = schemes.iter().any(|scheme| begins(rest, scheme));
        return if partial && !ended {
            Span::Wait
        } else {
            Span::Plain
        };
    }
    match rest
        .iter()
        .position(|&c| c == '>' || c == '<' || c.is_whitespace())
    {
        Some(end) if rest[end] == '>' => Span::Url {
            url: rest[..end].iter().collect(),
            end: at + end + 2,
        },
        None if !ended => Span::Wait,
        _ => Span::Plain,
    }
}

/// An address of a web page in the text, which GFM links, without the punctuation after it.
fn bare_url(chars: &[char], at: usize, ended: bool) -> Span {
    if at > 0 && chars[at - 1].is_alphanumeric() {
        return Span::Plain;
    }
    let rest = &chars[at..];
    let Some(scheme) = WEB.into_iter().find(|scheme| starts_with(rest, scheme)) else {
        let partial = WEB.iter().any(|scheme| begins(rest, scheme));
        return if partial && !ended {
            Span::Wait
        } else {
            Span::Plain
        };
    };
    let mut end = (rest.iter())
        .position(|&c| c.is_whitespace() || c == '<')
        .unwrap_or(rest.len());
    if end == rest.len() && !ended {
        return Span::Wait;
    }
    while end > scheme.len() {
        let url = &rest[..end];
        let count = |c| url.iter().filter(|&&u| u == c).count();
        let last = url[end - 1];
        if !"?!.,:*_~'\";".contains(last) && (last != ')' || count('(') >= count(')')) {
            break;
        }
        end -= 1;
    }
    match end > scheme.len() {
        true => Span::Url {
            url: rest[..end].iter().collect(),
            end: at + end,
        },
        false => Span::Plain,
    }
}

fn starts_with(chars: &[char], prefix: &str) -> bool {
    let mut chars = chars.iter();
    prefix.chars().all(|p| chars.next() == Some(&p))
}

/// Whether `chars` are the start of `word`, but not all of it.
fn begins(chars: &[char], word: &str) -> bool {
    chars.len() < word.chars().count() && word.chars().zip(chars).all(|(w, &c)| w == c)
}

#[cfg(test)]
mod tests;
