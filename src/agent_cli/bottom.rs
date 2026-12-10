//! How the full screen's bottom looks (the `bottom` setting): the status row, the prompt or a
//! dialog in its place, and the footer. `pi` is Scramjet's; the others are made for the user to
//! pick from, each keeping all that the footer and the status row tell.

use super::footer::Parts;
use super::selection;
use super::style::{self, Band, RESET, Style};
use super::text::{FROM, RULE, UNTIL, clip, columns, plain};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Bottom {
    /// As Scramjet's: rules above and below the prompt in the thinking level's color, and two
    /// footer lines, the second's counts cut first, then the model, on a narrow screen.
    #[default]
    Pi,
    /// After Gemini CLI's input and footer: the prompt after a `>` in the thinking level's color
    /// on the prompt's band, between half rows of it (rules in that color in a theme without
    /// backgrounds), each dialog in a rounded box with its title inside; under it labelled
    /// columns spread across the row, where the session is with its modes and then what it
    /// uses, or where they take more than two rows of them, the values alone, wrapped.
    Boxed,
    /// After Codex's composer: the prompt, or a dialog in its place, on the prompt's background
    /// with a row of it above and below, or between rules in a theme without backgrounds; the
    /// prompt after a bold `›` in the thinking level's color; under it the figures the user
    /// reads most with the model at the right, then where the session is with its modes,
    /// wrapped onto more rows rather than cut.
    Composer,
    /// After status bars' segments: the prompt and dialogs as pi's; under them where the
    /// session is with its modes, and at the right the output rate, the context's fill with a
    /// gauge, the cost and the model after a mark in the thinking level's color, on no
    /// background, wrapped onto more rows rather than cut.
    Bar,
}

impl Bottom {
    /// The default and the one `/settings` recommends.
    pub(super) const RECOMMENDED: Bottom = Self::Bar;

    pub(super) const ALL: [Bottom; 4] = [Self::Pi, Self::Boxed, Self::Composer, Self::Bar];

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Pi => "pi",
            Self::Boxed => "boxed",
            Self::Composer => "composer",
            Self::Bar => "bar",
        }
    }

    pub(super) fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|bottom| bottom.name() == name)
    }
}

/// A piece of the footer's text and its style.
pub(super) type Segment = (String, Style);

const BETWEEN: &str = " · ";

/// A piece of the footer under its label.
pub(super) type Column = (&'static str, Segment);

/// The least gap between two labelled columns, as Gemini CLI's footer.
const GAP: usize = 3;

/// `items` across a row `room` columns wide, as Gemini CLI's footer: each label dim over its
/// value, the first at the left, the last at the right and the gaps between them even; `None`
/// where they do not fit `GAP` apart.
pub(super) fn labelled(items: &[Column], room: usize) -> Option<[String; 2]> {
    let widths: Vec<usize> = (items.iter())
        .map(|(label, (text, _))| columns(label).max(columns(text)))
        .collect();
    let used: usize = widths.iter().sum();
    let gaps = items.len().saturating_sub(1);
    if items.is_empty() || used + GAP * gaps > room {
        return None;
    }
    let free = room - used;
    let (mut labels, mut values) = (String::new(), String::new());
    for (at, ((label, (text, style)), width)) in items.iter().zip(&widths).enumerate() {
        if at > 0 {
            let gap = " ".repeat(free / gaps + usize::from(at <= free % gaps));
            labels += &gap;
            values += &gap;
        }
        let last = at > 0 && at == gaps;
        let placed = |shown: String, used: usize| {
            let padding = " ".repeat(width - used);
            match last {
                true => padding + &shown,
                false => shown + &padding,
            }
        };
        labels += &placed(format!("{}{label}{RESET}", style::FOOTER), columns(label));
        values += &placed(format!("{style}{text}{RESET}"), columns(text));
    }
    Some([labels, values])
}

/// `segments` packed onto rows of at most `room` columns, `between` them; one wider than a row
/// is clipped.
fn pack(segments: &[Segment], room: usize, between: &str) -> Vec<Vec<Segment>> {
    let mut rows: Vec<(Vec<Segment>, usize)> = Vec::new();
    for (text, style) in segments.iter().filter(|(text, _)| !text.is_empty()) {
        let text = clip(text, room);
        let used = columns(&text);
        match rows.last_mut() {
            Some((row, width)) if *width + columns(between) + used <= room => {
                row.push((text, *style));
                *width += columns(between) + used;
            }
            _ => rows.push((vec![(text, *style)], used)),
        }
    }
    rows.into_iter().map(|(row, _)| row).collect()
}

fn joined(row: &[Segment], between: &str) -> (String, usize) {
    let shown_between = format!("{}{between}{RESET}", style::FOOTER);
    let shown = (row.iter())
        .map(|(text, style)| format!("{style}{text}{RESET}"))
        .collect::<Vec<_>>()
        .join(&shown_between);
    let width = (row.iter()).map(|(text, _)| columns(text)).sum::<usize>()
        + columns(between) * row.len().saturating_sub(1);
    (shown, width)
}

/// `left`'s segments from the left of rows `room` columns wide, and `right`'s at the right of
/// the last of them, two columns apart at least, or where they do not fit there on rows of their
/// own at the right.
pub(super) fn spread(left: &[Segment], right: &[Segment], room: usize) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();
    let mut last = 0;
    for row in pack(left, room, BETWEEN) {
        let (shown, width) = joined(&row, BETWEEN);
        rows.push(shown);
        last = width;
    }
    let right = pack(right, room, BETWEEN);
    let beside = rows.len() == 1 || right.len() == 1;
    for (index, row) in right.iter().enumerate() {
        let (shown, width) = joined(row, BETWEEN);
        match rows.last_mut() {
            Some(previous) if index == 0 && beside && last > 0 && last + 2 + width <= room => {
                *previous += &" ".repeat(room - last - width);
                *previous += &shown;
            }
            _ => rows.push(" ".repeat(room - width) + &shown),
        }
        last = 0;
    }
    rows
}

/// The context's gauge, `CELLS` wide.
const CELLS: usize = 10;

/// A gauge `cells` wide of `percent`, in half cells as rich's progress bars: the filled part,
/// `━` and a `╸` for a half, and the rest. Any fill shows half a cell at least.
fn gauge(percent: f64, cells: usize) -> (String, String) {
    let halves = (percent.clamp(0.0, 100.0) * (cells * 2) as f64 / 100.0).round() as usize;
    let halves = match percent > 0.0 {
        true => halves.max(1),
        false => 0,
    };
    let (full, half) = (halves / 2, halves % 2);
    let filled = "━".repeat(full) + if half == 1 { "╸" } else { "" };
    (filled, "━".repeat(cells - full - half))
}

/// `pieces` as one segment, each in its own style.
fn joined_pieces(pieces: &[(&str, Style)]) -> Segment {
    let shown = (pieces.iter())
        .map(|(text, style)| format!("{style}{text}{RESET}"))
        .collect::<String>();
    (shown, style::NONE)
}

/// The footer as a status bar, rows `room` columns wide: where the session is and its modes,
/// then at the right the output rate, how full the context is with its gauge, the cost and the
/// model, after a mark in `level`, the thinking level's style; nothing on a background.
pub(super) fn bar(parts: &Parts, level: Style, room: usize) -> Vec<String> {
    let mut right: Vec<Segment> = Vec::new();
    if let Some((rate, style)) = &parts.rate {
        right.push((rate.clone(), *style));
    }
    let (context, style) = &parts.context;
    if !context.is_empty() {
        let plain = (context.clone(), *style);
        right.push(match parts.fill {
            Some(fill) => {
                let (filled, rest) = gauge(fill, CELLS);
                let gauged = joined_pieces(&[
                    (&filled, *style),
                    (&rest, style::FOOTER),
                    (" ", style::NONE),
                    (context, *style),
                ]);
                match columns(&gauged.0) <= room {
                    true => gauged,
                    false => plain,
                }
            }
            None => plain,
        });
    }
    if let Some((cost, style)) = &parts.cost {
        right.push((cost.clone(), *style));
    }
    let (model, _) = &parts.model;
    right.push(joined_pieces(&[
        ("▌", level),
        (" ", style::NONE),
        (model, style::FOOTER_FIGURE),
    ]));
    let left: Vec<Segment> = parts.place.iter().chain(&parts.modes).cloned().collect();
    spread(&left, &right, room)
}

/// A box's top or bottom edge `width` columns wide in `border`, from `left` to `right`, with
/// `label` (styled) after its first stretch.
pub(super) fn edge(
    border: Style,
    (left, right): (char, char),
    label: &str,
    width: usize,
) -> String {
    let inner = width.saturating_sub(2);
    let label = match label.is_empty() {
        true => String::new(),
        false => clip(&format!(" {label}{} ", border), inner.saturating_sub(3)),
    };
    let lead = match label.is_empty() {
        true => "",
        false => "───",
    };
    let rest = inner.saturating_sub(columns(lead) + columns(&label));
    format!(
        "{border}{left}{lead}{RESET}{label}{border}{}{right}{RESET}",
        "─".repeat(rest)
    )
}

/// `rows`, each at most `width - 4` columns, between a box's sides in `border`, `width` columns
/// wide; a copy of a row leaves the sides out.
pub(super) fn sides(border: Style, rows: &[String], width: usize) -> Vec<String> {
    let inner = width.saturating_sub(4);
    (rows.iter())
        .map(|row| {
            let used = selection::width(&selection::row(row).shown);
            let padding = " ".repeat(inner.saturating_sub(used));
            let until = match row.contains(UNTIL) {
                true => String::new(),
                false => UNTIL.to_string(),
            };
            format!("{border}│{RESET} {FROM}{row}{padding}{until} {border}│{RESET}")
        })
        .collect()
}

/// What the rows above and below the prompt's band are.
#[derive(Clone, Copy)]
pub(super) enum Pads<'a> {
    /// Rows of the band, as Codex's composer.
    Band,
    /// Half rows of the band, `▄` above and `▀` below in its color (`ink`), as Gemini CLI's
    /// input.
    Halves(&'a str),
    /// Rules in this style, where the theme paints no band, as Codex where it does not know the
    /// terminal's background and Gemini CLI without one; a copy leaves them out.
    Rules(Style),
}

/// `rows`, each at most `width - margin` columns, `margin` columns in on the prompt's band,
/// with `pads` above and below holding `above` and `below` at their right, `width` columns
/// wide.
pub(super) fn banded(
    rows: &[String],
    (above, below): (&str, &str),
    (margin, width): (usize, usize),
    pads: Pads,
) -> Vec<String> {
    let band = Band::Prompt.mark();
    let padding = |label: &str, half: &str| {
        let label = clip(label, width.saturating_sub(2));
        let used = columns(&label);
        let (pad, style) = match pads {
            Pads::Band => {
                return format!(
                    "{band}{}{}{label}{RESET}",
                    " ".repeat(width - used),
                    style::MUTED
                );
            }
            Pads::Halves(ink) => (half, ink.to_owned()),
            Pads::Rules(rule) => ("─", rule.to_string()),
        };
        match used {
            0 => format!("{RULE}{style}{}{RESET}", pad.repeat(width)),
            _ => format!(
                "{RULE}{style}{}{RESET} {}{label}{RESET} {style}{pad}{RESET}",
                pad.repeat(width.saturating_sub(used + 3)),
                style::MUTED
            ),
        }
    };
    let side = format!("{band}{}", " ".repeat(margin));
    let mut shown = vec![padding(above, "▄")];
    shown.extend(rows.iter().map(|row| format!("{side}{FROM}{row}")));
    shown.push(padding(below, "▀"));
    shown
}

/// Whether `row` is a rule, all `─`.
pub(super) fn is_rule(row: &str) -> bool {
    let text = plain(row);
    let text = text.trim();
    !text.is_empty() && text.chars().all(|c| c == '─')
}

#[cfg(test)]
mod tests;
