//! What the full screen shows as a session starts (the `banner` setting): the plain lines, or
//! one of the variants made for the user to pick from. Each renders again at the screen's
//! width, and Ctrl+O expands it to every key and what was loaded.

use super::installed::count;
use super::keymap::{self, Binding as B};
use super::style::{self, RESET, Style};
use super::text::{FROM, RULE, UNTIL, clip, columns};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Banner {
    /// The name, the model and the directory on one line, then where the session is saved.
    #[default]
    Plain,
    /// As Scramjet's header: the name and version, the main keys, then what was loaded.
    Header,
    /// A box of the model, the project and what was loaded, the name and version on its border.
    Card,
    /// Scramjet's logo, with the version, the model and the project beside it or under it.
    Logo,
}

impl Banner {
    /// The default and the one `/settings` recommends.
    pub(super) const RECOMMENDED: Banner = Self::Header;

    pub(super) const ALL: [Banner; 4] = [Self::Plain, Self::Header, Self::Card, Self::Logo];

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Header => "header",
            Self::Card => "card",
            Self::Logo => "logo",
        }
    }

    pub(super) fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|banner| banner.name() == name)
    }
}

/// What a banner tells of the session starting.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Opening {
    /// As `interactive::model_line` says it.
    pub(super) model: String,
    pub(super) root: PathBuf,
    /// The session's file; `None`: not saved (`--no-session`).
    pub(super) session: Option<PathBuf>,
    /// The context files, as Scramjet lists them: relative to the project when in it.
    pub(super) context: Vec<PathBuf>,
    /// The command sets, the packages bringing only providers and the skills, by name, with
    /// where each is.
    pub(super) sets: Vec<(String, PathBuf)>,
    pub(super) providers: Vec<(String, PathBuf)>,
    pub(super) skills: Vec<(String, PathBuf)>,
    /// Claude Code's commands that run, as `/<name>`, with where each is.
    pub(super) claude_commands: Vec<(String, PathBuf)>,
    /// The command sets' commands and Claude Code's.
    pub(super) commands: usize,
    pub(super) agents: usize,
}

pub(super) const NAME: &str = "scramjet";
pub(super) const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));

/// Scramjet's logo (`assets/scramjet-logo.png`) in quarter cells: its strokes are as tall as wide,
/// so each takes one quarter's row and two quarters' columns, its bevels a quarter cut from a
/// corner. Its red "RS", in a face of its own, is `MARK`'s letters.
const LOGO: [&str; 5] = [
    "                                        ▄",
    " ▄▄▄▄▄▄  ▄▄▄▄▄▖ ▗▄▄▄▖▗▄▄▄▄▄▖  ▄▄▄▄▄▄▄▖  ▄  ▄▄▄▄▄  █▄▄▄▄▖",
    "▝▙▄▄▄▄▖ ▐▌      █     ▄▄▄▄▄█ ▐▌  █   █  █ ▐▙▄▄▄▟▌ █",
    "▄▄▄▄▄▄▛ ▝▙▄▄▄▄▖ █    ▝▙▄▄▄▄▛ ▐▌  █   █  █ ▝▙▄▄▄▄▖ ▜▄▄▄▖",
    "                                    ▄▄▄▄▛",
];
const LOGO_COLUMNS: usize = 57;
/// The logo's "RS": its row, and its column, past the `t`'s foot.
const MARK: (usize, usize, &str) = (4, 55, "RS");
/// Between the logo and what is beside it.
const LOGO_GAP: usize = 3;
/// The columns left beside the logo below which what goes there goes under it.
const BESIDE: usize = 30;

/// The plain banner, as the session said it before the variants.
pub(super) fn plain(opening: &Opening) -> String {
    let saved = match &opening.session {
        Some(path) => format!("session {}", path.display()),
        None => "session not saved (--no-session)".to_owned(),
    };
    format!(
        "{NAME} · {} · {}\n{saved}",
        opening.model,
        opening.root.display()
    )
}

/// The rows of `banner`, but the plain one, at most `width` columns wide; all keys and what was
/// loaded if `full`; marked for the full screen's copy if `marked`.
pub(super) fn rows(
    banner: Banner,
    opening: &Opening,
    width: usize,
    full: bool,
    marked: bool,
) -> Vec<String> {
    let width = width.max(20);
    let marks = Marks(marked);
    let mut rows = match banner {
        Banner::Plain => vec![name_line()],
        Banner::Header => vec![name_line(), trail(marks)],
        Banner::Card => card(opening, width, full, marks),
        Banner::Logo => logo(opening, width, marks),
    };
    if opening.session.is_none() && banner != Banner::Card {
        rows.push(paint(style::WARNING, "Session not saved (--no-session)"));
    }
    if banner == Banner::Logo {
        rows.push(String::new());
    }
    match full {
        true => rows.extend(all_keys()),
        false => rows.extend(flow(
            &main_keys(),
            &paint(style::BANNER_ACTION, " · "),
            width,
        )),
    }
    if banner == Banner::Header || (full && banner == Banner::Logo) {
        rows.extend(sections(opening, width, full));
    }
    rows.iter().map(|row| fit(row, width)).collect()
}

/// `row` cut to `width` columns, which its copy marks take none of.
fn fit(row: &str, width: usize) -> String {
    let unmarked: String = row
        .chars()
        .filter(|c| ![FROM, UNTIL, RULE].contains(c))
        .collect();
    match columns(&unmarked) <= width {
        true => row.to_owned(),
        false => clip(row, width),
    }
}

/// Where a row's copy starts and ends, when marked.
#[derive(Clone, Copy)]
struct Marks(bool);

impl Marks {
    fn from(self) -> String {
        self.mark(FROM)
    }
    fn until(self) -> String {
        self.mark(UNTIL)
    }
    /// A row a copy leaves out.
    fn rule(self) -> String {
        self.mark(RULE)
    }
    fn mark(self, mark: char) -> String {
        match self.0 {
            true => mark.to_string(),
            false => String::new(),
        }
    }
}

fn paint(style: Style, text: &str) -> String {
    format!("{style}{text}{RESET}")
}

fn name_line() -> String {
    let name = paint(style::BANNER_NAME, NAME);
    format!("{name} {}", paint(style::BANNER_VERSION, VERSION))
}

/// The header's trail under its name and version, an arrow past them; a copy leaves it out.
fn trail(marks: Marks) -> String {
    let trail: String = (style::trail().iter())
        .map(|cell| format!("{cell}━"))
        .collect();
    let arrow = paint(style::BANNER_ARROW, "▶");
    format!("{}{trail}{RESET}{arrow}", marks.rule())
}

/// A key and what it does, as Scramjet's hints show them; `None` without a key.
fn hint(key: Option<String>, action: &str) -> Option<String> {
    let key = paint(style::BANNER_KEY, &key?);
    Some(format!("{key} {}", paint(style::BANNER_ACTION, action)))
}

fn main_keys() -> Vec<String> {
    let typed = |text: &str| Some(text.to_owned());
    [
        hint(keymap::key(B::Interrupt), "interrupt"),
        hint(keymap::keys(&[B::Clear, B::Exit]), "clear/exit"),
        hint(typed("/"), "commands"),
        hint(typed("!"), "bash"),
        hint(keymap::key(B::ToolsExpand), "more"),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The next model's key and the model list's, which takes the place of the previous model's:
/// Ctrl+Shift+P arrives only where the terminal reports keys, and Windows Terminal keeps it.
fn models() -> Option<String> {
    let keys: Vec<_> = [B::ModelCycleForward, B::ModelSelect]
        .into_iter()
        .filter_map(keymap::key)
        .collect();
    (!keys.is_empty()).then(|| keys.join("/"))
}

/// Scramjet's expanded list of keys, each on its row, and where to find the others.
fn all_keys() -> Vec<String> {
    let typed = |text: &str| Some(text.to_owned());
    let twice = keymap::key(B::Clear).map(|key| format!("{key} twice"));
    [
        hint(keymap::key(B::Interrupt), "to interrupt"),
        hint(keymap::key(B::Clear), "to clear"),
        hint(twice, "to exit"),
        hint(keymap::key(B::Exit), "to exit (empty)"),
        hint(keymap::key(B::Suspend), "to suspend"),
        hint(keymap::key(B::DeleteToLineEnd), "to delete to end"),
        hint(keymap::key(B::ThinkingCycle), "to cycle thinking level"),
        hint(models(), "to cycle or select models"),
        hint(keymap::key(B::ToolsExpand), "to expand tools"),
        hint(keymap::key(B::ThinkingToggle), "to show or hide thinking"),
        hint(keymap::key(B::External), "for external editor"),
        hint(typed("/"), "for commands"),
        hint(typed("!"), "to run bash"),
        hint(typed("!!"), "to run bash (no context)"),
        hint(keymap::key(B::FollowUp), "to queue follow-up"),
        hint(keymap::key(B::Dequeue), "to restore queued messages"),
        hint(keymap::key(B::PasteImage), "to paste image"),
        hint(typed("/hotkeys"), "for every key"),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// `parts` joined by `separator` into rows of at most `width` columns.
fn flow(parts: &[String], separator: &str, width: usize) -> Vec<String> {
    let mut rows = Vec::new();
    let mut row = String::new();
    for part in parts {
        if !row.is_empty() && columns(&row) + columns(separator) + columns(part) <= width {
            row = row + separator + part;
            continue;
        }
        if !row.is_empty() {
            rows.push(std::mem::take(&mut row));
        }
        row = part.clone();
    }
    if !row.is_empty() {
        rows.push(row);
    }
    rows
}

fn shown(path: &Path) -> String {
    scramjet::agent::shortened(&path.display().to_string())
}

/// A context file as Scramjet's list names it: relative to the project when in it.
fn context_name(path: &Path, root: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(relative) if !relative.as_os_str().is_empty() => relative.display().to_string(),
        _ => shown(path),
    }
}

/// How many command sets, commands, agents and skills were loaded.
fn counts(opening: &Opening) -> Vec<String> {
    [
        (opening.sets.len(), "command set"),
        (opening.commands, "command"),
        (opening.agents, "agent"),
        (opening.skills.len(), "skill"),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, what)| count(n, what))
    .collect()
}

/// As Scramjet's loaded resources: a heading over each list, its names on rows under it, or
/// each with where it is if `full`.
fn sections(opening: &Opening, width: usize, full: bool) -> Vec<String> {
    let context: Vec<_> = (opening.context.iter())
        .map(|path| (context_name(path, &opening.root), shown(path)))
        .collect();
    let named = |listed: &[(String, PathBuf)]| -> Vec<(String, String)> {
        let listed = listed
            .iter()
            .map(|(name, path)| (name.clone(), shown(path)));
        listed.collect()
    };
    let mut rows = Vec::new();
    for (heading, listed) in [
        ("Context", context),
        ("Command sets", named(&opening.sets)),
        ("Commands", named(&opening.claude_commands)),
        ("Providers", named(&opening.providers)),
        ("Skills", named(&opening.skills)),
    ] {
        if listed.is_empty() {
            continue;
        }
        rows.push(String::new());
        rows.push(paint(style::BANNER_HEADING, &format!("[{heading}]")));
        if full {
            let widest = listed.iter().map(|(name, _)| columns(name)).max();
            for (name, place) in &listed {
                let row = match heading {
                    "Context" => place.clone(),
                    _ => format!("{name:<w$}  {place}", w = widest.unwrap_or(0)),
                };
                rows.push(paint(style::BANNER_LIST, &format!("  {row}")));
            }
            continue;
        }
        let names: Vec<_> = listed.into_iter().map(|(name, _)| name).collect();
        let separator = ", ";
        for row in flow(&names, separator, width.saturating_sub(2)) {
            rows.push(paint(style::BANNER_LIST, &format!("  {row}")));
        }
    }
    rows
}

/// The card: what is loaded, in a box with the name and version on its top border; every
/// context file, set and skill on its row if `full`. A list too wide for the box goes on in
/// the rows under it.
fn card(opening: &Opening, width: usize, full: bool, marks: Marks) -> Vec<String> {
    let one = |value: String| vec![value];
    let mut fields: Vec<(&str, Vec<String>, &str, Style)> = vec![
        ("model", one(opening.model.clone()), "", style::NONE),
        ("project", one(shown(&opening.root)), "", style::NONE),
    ];
    let context: Vec<_> = (opening.context.iter())
        .map(|path| context_name(path, &opening.root))
        .collect();
    match full {
        true => {
            for (index, path) in opening.context.iter().enumerate() {
                let label = if index == 0 { "context" } else { "" };
                fields.push((label, one(shown(path)), "", style::BANNER_LIST));
            }
        }
        false if !context.is_empty() => fields.push(("context", context, ", ", style::NONE)),
        false => {}
    }
    let counts = counts(opening);
    if !counts.is_empty() {
        fields.push(("loaded", counts, " · ", style::NONE));
    }
    if full {
        let listed = (opening.sets.iter())
            .chain(&opening.claude_commands)
            .chain(&opening.providers)
            .chain(&opening.skills);
        let widest = listed.map(|(name, _)| columns(name)).max().unwrap_or(0);
        let lists = [
            ("sets", &opening.sets),
            ("commands", &opening.claude_commands),
            ("providers", &opening.providers),
            ("skills", &opening.skills),
        ];
        for (label, listed) in lists {
            for (index, (name, path)) in listed.iter().enumerate() {
                let label = if index == 0 { label } else { "" };
                let row = format!("{name:<widest$}  {}", shown(path));
                fields.push((label, one(row), "", style::BANNER_LIST));
            }
        }
    }
    if opening.session.is_none() {
        let not_saved = one("not saved (--no-session)".to_owned());
        fields.push(("session", not_saved, "", style::WARNING));
    }
    let labels = fields
        .iter()
        .map(|(label, ..)| label.len())
        .max()
        .unwrap_or(0);
    let title = format!(" {NAME} {VERSION} ");
    let content = (fields.iter())
        .map(|(_, parts, separator, _)| labels + 2 + columns(&parts.join(separator)))
        .max()
        .unwrap_or(0)
        .max(columns(&title) + 2);
    // The box's sides and the space inside each.
    let inner = content.min(width.saturating_sub(4));
    let room = inner.saturating_sub(labels + 2);
    let border = |text: &str| paint(style::BANNER_BORDER, text);
    let rule = marks.rule();
    let mut rows = vec![format!(
        "{rule}{}{}{}{}",
        border("╭─"),
        paint(style::BANNER_NAME, &format!(" {NAME}")),
        paint(style::BANNER_VERSION, &format!(" {VERSION} ")),
        border(&format!(
            "{}╮",
            "─".repeat((inner + 1).saturating_sub(columns(&title)))
        )),
    )];
    for (label, parts, separator, style) in &fields {
        for (index, value) in flow(parts, separator, room).iter().enumerate() {
            let label = if index == 0 { label } else { "" };
            let label = paint(style::BANNER_LABEL, &format!("{label:<labels$}  "));
            let value = clip(&paint(*style, value), room);
            let pad = " ".repeat(room.saturating_sub(columns(&value)));
            let (from, until) = (marks.from(), marks.until());
            let (left, right) = (border("│ "), border(" │"));
            rows.push(format!("{left}{from}{label}{value}{until}{pad}{right}"));
        }
    }
    rows.push(format!(
        "{rule}{}",
        border(&format!("╰{}╯", "─".repeat(inner + 2)))
    ));
    rows
}

/// Scramjet's logo, the version, the model and the project beside it, else under it, else the
/// name alone where the logo does not fit.
fn logo(opening: &Opening, width: usize, marks: Marks) -> Vec<String> {
    let said = vec![
        paint(style::BANNER_VERSION, VERSION),
        opening.model.clone(),
        paint(style::MUTED, &shown(&opening.root)),
    ];
    if width < LOGO_COLUMNS {
        let mut rows = vec![name_line()];
        rows.extend(said.into_iter().skip(1));
        return rows;
    }
    let art = |index: usize| {
        let row = LOGO[index];
        let (at, column, letters) = MARK;
        let painted = paint(style::BANNER_LOGO, row);
        match index == at {
            true => {
                let pad = " ".repeat(column - columns(row));
                let mark = paint(style::BANNER_MARK, letters);
                (format!("{painted}{pad}{mark}"), column + columns(letters))
            }
            false => (painted, columns(row)),
        }
    };
    let room = width.saturating_sub(LOGO_COLUMNS + LOGO_GAP);
    if room >= BESIDE {
        // Beside the letters' rows, the first by the dot of the `j`.
        let mut said = said.into_iter();
        return (0..LOGO.len())
            .map(|index| {
                let (row, wide) = art(index);
                let text = (index > 0).then(|| said.next()).flatten();
                let pad = " ".repeat(LOGO_COLUMNS + LOGO_GAP - wide);
                match text {
                    Some(text) => format!("{row}{pad}{}{}", marks.from(), clip(&text, room)),
                    None => format!("{}{row}", marks.rule()),
                }
            })
            .collect();
    }
    let mut rows: Vec<String> = (0..LOGO.len())
        .map(|index| format!("{}{}", marks.rule(), art(index).0))
        .collect();
    rows.extend(said);
    rows
}

#[cfg(test)]
mod tests;
