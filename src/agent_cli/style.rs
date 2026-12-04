//! How the agent's terminal output looks, decided in one place: each kind of text the renderers
//! show has its style here, named for what it shows, as text attributes plus the color of one of
//! the theme's tokens. The theme in use decides the escape sequences, and the base under them on
//! the full screen: its main background, if it has one, with its text color.

use super::theme::{Color, Mode, TERMINAL_COLORS, Theme, Token};
use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, RwLock};

pub const RESET: &str = "\x1b[0m";
/// The words a one-line change replaced, within a removed or added line, and where they end
/// (which must leave the line's own style on).
pub const DIFF_CHANGED: &str = "\x1b[7m";
pub const DIFF_CHANGED_END: &str = "\x1b[27m";

const BOLD: u8 = 1;
const FAINT: u8 = 2;
const ITALIC: u8 = 3;
const UNDERLINE: u8 = 4;
const REVERSE: u8 = 7;
const STRIKE: u8 = 9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style(u8);

struct Spec {
    attributes: &'static [u8],
    color: Option<Token>,
}

macro_rules! styles {
    ($($(#[$doc:meta])* $name:ident: [$($attribute:ident),*] $($token:ident)?;)*) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        enum Id { $($name),* }
        $($(#[$doc])* pub const $name: Style = Style(Id::$name as u8);)*
        const SPECS: &[Spec] = &[$(Spec {
            attributes: &[$($attribute),*],
            color: styles!(@token $($token)?),
        }),*];
    };
    (@token) => { None };
    (@token $token:ident) => { Some(Token::$token) };
}

styles! {
    /// The status line and the running command's output lines above it.
    STATUS: [] Muted;
    /// The status line's spinner, in the accent color, and while a request waits to be
    /// retried, in the warning color.
    SPINNER: [] Accent;
    SPINNER_RETRYING: [] Warning;
    /// A subagent's glyph while it runs, once it is done and when it failed, and the name of
    /// the agent or of several children's mode beside it.
    SUBAGENT_RUNNING: [] Warning;
    SUBAGENT_DONE: [] Success;
    SUBAGENT_FAILED: [] Error;
    SUBAGENT_NAME: [BOLD] ToolTitle;
    /// The footer under the prompt, and how full the context is there past 70%, then past 90%.
    FOOTER: [] Dim;
    FOOTER_NEARLY_FULL: [] Warning;
    FOOTER_FULL: [] Error;
    /// The figures a bottom other than Scramjet's keeps prominent: the output rate, and how
    /// full the context is up to 70%.
    FOOTER_FIGURE: [] Text;
    /// Secondary notes: `Took 1.2s`, `(cancelled)`, why a compaction ran, editor hints.
    MUTED: [] Muted;
    /// A tool's result preview.
    TOOL_OUTPUT: [] ToolOutput;
    /// A failed tool's result preview.
    TOOL_FAILED: [] Error;
    /// Streamed reasoning summaries.
    REASONING: [] ThinkingText;
    /// The line shown in place of hidden reasoning.
    THINKING_HIDDEN: [ITALIC] ThinkingText;
    /// In the looks other than the classic one (`design`): reasoning, and the margin's label
    /// beside it; in every look, the mark beside a sent prompt and its text, and the margin's
    /// label; the rails beside reasoning and a call's result, a done one's in the rails look, a
    /// failed one's and a running one's; in every look, a call's tool and how it went; the
    /// margin's label for it.
    THOUGHT: [ITALIC] ThinkingText;
    THOUGHT_LABEL: [] Dim;
    PROMPT_MARK: [] Accent;
    PROMPT_LABEL: [BOLD] Accent;
    PROMPT_TEXT: [BOLD] UserMessageText;
    /// A sent prompt's text in the outline look, on its band.
    PROMPT_PLAIN: [] UserMessageText;
    /// The margin's label beside a reply, and the rail beside it in the rails look.
    REPLY_LABEL: [BOLD];
    REPLY_RAIL: [] Text;
    RAIL: [] BorderMuted;
    RAIL_DONE: [] Success;
    RAIL_FAILED: [] Error;
    RAIL_RUNNING: [] Warning;
    TOOL_NAME: [BOLD] ToolTitle;
    /// The path in a file tool's heading, and a read's line range after it, as Scramjet's.
    TOOL_PATH: [] Accent;
    TOOL_RANGE: [] Warning;
    OUTCOME_RUNNING: [] Warning;
    OUTCOME_DONE: [] Success;
    OUTCOME_FAILED: [] Error;
    /// The border of a card around a call in the cards look once the call ended.
    CARD_BORDER: [] BorderMuted;
    LABEL_RUNNING: [BOLD] Warning;
    LABEL_DONE: [BOLD] Success;
    LABEL_FAILED: [BOLD] Error;
    /// The mono look's marks, which take no hue but a failure's: a prompt's mark and a notice's
    /// text, bold in the text's color; a call's glyph and a file tool's path, in the text's
    /// color; a failed call's glyph and rail, bold in the error color.
    MONO_MARK: [BOLD] Text;
    MONO_TEXT: [] Text;
    MONO_FAILED: [BOLD] Error;
    /// The banner a session starts with (`banner`): the name, its version, Scramjet's logo, a
    /// key and what it does, a heading over a list of what was loaded and the list, and the
    /// card's border and labels.
    BANNER_NAME: [BOLD] Accent;
    BANNER_VERSION: [] Dim;
    BANNER_LOGO: [] Accent;
    /// The `▶` at the end of the header's trail (`trail`).
    BANNER_ARROW: [] Accent;
    /// The logo's red "RS".
    BANNER_MARK: [BOLD, ITALIC] Error;
    BANNER_KEY: [] Dim;
    BANNER_ACTION: [] Muted;
    BANNER_HEADING: [] MdHeading;
    BANNER_LIST: [] Dim;
    BANNER_BORDER: [] BorderMuted;
    BANNER_LABEL: [] Dim;
    /// The rules above and below the prompt, as Scramjet's editor border: in the color of the
    /// thinking level, `max` taking `xhigh`'s, and while the prompt is a command (`!`), in the
    /// bash-mode color.
    PROMPT_OFF: [] ThinkingOff;
    PROMPT_MINIMAL: [] ThinkingMinimal;
    PROMPT_LOW: [] ThinkingLow;
    PROMPT_MEDIUM: [] ThinkingMedium;
    PROMPT_HIGH: [] ThinkingHigh;
    PROMPT_XHIGH: [] ThinkingXhigh;
    PROMPT_COMMAND: [] BashMode;
    /// A message of the harness's own, as Scramjet's boxes show one: its text (compaction and
    /// branch summaries, what a command or skill sent) and its bold label (`[compaction]`).
    SUMMARY: [] CustomMessageText;
    MESSAGE_LABEL: [BOLD] CustomMessageLabel;
    /// The frame the looks other than the classic one and panels draw around such a message.
    MESSAGE_RULE: [] BorderAccent;
    /// A section heading in an information block such as `/session`'s.
    INFO_HEADING: [BOLD];
    /// A day's bar in `/usage`.
    USAGE_BAR: [] Accent;
    /// A provider failure that is retried.
    WARNING: [] Warning;
    /// The error a turn stopped on, and a failed compaction's.
    ERROR: [] Error;
    /// What Scramjet notifies the user of about a command, such as a blocked report.
    NOTICE: [] Warning;
    /// The record of a next step chosen or offered after a command completed.
    NEXT_STEP: [] Muted;
    /// A command the user ran, in the bash-mode color: the rules around its block when run with
    /// `!`, then with `!!` (kept out of the conversation, dim as in Scramjet 1), and its
    /// `$ command` line, likewise.
    COMMAND_RULE: [] BashMode;
    COMMAND_EXCLUDED_RULE: [] Dim;
    COMMAND_LINE: [BOLD] BashMode;
    COMMAND_EXCLUDED_LINE: [BOLD] Dim;
    /// How a command the user ran ended, if not with exit code 0: failed, or cancelled.
    COMMAND_FAILED: [] Error;
    COMMAND_CANCELLED: [] Warning;

    DIFF_REMOVED: [] ToolDiffRemoved;
    DIFF_ADDED: [] ToolDiffAdded;
    DIFF_CONTEXT: [] ToolDiffContext;

    /// Markdown `**strong**` text, `*emphasis*`, both (`***`), and `~~struck~~` text.
    STRONG: [BOLD];
    EMPHASIS: [ITALIC];
    STRONG_EMPHASIS: [BOLD, ITALIC];
    STRUCK: [STRIKE];
    /// A markdown link's text, and its address after it when that differs.
    LINK: [UNDERLINE] MdLink;
    LINK_URL: [] MdLinkUrl;
    /// A markdown block quote's text, and the `│` border before it.
    QUOTE: [ITALIC] MdQuote;
    QUOTE_BORDER: [] MdQuoteBorder;
    /// A markdown horizontal rule, and a list item's bullet or number.
    HORIZONTAL_RULE: [] MdHr;
    LIST_BULLET: [] MdListBullet;
    /// Markdown code spans.
    CODE: [] MdCode;
    /// The lines of a fenced code block, and its fence lines.
    CODE_BLOCK: [] MdCodeBlock;
    CODE_FENCE: [] MdCodeBlockBorder;
    /// Highlighted code, as Scramjet's theme colors it: comments (and annotations, diff
    /// headers), keywords, function names, variables (and parameters, keys, attributes),
    /// strings, numbers (and literals such as `true`), and types (and built-ins). Diff lines
    /// take `DIFF_ADDED` and `DIFF_REMOVED`; other code is plain.
    SYNTAX_COMMENT: [] SyntaxComment;
    SYNTAX_KEYWORD: [] SyntaxKeyword;
    SYNTAX_FUNCTION: [] SyntaxFunction;
    SYNTAX_VARIABLE: [] SyntaxVariable;
    SYNTAX_STRING: [] SyntaxString;
    SYNTAX_NUMBER: [] SyntaxNumber;
    SYNTAX_TYPE: [] SyntaxType;
    /// Markdown headings: level 1, then the others.
    TITLE: [BOLD, UNDERLINE] MdHeading;
    HEADING: [BOLD] MdHeading;

    /// A selector's title, its selected row and the mark before that row.
    SELECTOR_TITLE: [BOLD];
    SELECTED: [BOLD];
    SELECTOR_MARK: [] Accent;
    /// A heading among a selector's rows, over the rows it groups.
    SELECTOR_HEADING: [BOLD] MdHeading;
    /// The tree lines before the rows of forked sessions in `/resume` and of `/tree`'s entries.
    SELECTOR_TREE: [] Dim;
    /// In `/tree`'s rows, as Scramjet's tree colors them: the mark on the current entry's path,
    /// who wrote a message, the error a turn stopped with, compactions, a branch summary's
    /// label, the entries that are not messages (tool calls, commands the user ran, model and
    /// thinking changes) or replies without text, and the labels the user gave entries, with
    /// when.
    TREE_PATH: [] Accent;
    TREE_USER: [] Accent;
    TREE_ASSISTANT: [] Success;
    TREE_ERROR: [] Error;
    TREE_COMPACTION: [] BorderAccent;
    TREE_SUMMARY: [] Warning;
    TREE_OTHER: [] Dim;
    TREE_LABEL: [] Warning;
    TREE_LABEL_TIME: [] Muted;
    /// What a selector's key asks to confirm with the row it would remove, and why it cannot,
    /// in the error color; what it did, in the accent color.
    SELECTOR_WARNING: [] Error;
    SELECTOR_DONE: [] Accent;
    /// Text selected with the mouse in the full screen, as Scramjet's retained view shows it.
    SELECTION: [REVERSE];
    /// The cursor block after the query typed in a selector, as Scramjet's input draws it.
    SEARCH_CURSOR: [REVERSE];
    /// The selected row of the completion list under the prompt.
    COMPLETION_SELECTED: [] Accent;
    /// A misspelled word in the prompt, under the underline the editor gives it.
    SPELLING: [] SpellcheckError;
    /// The mark after the current session or model in a selector.
    CURRENT: [] Success;
    /// In `/resume`, the current session's prompt or name, and other sessions' names, in the
    /// accent and warning colors.
    SESSION_CURRENT: [] Accent;
    SESSION_NAMED: [] Warning;
    /// A model `/scoped-models` has on, and one it has off.
    MODEL_ON: [] Success;
    MODEL_OFF: [] Dim;
    /// The rules above and below the list of a question the model asks, its title, and the
    /// rows of the selected option, in the border and accent colors.
    QUESTION_BORDER: [] Border;
    /// The rule under a list or another dialog, over the footer, as Scramjet's selectors' borders.
    DIALOG_RULE: [] Border;
    QUESTION_TITLE: [BOLD] Accent;
    QUESTION_SELECTED: [] Accent;
    /// No style.
    NONE: [];
}

impl Style {
    /// The escape sequence that starts the style in the theme in use; empty when it changes
    /// nothing.
    pub fn get(self) -> &'static str {
        let table = *TABLE
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        &table[self.0 as usize]
    }
}

/// Starts and ends a `mark`ed span; the start is followed by the style's id.
const MARK: char = '\u{1}';
const MARK_END: char = '\u{2}';

/// `text` to show in `style` in the theme in use when it is shown (`themed`), rather than in
/// the one in use now, for text kept to show again, such as `/hotkeys`' in the conversation.
pub fn mark(style: Style, text: &str) -> String {
    format!("{MARK}{}{text}{MARK_END}", char::from(style.0))
}

/// `text` with its `mark`ed spans in the theme in use, or plain without `color`.
pub fn themed(text: &str, color: bool) -> String {
    if !text.contains([MARK, MARK_END]) {
        return text.to_owned();
    }
    let mut shown = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(char) = chars.next() {
        match char {
            MARK => {
                let id = chars.next().and_then(|id| u8::try_from(id).ok());
                if let Some(id) = id.filter(|id| usize::from(*id) < SPECS.len())
                    && color
                {
                    shown += Style(id).get();
                }
            }
            MARK_END if color => shown += RESET,
            MARK_END => {}
            char => shown.push(char),
        }
    }
    shown
}

/// The escape sequence that starts the full screen's base in the theme in use: its background
/// and text colors when it colors the background, else empty, the terminal's own.
pub(super) fn base() -> &'static str {
    let table = *TABLE
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    &table[SPECS.len()]
}

/// A background across the full screen's rows: those a look puts blocks on (`design`), a
/// prompt's, and a call's while it runs, once done and when it failed; the selected row of
/// `/resume` and `/tree`, as Scramjet's selectors paint it; and the box of a message of the
/// harness's own, as Scramjet's. A row is on one when it holds its `mark`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Band {
    Prompt,
    Running,
    Done,
    Failed,
    Selected,
    Message,
}

const BANDS: [(Band, Token, char); 6] = [
    (Band::Prompt, Token::UserMessageBg, '\x11'),
    (Band::Running, Token::ToolPendingBg, '\x12'),
    (Band::Done, Token::ToolSuccessBg, '\x13'),
    (Band::Failed, Token::ToolErrorBg, '\x14'),
    (Band::Selected, Token::SelectedBg, '\x15'),
    (Band::Message, Token::CustomMessageBg, '\x16'),
];

impl Band {
    pub(super) fn mark(self) -> char {
        BANDS[self as usize].2
    }
    /// The band `mark` stands for.
    pub(super) fn marked(mark: char) -> Option<Self> {
        BANDS.iter().find(|band| band.2 == mark).map(|band| band.0)
    }
    /// As `base`, the escape sequence that starts the band in the theme in use: its background
    /// with the theme's text color, or the base where the theme has no such background.
    pub(super) fn get(self) -> &'static str {
        let table = *TABLE
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        &table[SPECS.len() + 1 + self as usize]
    }
    /// Whether the theme in use gives the band a background of its own.
    pub(super) fn painted(self) -> bool {
        self.get() != base()
    }
}

/// The cells of the header banner's trail, which underlines its name and version.
pub(super) const TRAIL: usize = super::banner::NAME.len() + 1 + super::banner::VERSION.len();

/// The escape sequences that start each of the trail's cells in the theme in use.
pub(super) fn trail() -> &'static [String] {
    let table = *TABLE
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let start = SPECS.len() + 1 + BANDS.len();
    &table[start..start + TRAIL]
}

/// The steps of a fade from the muted color, for the working animations.
pub(super) const FADE: usize = 6;

/// The escape sequence of `step` of `FADE` from the muted color to the accent, or with `text`
/// to the text's color, in the theme in use.
pub(super) fn fade(text: bool, step: usize) -> &'static str {
    let table = *TABLE
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let start = SPECS.len() + 1 + BANDS.len() + TRAIL + FADE * usize::from(text);
    &table[start + step.min(FADE - 1)]
}

/// How far tide's background tint goes from the background toward its color, at its fullest.
const TINT: f64 = 0.28;

/// The background escape sequence of `step` of `FADE` from the background toward the accent, or
/// with `warning` the warning color, in the theme in use; empty for step 0, and for every step
/// where the background or that color is not exact.
pub(super) fn tint(warning: bool, step: usize) -> &'static str {
    let table = *TABLE
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let start = SPECS.len() + 1 + BANDS.len() + TRAIL + 2 * FADE + FADE * usize::from(warning);
    &table[start + step.min(FADE - 1)]
}

fn tint_table(theme: &Theme, mode: Mode) -> Vec<String> {
    let exact = |color| match color {
        Color::Rgb(r, g, b) => Some((r, g, b)),
        _ => None,
    };
    let from = exact(theme.background());
    [Token::Accent, Token::Warning]
        .into_iter()
        .flat_map(|to| (0..FADE).map(move |step| (exact(theme.color(to)), step)))
        .map(|(to, step)| match (from, to) {
            (Some(from), Some(to)) if step > 0 => {
                let along = TINT * step as f64 / (FADE - 1) as f64;
                let (r, g, b) = super::palette::mix(from, to, along);
                match Color::Rgb(r, g, b).background(mode) {
                    Some(parameter) => format!("\x1b[{parameter}m"),
                    None => String::new(),
                }
            }
            _ => String::new(),
        })
        .collect()
}

/// The fades from the muted color to the accent, then to the text's color: blended in OKLab
/// where both are exact, else the muted color's half way and the other's after it.
fn fade_table(theme: &Theme, mode: Mode, sequence: impl Fn(&Spec) -> String) -> Vec<String> {
    let exact = |token| match theme.color(token) {
        Color::Rgb(r, g, b) => Some((r, g, b)),
        _ => None,
    };
    let of = |token| {
        sequence(&Spec {
            attributes: &[],
            color: Some(token),
        })
    };
    [Token::Accent, Token::Text]
        .into_iter()
        .flat_map(|to| (0..FADE).map(move |step| (to, step as f64 / (FADE - 1) as f64)))
        .map(|(to, along)| match (exact(Token::Muted), exact(to)) {
            (Some(from), Some(to)) => {
                let (r, g, b) = super::palette::mix(from, to, along);
                match Color::Rgb(r, g, b).foreground(mode) {
                    Some(parameter) => format!("\x1b[{parameter}m"),
                    None => String::new(),
                }
            }
            _ if along < 0.5 => of(Token::Muted),
            _ => of(to),
        })
        .collect()
}

/// The trail's colors: from the background through the headings' color to the accent, blended
/// in OKLab; from the headings' color without an exact background; all in the headings' color
/// where the theme's are not exact, such as the terminal's palette.
fn trail_table(theme: &Theme, mode: Mode) -> Vec<String> {
    let exact = |color| match color {
        Color::Rgb(r, g, b) => Some((r, g, b)),
        _ => None,
    };
    let foreground = |color: Color| match color.foreground(mode) {
        Some(parameter) => format!("\x1b[{parameter}m"),
        None => String::new(),
    };
    let heading = theme.color(Token::MdHeading);
    let (Some(through), Some(to)) = (exact(heading), exact(theme.color(Token::Accent))) else {
        return vec![foreground(heading); TRAIL];
    };
    let from = exact(theme.background()).unwrap_or(through);
    (0..TRAIL)
        .map(|cell| {
            let along = 2.0 * cell as f64 / (TRAIL - 1) as f64;
            let (r, g, b) = match along <= 1.0 {
                true => super::palette::mix(from, through, along),
                false => super::palette::mix(through, to, along - 1.0),
            };
            foreground(Color::Rgb(r, g, b))
        })
        .collect()
}

/// `row` on `base`, which each reset in it starts again.
pub(super) fn painted(row: &str, base: &str) -> String {
    match base.is_empty() {
        true => row.to_owned(),
        false => base.to_owned() + &row.replace(RESET, &(RESET.to_owned() + base)),
    }
}

impl fmt::Display for Style {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.get())
    }
}

/// The styles' escape sequences in a theme, then its base's, its bands', its trail's, the
/// fades' and the tints'.
fn table(theme: &Theme, mode: Mode) -> Vec<String> {
    let sequence = |spec: &Spec| {
        let mut attributes = spec.attributes.to_vec();
        let color = match spec.color.map(|token| theme.color(token)) {
            Some(Color::Faint) => {
                attributes.push(FAINT);
                None
            }
            color => color.and_then(|color| color.foreground(mode)),
        };
        attributes.sort();
        let attributes = attributes.iter().map(u8::to_string);
        let parameters: Vec<String> = attributes.chain(color).collect();
        match parameters.is_empty() {
            true => String::new(),
            false => format!("\x1b[{}m", parameters.join(";")),
        }
    };
    let on = |background: Color| {
        background.background(mode).map(|background| {
            let text = theme.color(Token::Text).foreground(mode);
            let parameters: Vec<String> = text.into_iter().chain([background]).collect();
            format!("\x1b[{}m", parameters.join(";"))
        })
    };
    let base = on(theme.background()).unwrap_or_default();
    let bands = BANDS.map(|(_, token, _)| on(theme.color(token)).unwrap_or_else(|| base.clone()));
    let mut table: Vec<String> = SPECS.iter().map(sequence).collect();
    table.push(base);
    table.extend(bands);
    table.extend(trail_table(theme, mode));
    table.extend(fade_table(theme, mode, sequence));
    table.extend(tint_table(theme, mode));
    table
}

static TABLE: LazyLock<RwLock<&'static [String]>> = LazyLock::new(|| {
    let theme = Theme::built_in(TERMINAL_COLORS).expect("built in");
    RwLock::new(table(&theme, Mode::TrueColor).leak())
});
static GENERATION: AtomicUsize = AtomicUsize::new(0);

/// Shows everything from now on in `theme`'s colors.
pub(super) fn set(theme: &Theme) {
    let table = table(theme, Mode::detect());
    let mut current = TABLE
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if **current == table[..] {
        return;
    }
    // A few hundred bytes for each theme chosen, which strings already shown may still borrow.
    *current = table.leak();
    GENERATION.fetch_add(1, Ordering::SeqCst);
}

/// A number that changes with each theme set, for what keeps text rendered in one.
pub(super) fn generation() -> usize {
    GENERATION.load(Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_terminal_colors_are_the_16_colors_shown_before_themes() {
        let theme = Theme::built_in(TERMINAL_COLORS).unwrap();
        let table = table(&theme, Mode::TrueColor);
        let shown = |style: Style| table[style.0 as usize].as_str();
        assert_eq!(shown(STATUS), "\x1b[2m");
        assert_eq!(shown(SPINNER), "\x1b[36m");
        assert_eq!(shown(SUBAGENT_NAME), "\x1b[1m");
        assert_eq!(shown(THINKING_HIDDEN), "\x1b[2;3m");
        assert_eq!(shown(QUOTE), "\x1b[2;3m");
        assert_eq!(shown(TITLE), "\x1b[1;4;33m");
        assert_eq!(shown(LINK), "\x1b[4;34m");
        assert_eq!(shown(COMMAND_LINE), "\x1b[1;32m");
        assert_eq!(shown(SYNTAX_VARIABLE), "\x1b[35m");
        assert_eq!(shown(STRONG_EMPHASIS), "\x1b[1;3m");
        assert_eq!(shown(SELECTION), "\x1b[7m");
        assert_eq!(shown(NONE), "");
        assert_eq!(STATUS.get(), "\x1b[2m");
    }

    #[test]
    fn marked_text_is_painted_when_shown() {
        let text = format!("{} of {}", mark(TITLE, "Keys"), mark(MUTED, "these"));
        let painted_now = format!("{TITLE}Keys{RESET} of {MUTED}these{RESET}");
        assert_eq!(themed(&text, true), painted_now);
        assert_eq!(themed(&text, false), "Keys of these");
        assert_eq!(themed("plain", true), "plain");
    }

    #[test]
    fn an_exact_theme_sends_24_bit_colors_or_the_nearest_of_256() {
        let theme = Theme::built_in("scramjet-dark").unwrap();
        let exact = table(&theme, Mode::TrueColor);
        let indexed = table(&theme, Mode::Indexed);
        let shown = |table: &[String], style: Style| table[style.0 as usize].clone();
        assert_eq!(shown(&exact, SPINNER), "\x1b[38;2;56;225;255m");
        assert_eq!(shown(&indexed, SPINNER), "\x1b[38;5;81m");
        assert_eq!(shown(&exact, TITLE), "\x1b[1;4;38;2;255;158;90m");
        assert_eq!(shown(&exact, SUBAGENT_NAME), "\x1b[1;38;2;204;204;204m");
        assert_eq!(shown(&exact, CODE_BLOCK), "\x1b[38;2;204;204;204m");
    }

    #[test]
    fn the_trail_runs_from_the_background_through_the_headings_color_to_the_accent() {
        let trail = |name| {
            let theme = Theme::built_in(name).unwrap();
            let table = table(&theme, Mode::TrueColor);
            let start = SPECS.len() + 1 + BANDS.len();
            let trail = table[start..start + TRAIL].to_vec();
            (theme, trail)
        };
        let (theme, cells) = trail("scramjet-dark");
        assert_eq!(cells.len(), TRAIL);
        // scramjet-dark: from #0c0c0c to #ff9e5a, then to #38e1ff.
        let exact = |color: Color| format!("\x1b[{}m", color.foreground(Mode::TrueColor).unwrap());
        assert_eq!(cells[0], exact(theme.background()));
        assert_eq!(cells[TRAIL - 1], exact(theme.color(Token::Accent)));
        assert!(cells.windows(2).all(|pair| pair[0] != pair[1]), "{cells:?}");
        // The terminal's palette: the headings' color in every cell.
        let (_, cells) = trail(TERMINAL_COLORS);
        assert!(
            cells
                .iter()
                .all(|cell| *cell == cells[0] && !cell.is_empty()),
            "{cells:?}"
        );
    }

    #[test]
    fn the_tide_tints_the_background_toward_the_accent_or_the_warning_only_with_exact_colors() {
        let tints = |name| {
            let theme = Theme::built_in(name).unwrap();
            let start = SPECS.len() + 1 + BANDS.len() + TRAIL + 2 * FADE;
            table(&theme, Mode::TrueColor)[start..].to_vec()
        };
        let tints_dark = tints("scramjet-dark");
        assert_eq!(tints_dark.len(), 2 * FADE);
        let (accent, warning) = tints_dark.split_at(FADE);
        for steps in [accent, warning] {
            assert!(steps[0].is_empty());
            assert!(steps[1..].iter().all(|step| step.starts_with("\x1b[48;2;")));
            assert!(steps.windows(2).all(|pair| pair[0] != pair[1]), "{steps:?}");
        }
        assert_ne!(accent[FADE - 1], warning[FADE - 1]);
        assert!(tints(TERMINAL_COLORS).iter().all(String::is_empty));
    }

    #[test]
    fn a_theme_with_a_background_paints_it_under_its_text_color() {
        let base = |text: &str, mode| {
            let theme = include_str!("themes/scramjet-dark.json")
                .replace(r#""text": "fg","#, &format!(r#""text": {text},"#))
                .replace(r#""background": "bg""#, r##""background": "#10141c""##);
            let theme = Theme::parse(&theme).unwrap();
            table(&theme, mode).swap_remove(SPECS.len())
        };
        assert_eq!(
            base(r##""#e0e4ec""##, Mode::TrueColor),
            "\x1b[38;2;224;228;236;48;2;16;20;28m"
        );
        assert_eq!(base(r#""""#, Mode::TrueColor), "\x1b[48;2;16;20;28m");
        assert_eq!(base("15", Mode::Indexed), "\x1b[97;48;5;16m");
        let built_in = |name| table(&Theme::built_in(name).unwrap(), Mode::TrueColor);
        assert_eq!(built_in(TERMINAL_COLORS)[SPECS.len()], "");
        assert_eq!(
            built_in("scramjet-dark")[SPECS.len()],
            "\x1b[38;2;204;204;204;48;2;12;12;12m"
        );
        assert_eq!(
            built_in("pi-light")[SPECS.len()],
            "\x1b[38;2;30;30;30;48;2;247;247;247m"
        );
        // A selected row on the theme's selectedBg, or on the base where it has none.
        let selected = |name| {
            let theme = Theme::built_in(name).unwrap();
            table(&theme, Mode::TrueColor).swap_remove(SPECS.len() + 1 + Band::Selected as usize)
        };
        assert_eq!(
            selected("scramjet-dark"),
            "\x1b[38;2;204;204;204;48;2;31;39;54m"
        );
        assert_eq!(selected("pi-light"), "\x1b[38;2;30;30;30;48;2;212;212;224m");
        assert_eq!(selected(TERMINAL_COLORS), "");

        let row = "plain \x1b[1mbold\x1b[0m end\x1b[0m";
        assert_eq!(painted(row, ""), row);
        assert_eq!(
            painted(row, "\x1b[44m"),
            "\x1b[44mplain \x1b[1mbold\x1b[0m\x1b[44m end\x1b[0m\x1b[44m"
        );
    }
}
