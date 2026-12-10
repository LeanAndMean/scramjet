//! Shows an edit's diff as Scramjet renders it: changed lines in full, wrapped under their text,
//! with the changed words of a line replaced by one other line in inverse. Unchanged lines are
//! only context, so they are cut to the width.

use super::style::{
    DIFF_ADDED, DIFF_CHANGED, DIFF_CHANGED_END, DIFF_CONTEXT, DIFF_REMOVED, RESET, Style,
};
use super::text::{Wrap, clip, printable};
use scramjet::agent::sequence_diff;
use unicode_width::UnicodeWidthStr;

/// Screen rows a diff may take in a tool block, besides the note about the lines left out.
pub(super) const ROWS: usize = 40;

/// The rows showing `diff`, whose lines are `{mark}{number} {text}` as the edit tool writes them,
/// in `width` columns, styled when `color` is set, the rows a line wraps to `marked` for a copy
/// that joins them (`text::JOINED`) if asked; at most `limit`, besides the note about the lines
/// left out, which ends with `hint`.
pub(super) fn rows(
    diff: &str,
    width: usize,
    color: bool,
    marked: bool,
    limit: usize,
    hint: &str,
) -> Vec<String> {
    let lines: Vec<&str> = diff.lines().collect();
    let mark = |i: usize| lines.get(i).and_then(|line| line.chars().next());
    let mut rows = Vec::new();
    let mut paired = None;
    for (i, line) in lines.iter().enumerate() {
        let line_rows = match mark(i) {
            Some(changed @ ('-' | '+')) => {
                let (gutter, text) = split(line);
                let lone_pair = changed == '-'
                    && (i == 0 || mark(i - 1) != Some('-'))
                    && mark(i + 1) == Some('+')
                    && mark(i + 2) != Some('+');
                let text = match paired.take() {
                    Some(text) => text,
                    None if color && lone_pair => {
                        let (old, new) =
                            highlighted(&printable(text), &printable(split(lines[i + 1]).1));
                        paired = Some(new);
                        old
                    }
                    None => printable(text),
                };
                let style = if changed == '-' {
                    DIFF_REMOVED
                } else {
                    DIFF_ADDED
                };
                wrapped(gutter, &text, width, style, color, marked, limit)
            }
            _ => vec![styled(DIFF_CONTEXT, &clip(&printable(line), width), color)],
        };
        if !rows.is_empty() && rows.len() + line_rows.len() > limit {
            let note = format!(
                "… ({} more lines, {} total{hint})",
                lines.len() - i,
                lines.len()
            );
            rows.push(styled(DIFF_CONTEXT, &note, color));
            break;
        }
        rows.extend(line_rows);
    }
    rows
}

/// A changed line's gutter (its mark, number and the space after them) and its text.
fn split(line: &str) -> (&str, &str) {
    let number = line[1..].trim_start_matches(' ');
    let text = number.trim_start_matches(|c: char| c.is_ascii_digit());
    line.split_at((line.len() - text.len() + 1).min(line.len()))
}

/// A changed line's rows: the gutter, then its text wrapped under itself. A line longer than
/// all the `limit` rows a diff may take ends with `…` in place of its last row.
fn wrapped(
    gutter: &str,
    text: &str,
    width: usize,
    style: Style,
    color: bool,
    marked: bool,
    limit: usize,
) -> Vec<String> {
    let blank = " ".repeat(gutter.width());
    let mut wrap = Wrap::new(width.saturating_sub(blank.len()).max(10)).marking(marked);
    let text = wrap.push(text) + &wrap.finish();
    let lines: Vec<&str> = text.split('\n').collect();
    let cut = lines.len() > limit;
    let mut rows = Vec::new();
    let mut inverse = false;
    for (k, line) in lines.iter().enumerate().take(match cut {
        true => limit - 1,
        false => limit,
    }) {
        // A highlight that a break interrupts continues after the next row's indentation.
        let (indent, rest) = line.split_at(line.len() - line.trim_start_matches(' ').len());
        let reopen = if inverse { DIFF_CHANGED } else { "" };
        let gutter = if k == 0 { gutter } else { &blank };
        rows.push(styled(
            style,
            &format!("{gutter}{indent}{reopen}{rest}"),
            color,
        ));
        inverse = match (line.rfind(DIFF_CHANGED), line.rfind(DIFF_CHANGED_END)) {
            (Some(on), off) => off.is_none_or(|off| off < on),
            (None, off) => inverse && off.is_none(),
        };
    }
    if cut {
        rows.push(styled(style, &format!("{blank}…"), color));
    }
    rows
}

/// The two lines of a one-line change with the words that differ in inverse. Spaces between
/// changed words belong to their highlight; indentation never does.
fn highlighted(old: &str, new: &str) -> (String, String) {
    let mut ops = Vec::new();
    sequence_diff(&words(old), &words(new), &mut ops);
    let side = |changed: char| {
        let mut words: Vec<(&str, bool)> = ops
            .iter()
            .filter(|(mark, _)| *mark == ' ' || *mark == changed)
            .map(|(mark, word)| (*word, *mark == changed))
            .collect();
        for k in 1..words.len().saturating_sub(1) {
            if words[k].0.trim().is_empty() && words[k - 1].1 && words[k + 1].1 {
                words[k].1 = true;
            }
        }
        if let Some(first) = words.first_mut()
            && first.0.trim().is_empty()
        {
            first.1 = false;
        }
        let mut out = String::new();
        let mut on = false;
        for (word, changed) in words {
            if changed != on {
                out.push_str(if changed {
                    DIFF_CHANGED
                } else {
                    DIFF_CHANGED_END
                });
                on = changed;
            }
            out.push_str(word);
        }
        if on {
            out.push_str(DIFF_CHANGED_END);
        }
        out
    };
    (side('-'), side('+'))
}

/// Runs of letters, digits and underscores, runs of whitespace, and single other characters.
fn words(text: &str) -> Vec<&str> {
    let kind = |c: char| match c {
        c if c.is_alphanumeric() || c == '_' => 0,
        c if c.is_whitespace() => 1,
        _ => 2,
    };
    let mut words = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((start, c)) = chars.next() {
        let mut end = start + c.len_utf8();
        if kind(c) != 2 {
            while let Some(&(next, d)) = chars.peek()
                && kind(d) == kind(c)
            {
                end = next + d.len_utf8();
                chars.next();
            }
        }
        words.push(&text[start..end]);
    }
    words
}

fn styled(style: Style, text: &str, color: bool) -> String {
    match color {
        true => format!("{style}{text}{RESET}"),
        false => text.to_owned(),
    }
}

#[cfg(test)]
mod tests;
