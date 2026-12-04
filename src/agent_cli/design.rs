//! How the full screen shows prompts, reasoning, tool calls and replies (the `look` setting):
//! the classic look, or one of the variants made for the user to pick from. Printed output
//! (`-p`) keeps the classic look.

use super::style::{self, Band, Style};
use super::text::{FROM, RULE, UNTIL, Wrap, columns, plain, visible};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Design {
    /// After Claude Code: a prompt after `❯` on its band, a `●` line for each call in the color
    /// of how it went, `name(arguments)`, its output under a `⎿`, a `●` before each reply, dim
    /// reasoning, and a line saying how long a turn worked once it ends.
    #[default]
    Classic,
    /// A rail down the left of each block: the accent's beside prompts, a row above and below,
    /// a dotted one beside reasoning, a thin one beside replies, and beside a call's result one
    /// in the color of how it went.
    Rails,
    /// Blocks on the theme's backgrounds: a band for each prompt, and each call on the
    /// background of how it went.
    Panels,
    /// A column of labels down the left: who speaks, the tool that ran in the color of how it
    /// went, or the kind of notice; a rule above each prompt, and a call's output under a thin
    /// rail at the left edge, so that it keeps its width.
    Margin,
    /// After Gemini CLI: a prompt after `>` on its band, a rounded card around each call, its
    /// glyph, tool and time on the first row inside, a neutral border once it ended and the
    /// warning's while it runs; reasoning beside a `│`, a `✦` before each reply.
    Cards,
    /// Cards filled with the background of what they hold, a prompt's and a call's for how it
    /// went, without sides: a rule above carrying the call, inset a column, and one below, in the
    /// color of what the fill holds; where the theme paints no such backgrounds, rounded cards in
    /// the color of how a call went, its tool, glyph and time on the top edge.
    Tinted,
    /// As tinted, its rules running the fill's full width.
    Ribbons,
    /// A log of actions, after Codex: a prompt on its band, `$` before a command (a bold verb
    /// before another tool's call), its output at the left edge and under it `✓` or `✗` in the
    /// color of how it went with how long it ran, a `•` before each reply, and a line saying
    /// how long a turn worked once it ends.
    Outline,
    /// One spine down the conversation, as `git log --graph` draws: a node on it for each
    /// event, `○`, `●` or `✗` for a call in the color of how it went, `◆` for a prompt, `◇`
    /// for a reply, a dotted stretch beside reasoning, and the spine in a call's color beside
    /// its output.
    Timeline,
    /// No hue but a failure's, so that it holds without color: a call's state by its glyph
    /// (`○`, `✓`, `✗`) and the rail beside its output (dashed while it runs, heavy and red once
    /// it failed), a prompt by its bold `›` and text under a rule, notices by a bold `!`.
    Mono,
}

impl Design {
    /// The default and the one `/settings` recommends.
    pub(super) const RECOMMENDED: Design = Self::Tinted;

    pub(super) const ALL: [Design; 10] = [
        Self::Classic,
        Self::Rails,
        Self::Panels,
        Self::Margin,
        Self::Cards,
        Self::Tinted,
        Self::Ribbons,
        Self::Outline,
        Self::Timeline,
        Self::Mono,
    ];

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Rails => "rails",
            Self::Panels => "panels",
            Self::Margin => "margin",
            Self::Cards => "cards",
            Self::Tinted => "tinted",
            Self::Ribbons => "ribbons",
            Self::Outline => "outline",
            Self::Timeline => "timeline",
            Self::Mono => "mono",
        }
    }

    pub(super) fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|design| design.name() == name)
    }

    /// What goes before a prompt's rows, `width` columns wide; `None`: the editor's own `>`, in
    /// the accent.
    pub(super) fn prompt(self, width: usize, marked: bool) -> Option<Gutter> {
        let mark = |text: &str| format!("{}{text}{}", style::PROMPT_MARK, style::RESET);
        match self {
            Self::Classic => Some(Gutter::new(
                &format!("{}❯{} ", style::MUTED, style::RESET),
                "  ",
                2,
                Some(Band::Prompt),
                marked,
            )),
            Self::Rails => Some(Gutter::same(&format!("{} ", mark("▌")), 2, None, marked)),
            Self::Panels => Some(Gutter::new(
                &format!(" {} ", mark("›")),
                "   ",
                3,
                Some(Band::Prompt),
                marked,
            )),
            Self::Margin => Some(Gutter::new(
                &label("you", style::PROMPT_LABEL),
                MARGIN_BLANK,
                MARGIN,
                None,
                marked,
            )),
            Self::Cards => Some(Gutter::new(
                &format!(" {} ", mark(">")),
                "   ",
                3,
                Some(Band::Prompt),
                marked,
            )),
            Self::Tinted | Self::Ribbons => {
                let side = self.side(Band::Prompt, style::PROMPT_MARK);
                let first = format!("{side} {} ", mark("›"));
                // Its side at the right takes 2 of the 6 columns.
                let gutter = Gutter::new(&first, &format!("{side}   "), 6, None, marked);
                Some(gutter.closed(&format!(" {side}"), width, self.tint(Band::Prompt)))
            }
            Self::Outline => Some(Gutter::new(
                &format!("{}›{} ", style::MUTED, style::RESET),
                "  ",
                2,
                Some(Band::Prompt),
                marked,
            )),
            Self::Timeline => Some(Gutter::new(
                &format!("{} ", mark("◆")),
                &format!("{} ", mark("│")),
                2,
                None,
                marked,
            )),
            Self::Mono => Some(Gutter::new(
                &format!("{}›{} ", style::MONO_MARK, style::RESET),
                "  ",
                2,
                None,
                marked,
            )),
        }
    }

    /// The rows above and below a prompt's, `width` columns wide: its band, its rail alone, or
    /// a rule above it where a turn starts.
    pub(super) fn prompt_pads(self, width: usize) -> (Option<String>, Option<String>) {
        match self {
            Self::Panels => {
                let band = pad_row(Band::Prompt);
                (Some(band.clone()), Some(band))
            }
            Self::Rails => {
                let rail = format!("{}▌{}", style::PROMPT_MARK, style::RESET);
                (Some(rail.clone()), Some(rail))
            }
            Self::Margin | Self::Mono => {
                let rule = format!("{}{}{}", style::RAIL, "─".repeat(width), style::RESET);
                (Some(rule), None)
            }
            // Half a row of the band above and below where its color is exact, else a whole one.
            Self::Cards => match ink(Band::Prompt) {
                Some(ink) => {
                    let half = |half: &str| format!("{ink}{}{}", half.repeat(width), style::RESET);
                    (Some(half("▄")), Some(half("▀")))
                }
                None if Band::Prompt.painted() => {
                    let band = pad_row(Band::Prompt);
                    (Some(band.clone()), Some(band))
                }
                None => (None, None),
            },
            Self::Tinted | Self::Ribbons => {
                let tint = self.tint(Band::Prompt);
                let edge = |left, right| {
                    let (left, right) = (
                        self.corner(Band::Prompt, left),
                        self.corner(Band::Prompt, right),
                    );
                    card_edge(tint, style::PROMPT_MARK, left, right, width)
                };
                (Some(edge('╭', '╮')), Some(edge('╰', '╯')))
            }
            Self::Classic | Self::Outline | Self::Timeline => (None, None),
        }
    }

    /// The style a sent prompt's text is in: bold but on classic's, cards' and outline's band,
    /// which tells it apart.
    pub(super) fn prompt_text(self) -> Style {
        let banded = matches!(self, Self::Classic | Self::Cards | Self::Outline);
        match banded && Band::Prompt.painted() {
            true => style::PROMPT_PLAIN,
            false => style::PROMPT_TEXT,
        }
    }

    /// The row a call's block ends with, `width` columns wide, where the look closes it: a
    /// card's bottom edge; in outline, once the call ended, how it went and `took`.
    pub(super) fn bottom(
        self,
        outcome: Outcome,
        took: Option<&str>,
        width: usize,
    ) -> Option<String> {
        if self == Self::Outline {
            let took = took.map_or(String::new(), |took| {
                format!("{} • {took}{}", style::MUTED, style::RESET)
            });
            return (outcome != Outcome::Running).then(|| {
                format!(
                    "{}{}{}{took}",
                    outcome.style(),
                    outcome.glyph(),
                    style::RESET
                )
            });
        }
        let band = outcome.band();
        let (left, right) = (self.corner(band, '╰'), self.corner(band, '╯'));
        self.carded()
            .then(|| card_edge(self.tint(band), self.border(outcome), left, right, width))
    }

    /// What goes before each row of reasoning; `None`: nothing.
    pub(super) fn reasoning(self, marked: bool) -> Option<Gutter> {
        match self {
            Self::Rails | Self::Timeline => {
                let rail = format!("{}┊{} ", style::RAIL, style::RESET);
                Some(Gutter::same(&rail, 2, None, marked))
            }
            Self::Panels => Some(Gutter::same(" ", 1, None, marked)),
            Self::Cards => {
                let rail = format!(" {}│{} ", style::MUTED, style::RESET);
                Some(Gutter::same(&rail, 3, None, marked))
            }
            Self::Classic | Self::Tinted | Self::Ribbons | Self::Outline | Self::Mono => {
                Some(Gutter::same("  ", 2, None, marked))
            }
            Self::Margin => Some(Gutter::new(
                &label("think", style::THOUGHT_LABEL),
                MARGIN_BLANK,
                MARGIN,
                None,
                marked,
            )),
        }
    }

    /// The style reasoning is shown in.
    pub(super) fn reasoning_style(self) -> Style {
        match self {
            Self::Classic => style::REASONING,
            _ => style::THOUGHT,
        }
    }

    /// What goes before each row of a reply; `None`: nothing.
    pub(super) fn reply(self, marked: bool) -> Option<Gutter> {
        match self {
            Self::Panels => Some(Gutter::same(" ", 1, None, marked)),
            Self::Margin => Some(Gutter::new(
                &label("reply", style::REPLY_LABEL),
                MARGIN_BLANK,
                MARGIN,
                None,
                marked,
            )),
            Self::Rails => {
                let rail = format!("{}▏{} ", style::REPLY_RAIL, style::RESET);
                Some(Gutter::same(&rail, 2, None, marked))
            }
            Self::Cards | Self::Tinted | Self::Ribbons => {
                let star = format!("{}✦{} ", style::PROMPT_MARK, style::RESET);
                Some(Gutter::new(&star, "  ", 2, None, marked))
            }
            Self::Outline => {
                let bullet = format!("{}•{} ", style::MUTED, style::RESET);
                Some(Gutter::new(&bullet, "  ", 2, None, marked))
            }
            Self::Timeline => {
                let node = format!("{}◇{} ", style::MUTED, style::RESET);
                Some(Gutter::new(&node, &spine_gutter(), 2, None, marked))
            }
            Self::Mono => Some(Gutter::same("  ", 2, None, marked)),
            Self::Classic => Some(Gutter::new("● ", "  ", 2, None, marked)),
        }
    }

    /// What goes before each row of a notice of the session's own (an error, a retry), whose
    /// text is in `style`, of the kind `kind` names in a word; `None`: nothing.
    pub(super) fn notice(self, kind: &str, style: Style, marked: bool) -> Option<Gutter> {
        match self {
            Self::Cards => {
                // `⚠` takes three columns, as Gemini CLI gives it room should it show wide.
                let (mark, columns) = match kind {
                    "error" => ("✕ ", 2),
                    "retry" => ("⚠  ", 3),
                    _ => ("ℹ ", 2),
                };
                let mark = format!("{style}{mark}{}", style::RESET);
                Some(Gutter::new(
                    &mark,
                    &" ".repeat(columns),
                    columns,
                    None,
                    marked,
                ))
            }
            Self::Rails | Self::Tinted | Self::Ribbons => {
                let mark = format!("{style}!{} ", style::RESET);
                Some(Gutter::new(&mark, "  ", 2, None, marked))
            }
            Self::Margin => {
                let first = label(kind, style);
                Some(Gutter::new(&first, MARGIN_BLANK, MARGIN, None, marked))
            }
            Self::Outline => {
                let mark = format!("{style}■{} ", style::RESET);
                Some(Gutter::new(&mark, "  ", 2, None, marked))
            }
            Self::Timeline => {
                let mark = format!("{style}!{} ", style::RESET);
                Some(Gutter::new(&mark, &spine_gutter(), 2, None, marked))
            }
            Self::Mono => {
                let mark = format!("{}!{} ", self.tone(style), style::RESET);
                Some(Gutter::new(&mark, "  ", 2, None, marked))
            }
            Self::Panels => Some(Gutter::same(" ", 1, None, marked)),
            Self::Classic => Some(Gutter::same("  ", 2, None, marked)),
        }
    }

    /// What goes before each row of a message of the session's own (a command's report,
    /// `(cancelled)`): nothing but the room that brings it to the replies' left edge.
    pub(super) fn message(self, marked: bool) -> Option<Gutter> {
        match self {
            Self::Panels => Some(Gutter::same(" ", 1, None, marked)),
            Self::Classic
            | Self::Rails
            | Self::Cards
            | Self::Tinted
            | Self::Ribbons
            | Self::Outline
            | Self::Mono => Some(Gutter::same("  ", 2, None, marked)),
            Self::Margin => Some(Gutter::same(MARGIN_BLANK, MARGIN, None, marked)),
            Self::Timeline => Some(Gutter::same(&spine_gutter(), 2, None, marked)),
        }
    }

    /// How a message of the harness's own (a summary, what a command sent, an earlier session),
    /// labeled `label` (`compaction`; empty for none), is framed, `width` columns wide; `None`:
    /// at the left edge, unframed, as the classic look shows one where the theme paints no box
    /// or outside the full screen (`marked`).
    pub(super) fn frame(self, label: &str, width: usize, marked: bool) -> Option<Frame> {
        let band = Band::Message;
        let border = self.tone(style::MESSAGE_RULE);
        let rule = |columns: usize| format!("{border}{}{}", "─".repeat(columns), style::RESET);
        let frame = |gutter, above, below, titled| Frame {
            above,
            gutter,
            below,
            titled,
        };
        let mark = |mark: &str, rest: &str| {
            let first = format!("{border}{mark}{} ", style::RESET);
            Gutter::new(&first, rest, 2, None, marked)
        };
        Some(match self {
            Self::Classic if !(marked && band.painted()) => return None,
            Self::Classic | Self::Panels => {
                let pad = Some(pad_row(band));
                // A column at each side of the text, as Scramjet's box.
                let gutter = Gutter {
                    columns: 2,
                    ..Gutter::boxed(band, marked)
                };
                frame(gutter, pad.clone(), pad, false)
            }
            Self::Cards | Self::Tinted | Self::Ribbons => {
                let tint = self.tint(band);
                let side = self.side(band, border);
                let gutter = Gutter::same(&format!("{side} "), 4, None, marked);
                let gutter = gutter.closed(&format!(" {side}"), width, tint);
                let (left, right) = (self.corner(band, '╭'), self.corner(band, '╮'));
                let title = match label.is_empty() {
                    true => String::new(),
                    false => format!(" {}{label}{} ", style::MESSAGE_LABEL, style::RESET),
                };
                let used = columns(&title) + 3;
                let top = format!(
                    "{border}{left}─{}{title}{}{border}{right}{}",
                    style::RESET,
                    rule(width.saturating_sub(used)),
                    style::RESET
                );
                let (left, right) = (self.corner(band, '╰'), self.corner(band, '╯'));
                let bottom = card_edge(tint, border, left, right, width);
                frame(gutter, Some(tinted(&top, tint)), Some(bottom), true)
            }
            Self::Rails => frame(
                mark("┃", &format!("{border}┃{} ", style::RESET)),
                None,
                None,
                false,
            ),
            Self::Margin => {
                let label = self::label(&margin_message(label), style::MESSAGE_LABEL);
                let gutter = Gutter::new(&label, MARGIN_BLANK, MARGIN, None, marked);
                frame(gutter, None, None, true)
            }
            Self::Outline => frame(mark("▸", "  "), None, None, false),
            Self::Timeline => frame(mark("◈", &spine_gutter()), None, None, false),
            Self::Mono => {
                let gutter = Gutter::same("  ", 2, None, marked);
                frame(gutter, Some(rule(width)), Some(rule(width)), false)
            }
        })
    }

    /// What goes before each row of a call's result, or of its output while it runs, `width`
    /// columns wide; in cards, also what closes it at the right.
    pub(super) fn output(self, outcome: Outcome, width: usize, marked: bool) -> Gutter {
        let color = self.rail(outcome);
        let rail = |rail: &str| {
            let rail = format!("{color}{rail}{} ", style::RESET);
            Gutter::same(&rail, 2, None, marked)
        };
        match self {
            Self::Classic => Gutter {
                blank: String::new(),
                ..Gutter::new(
                    &format!("  {}⎿{}  ", style::MUTED, style::RESET),
                    "     ",
                    5,
                    None,
                    marked,
                )
            },
            Self::Rails | Self::Timeline => rail("│"),
            Self::Panels => Gutter::same(" ", 1, Some(outcome.band()), marked),
            Self::Margin => rail("▏"),
            Self::Cards | Self::Tinted | Self::Ribbons => {
                let side = self.side(outcome.band(), self.border(outcome));
                let gutter = Gutter::same(&format!("{side} "), 4, None, marked);
                gutter.closed(&format!(" {side}"), width, self.tint(outcome.band()))
            }
            Self::Outline => Gutter::same("", 0, None, marked),
            Self::Mono => rail(match outcome {
                Outcome::Running => "┆",
                Outcome::Done => "│",
                Outcome::Failed => "┃",
            }),
        }
    }

    /// A call's heading, `width` columns wide: the tool and what it was called with, how it went,
    /// and `took` (how long it ran) at the right; the lines of a command after its first go
    /// under the first's text. Not for the classic look, whose `text::call_line` shows the call
    /// before its result.
    pub(super) fn heading(
        self,
        name: &str,
        summary: &str,
        outcome: Outcome,
        took: Option<&str>,
        width: usize,
        marked: bool,
    ) -> String {
        let name_shown = format!("{}{name}{}", style::TOOL_NAME, style::RESET);
        let glyph_style = match (self, outcome) {
            (Self::Cards, Outcome::Failed) => style::LABEL_FAILED,
            _ => self.tone(outcome.style()),
        };
        let glyph = format!("{glyph_style}{}{}", outcome.glyph(), style::RESET);
        let took = took.map(|took| format!("{}{took}{}", style::MUTED, style::RESET));
        let (lead, lead_columns, right, band) = match self {
            Self::Classic | Self::Rails | Self::Mono => {
                let lead = format!("{glyph} {name_shown} ");
                (lead, name.chars().count() + 3, took, None)
            }
            Self::Timeline => {
                let node = match outcome {
                    Outcome::Done => '●',
                    outcome => outcome.glyph(),
                };
                let lead = format!("{}{node}{} {name_shown} ", outcome.style(), style::RESET);
                (lead, name.chars().count() + 3, took, None)
            }
            Self::Panels => {
                let right = match took {
                    Some(took) => format!("{took} {glyph} "),
                    None => format!("{glyph} "),
                };
                let edge = edge(outcome.band()).unwrap_or_else(|| " ".into());
                let lead = format!("{edge}{name_shown}  ");
                (
                    lead,
                    name.chars().count() + 3,
                    Some(right),
                    Some(outcome.band()),
                )
            }
            Self::Margin => {
                let (shown, full) = margin_label(name);
                let lead = label(&shown, outcome.label_style());
                // A name the label shortens shows whole before what it was called with.
                let lead = match full {
                    true => lead,
                    false => format!("{lead}{name_shown} "),
                };
                let columns = MARGIN + if full { 0 } else { name.chars().count() + 1 };
                let right = match took {
                    Some(took) => format!("{took} {glyph}"),
                    None => glyph,
                };
                (lead, columns, Some(right), None)
            }
            Self::Cards => {
                let border = self.border(outcome);
                let lead = format!("{border}│{} {glyph}  {name_shown} ", style::RESET);
                let right = match took {
                    Some(took) => format!("{took} {border}│{}", style::RESET),
                    None => format!("{border}│{}", style::RESET),
                };
                (lead, name.chars().count() + 6, Some(right), None)
            }
            Self::Tinted | Self::Ribbons => {
                let border = outcome.style();
                let (left, end) = (
                    self.corner(outcome.band(), '╭'),
                    self.corner(outcome.band(), '╮'),
                );
                let lead = format!("{border}{left}─{} {glyph} {name_shown} ", style::RESET);
                let right = match took {
                    Some(took) => format!(" {took} {border}─{end}{}", style::RESET),
                    None => format!("{border}─{end}{}", style::RESET),
                };
                (lead, name.chars().count() + 6, Some(right), None)
            }
            Self::Outline => {
                // The state shows in the row under the output once the call ends.
                let mark = match outcome {
                    Outcome::Running => style::LABEL_RUNNING,
                    _ if scramjet::agent::is_shell(name) => style::PROMPT_MARK,
                    _ => style::TOOL_NAME,
                };
                let (verb, right) = match scramjet::agent::is_shell(name) {
                    true => ("$", took),
                    false => (verb(name, outcome), took),
                };
                let right = right.filter(|_| outcome == Outcome::Running);
                let lead = format!("{mark}{verb}{} ", style::RESET);
                (lead, verb.chars().count() + 1, right, None)
            }
        };
        // A card's top edge runs on to its right, and its sides down the rows under it.
        let card = self.carded().then(|| self.border(outcome));
        let side = self.side(outcome.band(), self.border(outcome));
        // Rows under the first keep a panel's edge.
        let below = match (band.and_then(edge), card) {
            (_, Some(_)) => format!("{side}{}", " ".repeat(indent_of(lead_columns, width) - 1)),
            (Some(edge), None) => {
                format!("{edge}{}", " ".repeat(indent_of(lead_columns, width) - 1))
            }
            (None, None) if self == Self::Timeline => format!(
                "{}│{}{}",
                self.rail(outcome),
                style::RESET,
                " ".repeat(indent_of(lead_columns, width) - 1)
            ),
            (None, None) => " ".repeat(indent_of(lead_columns, width)),
        };
        let until = if marked {
            UNTIL.to_string()
        } else {
            String::new()
        };
        let band = band.map(Band::mark).map(String::from).unwrap_or_default();
        let from = if marked {
            FROM.to_string()
        } else {
            String::new()
        };
        // What it was called with starts under the first line's when that leaves room.
        let indent = indent_of(lead_columns, width);
        let right_columns = right.as_deref().map_or(0, |right| columns(right) + 1);
        let room = width.saturating_sub(indent + right_columns).max(10);
        let summary = visible(summary.trim_end_matches('\n'));
        let path = matches!(name, "read" | "edit" | "write" | "ls" | "find" | "grep");
        let (path_style, range_style) = (self.tone(style::TOOL_PATH), self.tone(style::TOOL_RANGE));
        let range = match name {
            "read" => line_range(&summary),
            _ => 0,
        };
        let mut rows: Vec<String> = Vec::new();
        for line in summary.split('\n') {
            let mut wrap = Wrap::new(room).marking(marked);
            let wrapped = wrap.push(line) + &wrap.finish();
            let count = wrapped.split('\n').count();
            for (at, row) in wrapped.split('\n').enumerate() {
                let row = match (path, name) {
                    (false, _) => row.to_owned(),
                    // `grep` and `find` show a pattern before `in` and the path.
                    (true, "grep" | "find") => match row.rfind(" in ") {
                        Some(cut) => format!(
                            "{} in {}{}{}",
                            &row[..cut],
                            path_style,
                            &row[cut + 4..],
                            style::RESET
                        ),
                        None => row.to_owned(),
                    },
                    (true, _) => {
                        let lines = &summary[summary.len() - range..];
                        let cut = match at + 1 == count && row.ends_with(lines) {
                            true => row.len() - range,
                            false => row.len(),
                        };
                        let (path, lines) = row.split_at(cut);
                        let lines = match lines.is_empty() {
                            true => String::new(),
                            false => format!("{range_style}{lines}{}", style::RESET),
                        };
                        format!("{path_style}{path}{}{lines}", style::RESET)
                    }
                };
                let row = row.as_str();
                rows.push(match rows.is_empty() {
                    true => {
                        let used = lead_columns + columns(row);
                        // A copy of the row ends before what is at its right.
                        let pad = match (&right, card) {
                            (Some(right), Some(border)) => {
                                let pad = width.saturating_sub(used + columns(right));
                                // The lead's space parts the rule from a call without a summary.
                                let fill = match (pad, row.is_empty()) {
                                    _ if self == Self::Cards => " ".repeat(pad),
                                    (0, _) => String::new(),
                                    (_, true) => {
                                        format!("{border}{}{}", "─".repeat(pad), style::RESET)
                                    }
                                    (_, false) => {
                                        let rule = "─".repeat(pad - 1);
                                        format!(" {border}{rule}{}", style::RESET)
                                    }
                                };
                                format!("{}{until}{fill}{right}", style::RESET)
                            }
                            (Some(right), None) => {
                                let pad = width.saturating_sub(used + columns(right));
                                until.clone() + &" ".repeat(pad) + right
                            }
                            (None, _) => String::new(),
                        };
                        format!("{band}{lead}{from}{row}{pad}")
                    }
                    false => match card {
                        Some(_) => {
                            let used = indent + cells(row) + 2;
                            let pad = " ".repeat(width.saturating_sub(used));
                            let reset = style::RESET;
                            format!("{below}{from}{row}{reset}{until}{pad} {side}")
                        }
                        None => format!("{band}{below}{from}{row}"),
                    },
                });
            }
        }
        let tint = self.tint(outcome.band());
        let mut rows: Vec<String> = rows.iter().map(|row| tinted(row, tint)).collect();
        // Cards' heading is inside, under a top edge a copy leaves out.
        if self == Self::Cards {
            let rule = if marked {
                RULE.to_string()
            } else {
                String::new()
            };
            let top = card_edge(None, self.border(outcome), '╭', '╮', width);
            rows.insert(0, top + &rule);
        }
        rows.join("\n")
    }
}

impl Design {
    /// Whether the look draws cards around prompts and calls.
    fn carded(self) -> bool {
        matches!(self, Self::Cards | Self::Tinted | Self::Ribbons)
    }
    /// The band a card holding `band`'s rows is filled with: in tinted cards, that one.
    fn tint(self, band: Band) -> Option<Band> {
        matches!(self, Self::Tinted | Self::Ribbons).then_some(band)
    }
    /// Whether a card around `band`'s rows is open, without sides: a tinted one on a painted fill.
    fn open(self, band: Band) -> bool {
        self.tint(band).is_some_and(Band::painted)
    }
    /// What takes a card's `corner` around `band`'s rows: in an open card, the rule where it runs
    /// the full width, else a space.
    fn corner(self, band: Band, corner: char) -> char {
        match (self.open(band), self) {
            (false, _) => corner,
            (true, Self::Ribbons) => '─',
            (true, _) => ' ',
        }
    }
    /// The color of a card's border around a call: in cards, the warning's while it runs and
    /// a neutral one once it ended, its glyph saying how; in tinted cards, how it went.
    fn border(self, outcome: Outcome) -> Style {
        match (self, outcome) {
            (Self::Cards, Outcome::Running) => style::OUTCOME_RUNNING,
            (Self::Cards, _) => style::CARD_BORDER,
            (_, outcome) => outcome.style(),
        }
    }
    /// A card's side beside `band`'s rows, in `border`: in an open card, a space.
    fn side(self, band: Band, border: Style) -> String {
        match self.open(band) {
            true => " ".into(),
            false => format!("{border}│{}", style::RESET),
        }
    }
    /// The color of a rail beside a call's rows, for how it went.
    fn rail(self, outcome: Outcome) -> Style {
        if self == Self::Mono {
            return match outcome {
                Outcome::Failed => style::MONO_FAILED,
                _ => style::RAIL,
            };
        }
        match outcome {
            Outcome::Failed => style::RAIL_FAILED,
            Outcome::Running => style::RAIL_RUNNING,
            Outcome::Done if self == Self::Rails => style::RAIL_DONE,
            Outcome::Done => style::RAIL,
        }
    }
}

impl Design {
    /// `style` as this look shows the harness's own marks in it: in mono, a failure's bold in
    /// the error color, a running call's bold, and every other without hue; in the others,
    /// unchanged.
    pub(super) fn tone(self, style: Style) -> Style {
        if self != Self::Mono {
            return style;
        }
        match style {
            style::OUTCOME_FAILED | style::SUBAGENT_FAILED => style::MONO_FAILED,
            style::OUTCOME_RUNNING | style::SUBAGENT_RUNNING => style::MONO_MARK,
            style::OUTCOME_DONE | style::SUBAGENT_DONE | style::TOOL_PATH => style::MONO_TEXT,
            style::TOOL_RANGE => style::MUTED,
            style::WARNING | style::NOTICE | style::PROMPT_MARK | style::MESSAGE_LABEL => {
                style::MONO_MARK
            }
            style::MESSAGE_RULE => style::RAIL,
            style => style,
        }
    }
}

/// The timeline's spine and the space after it, as the gutter of rows on it without a node.
fn spine_gutter() -> String {
    format!("{}│{} ", style::RAIL, style::RESET)
}

/// The timeline's spine alone, as a blank row between its blocks shows it; a copy holds the row
/// as empty.
pub(super) fn spine(marked: bool) -> String {
    let from = if marked {
        FROM.to_string()
    } else {
        String::new()
    };
    format!("{}│{}{from}", style::RAIL, style::RESET)
}

/// Whether `shown`, a row's text without styles, is on the timeline's spine: it starts with a
/// node or the spine.
pub(super) fn on_spine(shown: &str) -> bool {
    shown.starts_with(['│', '┊', '◆', '◇', '◈', '○', '●', '✗', '!'])
}

/// What outline's heading calls what tool `name` does, as it runs or once it ran; a tool with no
/// verb of its own, by its name.
fn verb(name: &str, outcome: Outcome) -> &str {
    let running = outcome == Outcome::Running;
    match name {
        "bash" => ["Ran", "Running"][running as usize],
        "read" => ["Read", "Reading"][running as usize],
        "edit" => ["Edited", "Editing"][running as usize],
        "write" => ["Wrote", "Writing"][running as usize],
        "grep" | "find" => ["Searched", "Searching"][running as usize],
        "ls" => ["Listed", "Listing"][running as usize],
        name => name,
    }
}

/// Where the lines of a heading after its first start: under the first's text when that leaves
/// room.
fn indent_of(lead_columns: usize, width: usize) -> usize {
    match lead_columns < width / 2 {
        true => lead_columns,
        false => 2,
    }
}

/// Where the theme gives `band` no background of its own (as "Terminal colors"), the edge a
/// panel shows in place of its first column, in the color of what it holds, so that its rows
/// still read as one block.
fn edge(band: Band) -> Option<String> {
    let style = match band {
        Band::Prompt => style::PROMPT_MARK,
        Band::Running => style::OUTCOME_RUNNING,
        Band::Done => style::OUTCOME_DONE,
        Band::Failed => style::OUTCOME_FAILED,
        Band::Selected | Band::Message => return None,
    };
    (!band.painted()).then(|| format!("{style}▎{}", style::RESET))
}

/// The color of `band`'s background as text, to draw half a row of it with `▄` or `▀`: where the
/// theme paints it in an exact color.
pub(super) fn ink(band: Band) -> Option<String> {
    band.painted().then(|| foreground(band.get())).flatten()
}

/// The background an SGR `escape` sets in an exact color, as a text color.
fn foreground(escape: &str) -> Option<String> {
    let params = escape.strip_prefix("\x1b[")?.strip_suffix('m')?;
    let params: Vec<&str> = params.split(';').collect();
    let mut at = 0;
    while at < params.len() {
        match (params[at], params.get(at + 1)) {
            ("48", Some(&"2")) => {
                let rgb = params.get(at + 2..at + 5)?;
                return Some(format!("\x1b[38;2;{}m", rgb.join(";")));
            }
            ("38", Some(&"2")) => at += 5,
            ("38" | "48", Some(&"5")) => at += 3,
            _ => at += 1,
        }
    }
    None
}

/// A row of `band` alone, as panels pad their blocks.
pub(super) fn pad_row(band: Band) -> String {
    format!("{}{}", band.mark(), edge(band).unwrap_or_default())
}

/// A card's top or bottom edge, `width` columns wide, between its `left` and `right` corners, in
/// `style`, filled with `tint` if any; a copy leaves it out.
fn card_edge(tint: Option<Band>, style: Style, left: char, right: char, width: usize) -> String {
    let rule = "─".repeat(width.saturating_sub(2));
    tinted(&format!("{style}{left}{rule}{right}{}", style::RESET), tint)
}

/// `row` filled with `tint`'s background where the theme paints it, each reset in it starting
/// the fill again; unlike a band, which takes the whole row, it ends with the row's own cells.
fn tinted(row: &str, tint: Option<Band>) -> String {
    match tint.filter(|tint| tint.painted()) {
        Some(tint) => {
            let on = tint.get();
            let row = row.replace(style::RESET, &format!("{}{on}", style::RESET));
            format!("{on}{row}{}", style::RESET)
        }
        None => row.to_owned(),
    }
}

/// The cells `text` takes on screen: its marks for the full screen take none.
fn cells(text: &str) -> usize {
    use unicode_width::UnicodeWidthChar;
    let shown = plain(text);
    shown
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| c.width().unwrap_or(0))
        .sum()
}

/// The length of the line range a read's summary ends with (`:3-10`, `:3`), or 0.
fn line_range(summary: &str) -> usize {
    let Some(colon) = summary.rfind(':') else {
        return 0;
    };
    let range = &summary[colon + 1..];
    let mut parts = range.splitn(2, '-');
    let digits = |part: Option<&str>| {
        part.is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    };
    let first = parts.next();
    let ok = digits(first) && parts.next().is_none_or(|end| digits(Some(end)));
    match ok {
        true => summary.len() - colon,
        false => 0,
    }
}

/// How a call went, as its heading and the rows under it show.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Outcome {
    Running,
    Done,
    Failed,
}

impl Outcome {
    pub(super) fn glyph(self) -> char {
        match self {
            Self::Running => '○',
            Self::Done => '✓',
            Self::Failed => '✗',
        }
    }
    pub(super) fn style(self) -> Style {
        match self {
            Self::Running => style::OUTCOME_RUNNING,
            Self::Done => style::OUTCOME_DONE,
            Self::Failed => style::OUTCOME_FAILED,
        }
    }
    fn label_style(self) -> Style {
        match self {
            Self::Running => style::LABEL_RUNNING,
            Self::Done => style::LABEL_DONE,
            Self::Failed => style::LABEL_FAILED,
        }
    }
    pub(super) fn band(self) -> Band {
        match self {
            Self::Running => Band::Running,
            Self::Done => Band::Done,
            Self::Failed => Band::Failed,
        }
    }
}

/// How a look frames a message of the harness's own: the rows above and below its text, which a
/// copy leaves out, and the gutter before each row of it.
pub(super) struct Frame {
    pub(super) above: Option<String>,
    pub(super) gutter: Gutter,
    pub(super) below: Option<String>,
    /// Whether the frame shows the label, which the text then leaves out.
    pub(super) titled: bool,
}

/// The margin's label for a message of the harness's own labeled `label`.
fn margin_message(label: &str) -> String {
    match label {
        "session" => "chain".into(),
        "command" => "cmd".into(),
        "compaction" => "recap".into(),
        "release notes" => "notes".into(),
        label => label.chars().take(MARGIN - 1).collect(),
    }
}

/// What goes before each row of a block: the first row's, then the others', which take the
/// same `columns`; a gutter for a copy (`text::FROM`) if marked, and on a band if any.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Gutter {
    pub(super) first: String,
    pub(super) rest: String,
    /// What an empty row of the block shows.
    pub(super) blank: String,
    pub(super) columns: usize,
    /// What closes each row at the right, after `fill` columns of text, as a card's side.
    right: String,
    fill: usize,
    /// The band a card's rows are filled with, as tinted cards fill them.
    tint: Option<Band>,
    marked: bool,
}

impl Gutter {
    fn new(first: &str, rest: &str, columns: usize, band: Option<Band>, marked: bool) -> Self {
        let edged = |gutter: &str| match (band.and_then(edge), gutter.strip_prefix(' ')) {
            (Some(edge), Some(rest)) => edge + rest,
            _ => gutter.to_owned(),
        };
        let (first, rest) = (edged(first), edged(rest));
        let band = band.map(Band::mark).map(String::from).unwrap_or_default();
        let from = if marked {
            FROM.to_string()
        } else {
            String::new()
        };
        Self {
            first: format!("{band}{first}{from}"),
            rest: format!("{band}{rest}{from}"),
            blank: format!("{band}{rest}{from}"),
            columns,
            right: String::new(),
            fill: 0,
            tint: None,
            marked,
        }
    }
    /// The gutter with `right` closing each row of a block `width` wide, its columns among the
    /// gutter's, the rows filled with `tint` if any.
    fn closed(self, right: &str, width: usize, tint: Option<Band>) -> Self {
        let fill = width.saturating_sub(self.columns);
        let mut gutter = Self {
            right: right.to_owned(),
            fill,
            tint,
            ..self
        };
        gutter.blank = gutter.row(false, " ");
        gutter
    }
    fn same(gutter: &str, columns: usize, band: Option<Band>, marked: bool) -> Self {
        Self::new(gutter, gutter, columns, band, marked)
    }
    /// A column of `band` before each row, as Scramjet's boxes pad their text.
    pub(super) fn boxed(band: Band, marked: bool) -> Self {
        Self::same(" ", 1, Some(band), marked)
    }
    /// As it is, its styles left out.
    pub(super) fn plain(self) -> Self {
        Self {
            first: plain(&self.first),
            rest: plain(&self.rest),
            blank: plain(&self.blank),
            ..self
        }
    }
    /// Row `row` of the block, the first if `first`.
    pub(super) fn row(&self, first: bool, row: &str) -> String {
        let lead = match (row.is_empty(), first) {
            (true, _) => return self.blank.clone(),
            (false, true) => &self.first,
            (false, false) => &self.rest,
        };
        if self.right.is_empty() {
            return format!("{lead}{row}");
        }
        // A copy of the row ends before the padding and the side.
        let until = if self.marked {
            UNTIL.to_string()
        } else {
            String::new()
        };
        let pad = " ".repeat(self.fill.saturating_sub(cells(row)));
        let row = format!("{lead}{row}{}{until}{pad}{}", style::RESET, self.right);
        tinted(&row, self.tint)
    }
}

/// The margin's columns: a label of up to 6 and a space.
const MARGIN: usize = 7;
const MARGIN_BLANK: &str = "       ";

/// `text` at the right of the margin, in `style`.
fn label(text: &str, style: Style) -> String {
    format!("{style}{text:>width$}{} ", style::RESET, width = MARGIN - 1)
}

/// The margin's label for a tool, and whether it is the tool's whole name: a short word for the
/// harness's own tools with long names, others cut.
fn margin_label(name: &str) -> (String, bool) {
    let short = match name {
        "subagent" => "agent",
        "get_command" => "get",
        "handoff" => "next",
        "get_scramjet_user_input" => "ask",
        "switch_scramjet_model" => "model",
        "create_issue" => "issue",
        "create_pr" => "pr",
        "add_issue_comment" | "add_pr_comment" => "post",
        name if name.chars().count() < MARGIN => return (name.to_owned(), true),
        name => {
            let cut: String = name.chars().take(MARGIN - 2).collect();
            return (format!("{cut}…"), false);
        }
    };
    (short.to_owned(), true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_band_s_exact_background_is_taken_as_a_text_color_past_its_own_text_color() {
        let shown = foreground("\x1b[38;2;148;2;3;48;2;16;20;28m");
        assert_eq!(shown.as_deref(), Some("\x1b[38;2;16;20;28m"));
        assert_eq!(foreground("\x1b[38;5;7;48;5;8m"), None);
        assert_eq!(foreground("\x1b[44m"), None);
    }

    #[test]
    fn each_look_has_a_name() {
        for design in Design::ALL {
            assert_eq!(Design::named(design.name()), Some(design));
        }
        assert_eq!(Design::named("plain"), None);
    }

    #[test]
    fn a_heading_shows_the_call_how_it_went_and_how_long_it_took_at_the_right() {
        let shown = |design: Design, outcome, took| {
            let heading = design.heading("bash", "cargo test", outcome, took, 30, false);
            heading.split('\n').map(plain).collect::<Vec<_>>()
        };
        assert_eq!(
            shown(Design::Rails, Outcome::Failed, Some("1.2s")),
            ["✗ bash cargo test         1.2s"]
        );
        assert_eq!(
            shown(Design::Panels, Outcome::Done, None),
            ["\u{13}▎bash  cargo test           ✓ "]
        );
        assert_eq!(
            shown(Design::Margin, Outcome::Running, None),
            ["  bash cargo test            ○"]
        );
        assert_eq!(
            shown(Design::Margin, Outcome::Done, Some("3.0s")),
            ["  bash cargo test       3.0s ✓"]
        );
        // A command's later lines go under its first.
        let heading = Design::Rails.heading("bash", "cd x\nmake", Outcome::Done, None, 30, false);
        assert_eq!(plain(&heading), "✓ bash cd x\n       make");
        // A panel's edge, in 16 colors as here, runs down them too.
        let heading = Design::Panels.heading("bash", "cd x\nmake", Outcome::Done, None, 30, false);
        let rows: Vec<String> = heading.split('\n').map(plain).collect();
        assert_eq!(rows[1], "\u{13}▎      make");
        // Long names have a short label, or show whole after a cut one.
        let heading = Design::Margin.heading("subagent", "2 tasks", Outcome::Done, None, 20, false);
        assert_eq!(plain(&heading), " agent 2 tasks     ✓");
        let heading = Design::Margin.heading("mcp_search", "q", Outcome::Done, None, 22, false);
        assert_eq!(plain(&heading), "mcp_s… mcp_search q  ✓");
    }

    #[test]
    fn a_card_has_its_call_inside_under_a_plain_top_edge_and_its_sides_down_each_row() {
        let heading = Design::Cards.heading("bash", "cd x\nmake", Outcome::Done, None, 24, true);
        let rows: Vec<String> = heading.split('\n').map(plain).collect();
        // A copy leaves the top edge out, and of each row holds the command alone.
        assert_eq!(
            rows,
            [
                format!("╭──────────────────────╮{RULE}"),
                format!("│ ✓  bash {FROM}cd x{UNTIL}         │"),
                format!("│         {FROM}make{UNTIL}         │"),
            ]
        );
        // Once a call ended its border is neutral, and its glyph says how it went.
        assert!(heading.contains(&format!("{}╭─", style::CARD_BORDER)));
        assert!(heading.contains(&format!("{}✓", style::OUTCOME_DONE)));
        let heading =
            Design::Cards.heading("bash", "make", Outcome::Failed, Some("2.0s"), 24, false);
        let rows: Vec<String> = heading.split('\n').map(plain).collect();
        assert_eq!(rows[1], "│ ✗  bash make    2.0s │");
        assert!(heading.contains(&format!("{}✗", style::LABEL_FAILED)));
        let heading = Design::Cards.heading("bash", "make", Outcome::Running, None, 24, false);
        assert!(heading.contains(&format!("{}╭─", style::OUTCOME_RUNNING)));
        let output = Design::Cards.output(Outcome::Done, 12, true);
        assert_eq!(
            plain(&output.row(true, "ab")),
            format!("│ {FROM}ab{UNTIL}       │")
        );
        assert!(output.first.contains(&format!("{}│", style::CARD_BORDER)));
        let bottom = Design::Cards.bottom(Outcome::Failed, None, 6).unwrap();
        assert!(bottom.starts_with(&format!("{}╰────╯", style::CARD_BORDER)));
        // A prompt after `>`, on its band, or beside its edge where the theme paints none.
        let prompt = Design::Cards.prompt(12, false).unwrap();
        assert_eq!(
            (plain(&prompt.row(true, "hi")), prompt.columns),
            ("\u{11}▎> hi".into(), 3)
        );
        assert_eq!(Design::Cards.prompt_pads(6), (None, None));
        let reasoning = Design::Cards.reasoning(false).unwrap();
        assert_eq!(
            (plain(&reasoning.rest), reasoning.columns),
            (" │ ".into(), 3)
        );
        let notice = |kind| {
            plain(
                &Design::Cards
                    .notice(kind, style::ERROR, false)
                    .unwrap()
                    .first,
            )
        };
        assert_eq!(
            [notice("error"), notice("retry"), notice("note")],
            ["✕ ", "⚠  ", "ℹ "]
        );
    }

    #[test]
    fn a_tinted_card_unpainted_has_its_call_on_the_top_edge_and_its_sides_down_each_row() {
        let heading = Design::Tinted.heading("bash", "cd x\nmake", Outcome::Done, None, 24, true);
        let rows: Vec<String> = heading.split('\n').map(plain).collect();
        // A copy of each row holds the command alone, without the edge or the side.
        assert_eq!(
            rows,
            [
                format!("╭─ ✓ bash {FROM}cd x{UNTIL} ────────╮"),
                format!("│         {FROM}make{UNTIL}         │"),
            ]
        );
        assert!(heading.contains(&format!("{}╭─", style::OUTCOME_DONE)));
        let heading =
            Design::Tinted.heading("bash", "make", Outcome::Failed, Some("2.0s"), 24, false);
        assert_eq!(plain(&heading), "╭─ ✗ bash make ─ 2.0s ─╮");
        let output = Design::Tinted.output(Outcome::Running, 12, true);
        assert_eq!(
            plain(&output.row(true, "ab")),
            format!("│ {FROM}ab{UNTIL}       │")
        );
        assert_eq!(plain(&output.blank), format!("│ {FROM} {UNTIL}        │"));
        assert!(
            output
                .first
                .contains(&format!("{}│", style::OUTCOME_RUNNING))
        );
        // A row too long for the card keeps its text whole.
        assert_eq!(
            plain(&output.row(false, "abcdefghij")),
            format!("│ {FROM}abcdefghij{UNTIL} │")
        );
        let prompt = Design::Tinted.prompt(12, false).unwrap();
        assert_eq!(
            (plain(&prompt.row(true, "hi")), prompt.columns),
            ("│ › hi     │".into(), 6)
        );
        let (above, below) = Design::Tinted.prompt_pads(6);
        assert_eq!(
            (above.as_deref().map(plain), below.as_deref().map(plain)),
            (Some("╭────╮".into()), Some("╰────╯".into()))
        );
        assert_eq!(Design::Panels.bottom(Outcome::Done, None, 6), None);
        let bottom = Design::Tinted.bottom(Outcome::Failed, None, 6).unwrap();
        assert!(bottom.starts_with(&format!("{}╰────╯", style::OUTCOME_FAILED)));
    }

    #[test]
    fn outline_shows_a_command_after_a_dollar_its_output_at_the_edge_and_how_it_went_under_it() {
        let shown = |name, outcome, took| {
            plain(&Design::Outline.heading(name, "src", outcome, took, 30, true))
        };
        // A copy of the heading holds what the call was called with; the time counts at the
        // right only while it runs.
        assert_eq!(
            shown("bash", Outcome::Running, Some("4s")),
            format!("$ {FROM}src{UNTIL}                       4s")
        );
        assert_eq!(
            shown("bash", Outcome::Done, Some("4.0s")),
            format!("$ {FROM}src")
        );
        let running = Design::Outline.heading("bash", "x", Outcome::Running, None, 30, false);
        assert!(running.starts_with(&format!("{}$", style::LABEL_RUNNING)));
        assert_eq!(
            shown("grep", Outcome::Done, None),
            format!("Searched {FROM}src")
        );
        assert_eq!(
            shown("read", Outcome::Running, None),
            format!("Reading {FROM}src")
        );
        assert_eq!(
            shown("mcp_call", Outcome::Done, None),
            format!("mcp_call {FROM}src")
        );
        let bottom = |outcome, took| {
            Design::Outline
                .bottom(outcome, took, 30)
                .map(|row| plain(&row))
        };
        assert_eq!(bottom(Outcome::Running, Some("4s")), None);
        assert_eq!(
            bottom(Outcome::Done, Some("4.0s")).as_deref(),
            Some("✓ • 4.0s")
        );
        assert_eq!(bottom(Outcome::Failed, None).as_deref(), Some("✗"));
        let failed = Design::Outline.bottom(Outcome::Failed, None, 30).unwrap();
        assert!(failed.starts_with(&format!("{}✗", style::OUTCOME_FAILED)));
        let output = Design::Outline.output(Outcome::Failed, 30, true);
        assert_eq!(plain(&output.row(true, "a")), format!("{FROM}a"));
        assert_eq!(plain(&output.row(false, "b")), format!("{FROM}b"));
        let reply = Design::Outline.reply(false).unwrap();
        assert_eq!(plain(&reply.row(true, "ok")), "• ok");
        assert_eq!(plain(&reply.row(false, "more")), "  more");
        let notice = Design::Outline.notice("retry", style::WARNING, false);
        assert_eq!(plain(&notice.unwrap().row(true, "busy")), "■ busy");
        let prompt = Design::Outline.prompt(30, false).unwrap();
        // On the prompt's band.
        let band = Band::Prompt.mark();
        assert_eq!(plain(&prompt.row(true, "hi")), format!("{band}› hi"));
        assert_eq!(Design::Outline.prompt_pads(30), (None, None));
    }

    #[test]
    fn timeline_puts_a_node_on_its_spine_for_each_event_and_the_spine_beside_the_rest() {
        let shown = |outcome, took| {
            plain(&Design::Timeline.heading("bash", "make", outcome, took, 30, true))
        };
        assert_eq!(
            shown(Outcome::Running, Some("4s")),
            format!("○ bash {FROM}make{UNTIL}{}4s", " ".repeat(17))
        );
        assert_eq!(shown(Outcome::Done, None), format!("● bash {FROM}make"));
        assert_eq!(shown(Outcome::Failed, None), format!("✗ bash {FROM}make"));
        let heading = Design::Timeline.heading("bash", "x", Outcome::Done, None, 30, false);
        assert!(heading.starts_with(&format!("{}●", style::OUTCOME_DONE)));
        // A command's later lines keep the spine, in the color of how it went.
        let lines = Design::Timeline.heading("bash", "a\nb", Outcome::Failed, None, 30, false);
        let below = format!("{}│{}      b", style::RAIL_FAILED, style::RESET);
        assert!(lines.ends_with(&below), "{lines:?}");
        let output = Design::Timeline.output(Outcome::Failed, 30, true);
        assert_eq!(plain(&output.row(true, "a")), format!("│ {FROM}a"));
        assert!(output.first.contains(&format!("{}│", style::RAIL_FAILED)));
        let done = Design::Timeline.output(Outcome::Done, 30, false);
        assert!(done.first.contains(&format!("{}│", style::RAIL)));
        let prompt = Design::Timeline.prompt(30, false).unwrap();
        assert_eq!(plain(&prompt.row(true, "hi")), "◆ hi");
        assert_eq!(plain(&prompt.row(false, "there")), "│ there");
        assert!(prompt.first.contains(&format!("{}◆", style::PROMPT_MARK)));
        assert_eq!(Design::Timeline.prompt_pads(30), (None, None));
        let reply = Design::Timeline.reply(false).unwrap();
        assert_eq!(plain(&reply.row(true, "ok")), "◇ ok");
        assert_eq!(plain(&reply.row(false, "")), "│ ");
        let thought = Design::Timeline.reasoning(false).unwrap();
        assert_eq!(plain(&thought.row(true, "hm")), "┊ hm");
        let notice = Design::Timeline
            .notice("retry", style::WARNING, false)
            .unwrap();
        assert_eq!(plain(&notice.row(true, "busy")), "! busy");
        assert_eq!(plain(&notice.row(false, "again")), "│ again");
        let message = Design::Timeline.message(false).unwrap();
        assert_eq!(plain(&message.row(true, "(cancelled)")), "│ (cancelled)");
        assert_eq!(plain(&spine(true)), format!("│{FROM}"));
        assert!(on_spine("● bash make") && on_spine("│") && !on_spine("Scramjet"));
    }

    #[test]
    fn mono_shows_how_a_call_went_by_glyph_weight_and_rail_with_no_hue_but_a_failures() {
        let reset = style::RESET;
        let shown =
            |outcome, took| plain(&Design::Mono.heading("bash", "make", outcome, took, 30, true));
        assert_eq!(
            shown(Outcome::Running, Some("4s")),
            format!("○ bash {FROM}make{UNTIL}{}4s", " ".repeat(17))
        );
        assert_eq!(shown(Outcome::Done, None), format!("✓ bash {FROM}make"));
        assert_eq!(shown(Outcome::Failed, None), format!("✗ bash {FROM}make"));
        let heading = |outcome| Design::Mono.heading("read", "a.rs:3", outcome, None, 30, false);
        assert!(heading(Outcome::Running).starts_with(&format!("{}○", style::MONO_MARK)));
        assert!(heading(Outcome::Done).starts_with(&format!("{}✓", style::MONO_TEXT)));
        assert!(heading(Outcome::Failed).starts_with(&format!("{}✗", style::MONO_FAILED)));
        let path = format!("{}a.rs{reset}{}:3{reset}", style::MONO_TEXT, style::MUTED);
        assert!(heading(Outcome::Done).contains(&path));
        let rail = |outcome| Design::Mono.output(outcome, 30, false).first;
        assert_eq!(rail(Outcome::Running), format!("{}┆{reset} ", style::RAIL));
        assert_eq!(rail(Outcome::Done), format!("{}│{reset} ", style::RAIL));
        assert_eq!(
            rail(Outcome::Failed),
            format!("{}┃{reset} ", style::MONO_FAILED)
        );
        let output = Design::Mono.output(Outcome::Done, 30, true);
        assert_eq!(plain(&output.row(true, "a")), format!("│ {FROM}a"));
        let prompt = Design::Mono.prompt(30, false).unwrap();
        assert_eq!(plain(&prompt.row(true, "hi")), "› hi");
        assert_eq!(plain(&prompt.row(false, "there")), "  there");
        assert!(prompt.first.contains(&format!("{}›", style::MONO_MARK)));
        let rule = format!("{}{}{reset}", style::RAIL, "─".repeat(30));
        assert_eq!(Design::Mono.prompt_pads(30), (Some(rule), None));
        let reply = Design::Mono.reply(false).unwrap();
        assert_eq!(plain(&reply.row(true, "ok")), "  ok");
        let thought = Design::Mono.reasoning(false).unwrap();
        assert_eq!(plain(&thought.row(true, "hm")), "  hm");
        let retry = Design::Mono.notice("retry", style::WARNING, false).unwrap();
        assert_eq!(plain(&retry.row(true, "busy")), "! busy");
        assert!(retry.first.starts_with(&format!("{}!", style::MONO_MARK)));
        let error = Design::Mono.notice("error", style::ERROR, false).unwrap();
        assert!(error.first.starts_with(&format!("{}!", style::ERROR)));
        assert_eq!(Design::Mono.tone(style::WARNING), style::MONO_MARK);
        assert_eq!(Design::Mono.tone(style::SUBAGENT_DONE), style::MONO_TEXT);
        assert_eq!(Design::Mono.tone(style::ERROR), style::ERROR);
        assert_eq!(Design::Panels.tone(style::WARNING), style::WARNING);
        let message = Design::Mono.message(false).unwrap();
        assert_eq!(plain(&message.row(true, "(cancelled)")), "  (cancelled)");
    }

    #[test]
    fn a_file_tools_path_takes_the_accent_and_a_reads_lines_the_warning_color() {
        let (path, range, reset) = (style::TOOL_PATH, style::TOOL_RANGE, style::RESET);
        let heading =
            |name, summary| Design::Panels.heading(name, summary, Outcome::Done, None, 60, false);
        assert!(
            heading("read", "src/main.rs:3-10")
                .contains(&format!("{path}src/main.rs{reset}{range}:3-10{reset}"))
        );
        assert!(heading("edit", "a:b.rs").contains(&format!("{path}a:b.rs{reset}")));
        assert!(
            heading("grep", "/x in y/ in src").contains(&format!("/x in y/ in {path}src{reset}"))
        );
        assert!(!heading("bash", "cat src/main.rs").contains(path.get()));
        assert_eq!(line_range("a.rs:3"), 2);
        assert_eq!(line_range("a.rs:3-"), 0);
        assert_eq!(line_range("a.rs"), 0);
    }

    #[test]
    fn gutters_go_before_each_row_and_blank_rows_keep_rails_and_bands() {
        let rails = Design::Rails.output(Outcome::Failed, 40, true);
        assert_eq!(plain(&rails.row(true, "x")), format!("│ {FROM}x"));
        // A copy of an empty row holds nothing of its rail.
        assert_eq!(plain(&rails.blank), format!("│ {FROM}"));
        assert!(rails.first.contains(style::RAIL_FAILED.get()));
        let done = Design::Rails.output(Outcome::Done, 40, false);
        assert!(done.first.contains(style::RAIL_DONE.get()));
        let reply = Design::Rails.reply(false).unwrap();
        assert_eq!(plain(&reply.row(true, "ok")), "▏ ok");
        let notice = Design::Rails
            .notice("retry", style::WARNING, false)
            .unwrap();
        assert_eq!(plain(&notice.row(true, "a")), "! a");
        assert_eq!(plain(&notice.row(false, "b")), "  b");
        // Panels put a notice, and a message of the session's own, at the replies' edge.
        let notice = Design::Panels
            .notice("retry", style::WARNING, false)
            .unwrap();
        assert_eq!(plain(&notice.row(true, "a")), " a");
        for design in Design::ALL {
            let reply = design.reply(false).map_or(0, |gutter| gutter.columns);
            let message = design.message(false).map_or(0, |gutter| gutter.columns);
            assert_eq!(message, reply, "{design:?}");
        }
        assert_eq!(
            plain(&Design::Margin.message(true).unwrap().blank),
            format!("       {FROM}")
        );
        // The margin labels a notice with its kind, in its color.
        let notice = Design::Margin
            .notice("retry", style::WARNING, false)
            .unwrap();
        assert_eq!(plain(&notice.row(true, "a")), " retry a");
        assert_eq!(plain(&notice.row(false, "b")), "       b");
        assert!(notice.first.contains(style::WARNING.get()));
        // Its output keeps the width but for a thin rail in the color of how the call went.
        let failed = Design::Margin.output(Outcome::Failed, 40, false);
        assert_eq!(
            (plain(&failed.row(true, "x")), failed.columns),
            ("▏ x".into(), 2)
        );
        assert!(failed.first.contains(style::RAIL_FAILED.get()));
        assert!(
            Design::Margin
                .output(Outcome::Done, 40, false)
                .first
                .contains(style::RAIL.get())
        );
        // A rule above a prompt says where a turn starts.
        let (above, below) = Design::Margin.prompt_pads(5);
        assert_eq!(
            (above.as_deref().map(plain), below),
            (Some("─".repeat(5)), None)
        );
        let classic = Design::Classic.output(Outcome::Done, 40, true);
        assert_eq!(plain(&classic.row(true, "x")), format!("  ⎿  {FROM}x"));
        assert_eq!(classic.row(false, "x"), format!("     {FROM}x"));
        assert_eq!(classic.row(false, ""), "");
        let panels = Design::Panels.prompt(40, false).unwrap();
        // In 16 colors, as here, an edge in the accent stands for the prompt's band.
        assert_eq!(plain(&panels.row(true, "hi")), "\u{11}▎› hi");
        assert_eq!(plain(&panels.row(false, "")), "\u{11}▎  ");
        assert!(panels.first.contains(&format!("{}▎", style::PROMPT_MARK)));
        assert_eq!(plain(&pad_row(Band::Prompt)), "\u{11}▎");
        assert_eq!(plain(&pad_row(Band::Message)), "\u{16}");
        let margin = Design::Margin.reasoning(false).unwrap();
        assert_eq!(plain(&margin.row(true, "a")), " think a");
        assert_eq!(plain(&margin.row(false, "b")), "       b");
        // A reply is labeled, so it does not read as part of the call before it.
        let reply = Design::Margin.reply(false).unwrap();
        assert_eq!(plain(&reply.row(true, "ok")), " reply ok");
        assert_eq!(plain(&reply.row(false, "more")), "       more");
    }
}
