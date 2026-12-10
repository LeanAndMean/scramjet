//! Themes, in Scramjet's format: a palette of named colors (`vars`) and the color of each of
//! its 52 tokens (`colors`), a palette color's name, an exact `#rrggbb`, a 256-color index or
//! `""` for the terminal's own. Exact colors are sent as 24-bit colors where the terminal shows
//! them, else as the nearest of its 256, as Scramjet sends them. Beyond Scramjet's format, a
//! theme may color the main `background` among its `colors`.

use scramjet::agent::{Problem, config_directory};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

macro_rules! tokens {
    ($($token:ident = $key:literal),* $(,)?) => {
        /// What a theme colors, by Scramjet's names.
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub(super) enum Token { $($token),* }

        pub(super) const KEYS: &[&str] = &[$($key),*];
        pub(super) const TOKENS: &[Token] = &[$(Token::$token),*];
    };
}

tokens! {
    Accent = "accent",
    Border = "border",
    BorderAccent = "borderAccent",
    BorderMuted = "borderMuted",
    Success = "success",
    Error = "error",
    Warning = "warning",
    Muted = "muted",
    Dim = "dim",
    Text = "text",
    ThinkingText = "thinkingText",
    SelectedBg = "selectedBg",
    UserMessageBg = "userMessageBg",
    UserMessageText = "userMessageText",
    CustomMessageBg = "customMessageBg",
    CustomMessageText = "customMessageText",
    CustomMessageLabel = "customMessageLabel",
    ToolPendingBg = "toolPendingBg",
    ToolSuccessBg = "toolSuccessBg",
    ToolErrorBg = "toolErrorBg",
    ToolTitle = "toolTitle",
    ToolOutput = "toolOutput",
    MdHeading = "mdHeading",
    MdLink = "mdLink",
    MdLinkUrl = "mdLinkUrl",
    MdCode = "mdCode",
    MdCodeBlock = "mdCodeBlock",
    MdCodeBlockBorder = "mdCodeBlockBorder",
    MdQuote = "mdQuote",
    MdQuoteBorder = "mdQuoteBorder",
    MdHr = "mdHr",
    MdListBullet = "mdListBullet",
    ToolDiffAdded = "toolDiffAdded",
    ToolDiffRemoved = "toolDiffRemoved",
    ToolDiffContext = "toolDiffContext",
    SyntaxComment = "syntaxComment",
    SyntaxKeyword = "syntaxKeyword",
    SyntaxFunction = "syntaxFunction",
    SyntaxVariable = "syntaxVariable",
    SyntaxString = "syntaxString",
    SyntaxNumber = "syntaxNumber",
    SyntaxType = "syntaxType",
    SyntaxOperator = "syntaxOperator",
    SyntaxPunctuation = "syntaxPunctuation",
    ThinkingOff = "thinkingOff",
    ThinkingMinimal = "thinkingMinimal",
    ThinkingLow = "thinkingLow",
    ThinkingMedium = "thinkingMedium",
    ThinkingHigh = "thinkingHigh",
    ThinkingXhigh = "thinkingXhigh",
    BashMode = "bashMode",
    SpellcheckError = "spellcheckError",
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Color {
    /// The terminal's own (`""`).
    Default,
    /// The terminal's own text, faint: how the built-in terminal colors show secondary text,
    /// which Scramjet's format cannot say.
    Faint,
    /// One of the terminal's 256 colors; the first 16 are its palette, which it may have changed.
    Index(u8),
    Rgb(u8, u8, u8),
}

/// How the terminal is sent exact colors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Mode {
    TrueColor,
    Indexed,
}

impl Mode {
    /// As Scramjet decides it: 24-bit colors unless the terminal is known not to show them.
    pub(super) fn detect() -> Self {
        let var = |name| std::env::var(name).unwrap_or_default();
        let (colorterm, term) = (var("COLORTERM"), var("TERM"));
        if colorterm == "truecolor" || colorterm == "24bit" || !var("WT_SESSION").is_empty() {
            return Self::TrueColor;
        }
        let limited = matches!(term.as_str(), "" | "dumb" | "linux")
            || var("TERM_PROGRAM") == "Apple_Terminal"
            || term == "screen"
            || term.starts_with("screen-")
            || term.starts_with("screen.");
        if limited {
            Self::Indexed
        } else {
            Self::TrueColor
        }
    }
}

impl Color {
    /// The SGR parameter that sets it as the text's color; none for the terminal's own, as the
    /// styles are applied after a reset.
    pub(super) fn foreground(self, mode: Mode) -> Option<String> {
        match self {
            Self::Default => None,
            Self::Faint => Some("2".into()),
            // The first 16 by their own codes, as before themes, which every terminal knows.
            Self::Index(index @ 0..8) => Some(format!("{}", 30 + index)),
            Self::Index(index @ 8..16) => Some(format!("{}", 90 + index - 8)),
            Self::Index(index) => Some(format!("38;5;{index}")),
            Self::Rgb(r, g, b) if mode == Mode::TrueColor => Some(format!("38;2;{r};{g};{b}")),
            Self::Rgb(r, g, b) => Some(format!("38;5;{}", nearest_index(r, g, b))),
        }
    }

    /// The SGR parameter that sets it as the background; none for the terminal's own.
    pub(super) fn background(self, mode: Mode) -> Option<String> {
        match self {
            Self::Default | Self::Faint => None,
            Self::Index(index @ 0..8) => Some(format!("{}", 40 + index)),
            Self::Index(index @ 8..16) => Some(format!("{}", 100 + index - 8)),
            Self::Index(index) => Some(format!("48;5;{index}")),
            Self::Rgb(r, g, b) if mode == Mode::TrueColor => Some(format!("48;2;{r};{g};{b}")),
            Self::Rgb(r, g, b) => Some(format!("48;5;{}", nearest_index(r, g, b))),
        }
    }
}

/// The 256-color index nearest `r`, `g`, `b`, as Scramjet picks it: in the 6×6×6 cube, or on the
/// gray ramp for a color without a noticeable hue.
fn nearest_index(r: u8, g: u8, b: u8) -> u8 {
    const CUBE: [i32; 6] = [0, 95, 135, 175, 215, 255];
    let nearest = |values: &mut dyn Iterator<Item = i32>, value: i32| {
        let mut best = (0, i32::MAX);
        for (index, candidate) in values.enumerate() {
            if (value - candidate).abs() < best.1 {
                best = (index, (value - candidate).abs());
            }
        }
        best.0
    };
    let distance = |(r1, g1, b1): (i32, i32, i32), (r2, g2, b2): (i32, i32, i32)| {
        let (dr, dg, db) = ((r1 - r2) as f64, (g1 - g2) as f64, (b1 - b2) as f64);
        dr * dr * 0.299 + dg * dg * 0.587 + db * db * 0.114
    };
    let color = (r as i32, g as i32, b as i32);
    let (ri, gi, bi) = (
        nearest(&mut CUBE.into_iter(), color.0),
        nearest(&mut CUBE.into_iter(), color.1),
        nearest(&mut CUBE.into_iter(), color.2),
    );
    let cube = (CUBE[ri], CUBE[gi], CUBE[bi]);
    let gray = (0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64).round() as i32;
    let step = nearest(&mut (0..24).map(|step| 8 + step * 10), gray);
    let level = 8 + step as i32 * 10;
    let spread = color.0.max(color.1).max(color.2) - color.0.min(color.1).min(color.2);
    if spread < 10 && distance(color, (level, level, level)) < distance(color, cube) {
        return 232 + step as u8;
    }
    16 + 36 * ri as u8 + 6 * gi as u8 + bi as u8
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Theme {
    colors: Vec<Color>,
    background: Color,
}

/// A theme to choose from: a built-in one, or one read from `file`.
#[derive(Debug)]
pub(super) struct Listed {
    pub(super) name: String,
    pub(super) file: Option<PathBuf>,
    pub(super) theme: Theme,
}

/// The themes to choose from, and what was wrong with the files skipped.
#[derive(Debug)]
pub(super) struct Themes {
    pub(super) listed: Vec<Listed>,
    problems: Vec<Problem>,
}

/// The command line's themes: `--theme`'s files and directories, and `--no-themes`.
#[derive(Clone, Debug, Default)]
pub(super) struct ThemeOptions {
    pub(super) paths: Vec<PathBuf>,
    pub(super) no_themes: bool,
}

/// Where themes are looked for, which says how a path that holds none is told.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    Directory,
    /// In the settings' `themes`.
    Listed,
    /// Given with `--theme`.
    Given,
}

impl Themes {
    /// The built-in themes, then, as Scramjet finds its own, the files in the `themes`
    /// directory of the user's (`config_directory`) and in the project's `.scramjet/themes`, the
    /// settings' `listed` files and directories, and those `options` give; with `--no-themes`,
    /// only those it gives.
    pub(super) fn discover(root: &Path, listed: &[PathBuf], options: &ThemeOptions) -> Self {
        let mut places = Vec::new();
        if !options.no_themes {
            let user = config_directory().map(|directory| directory.join("themes"));
            places.extend(user.map(|directory| (directory, Place::Directory)));
            places.push((
                scramjet::os::join(root, ".scramjet/themes"),
                Place::Directory,
            ));
            places.extend(listed.iter().map(|path| (path.clone(), Place::Listed)));
        }
        places.extend((options.paths.iter()).map(|path| (path.clone(), Place::Given)));
        Self::load(&places)
    }

    /// The built-in themes, then those in the `.json` files of `places`; of two with one name,
    /// the first is kept.
    fn load(places: &[(PathBuf, Place)]) -> Self {
        let built_in = BUILT_IN.map(|name| Listed {
            name: name.to_owned(),
            file: None,
            theme: Theme::built_in(name).expect("built in"),
        });
        let mut themes = Self {
            listed: built_in.into(),
            problems: Vec::new(),
        };
        let mut loaded = std::collections::HashSet::new();
        for (path, place) in places {
            let files = if *place == Place::Directory || path.is_dir() {
                match themes.files(path) {
                    Some(files) => files,
                    None => continue,
                }
            } else if is_json(path) {
                vec![path.clone()]
            } else {
                let wrong = match path.exists() {
                    true => "is not a json file",
                    false => "does not exist",
                };
                let shown = path.display();
                themes.problems.push(match place {
                    Place::Given => {
                        Problem::new(format!("theme path given with --theme {wrong}: {shown}"))
                    }
                    _ => Problem::in_settings(format!("theme path {wrong}: {shown}")),
                });
                continue;
            };
            for file in files {
                // The same file reached again, through a link or another directory, is no collision.
                if loaded.insert(file.canonicalize().unwrap_or_else(|_| file.clone())) {
                    themes.add(&file);
                }
            }
        }
        themes
    }

    /// The `.json` files in `directory`, in order; none when it does not exist.
    fn files(&mut self, directory: &Path) -> Option<Vec<PathBuf>> {
        let entries = match std::fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
            Err(error) => {
                self.problems.push(Problem::new(format!(
                    "{}: failed to read theme directory ({error})",
                    directory.display()
                )));
                return None;
            }
        };
        let mut files: Vec<PathBuf> = (entries.filter_map(Result::ok))
            .map(|entry| entry.path())
            .filter(|path| is_json(path))
            .collect();
        files.sort();
        Some(files)
    }

    fn add(&mut self, file: &Path) {
        let skipping = |error: String| {
            Problem::in_file(format!("skipping theme {}: {error}", file.display()), file)
        };
        let read = std::fs::read_to_string(file).map_err(|error| error.to_string());
        let (name, theme) = match read.and_then(|text| Theme::parse_named(&text)) {
            Ok(parsed) => parsed,
            Err(error) => return self.problems.push(skipping(error)),
        };
        let stem = || {
            file.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        };
        let name = name.unwrap_or_else(stem);
        match self.listed.iter().find(|known| known.name == name) {
            // The same theme again, as a package's copy of a built-in one, is no collision.
            Some(known) if known.theme == theme => {}
            Some(known) => {
                let from = match &known.file {
                    Some(path) => format!("loaded from {}", path.display()),
                    None => "a built-in theme's".to_owned(),
                };
                self.problems
                    .push(skipping(format!("name {name} is already {from}")));
            }
            None => self.listed.push(Listed {
                name,
                file: Some(file.to_path_buf()),
                theme,
            }),
        }
    }

    pub(super) fn get(&self, name: &str) -> Option<&Listed> {
        self.listed.iter().find(|listed| listed.name == name)
    }

    /// The theme `name`, else the terminal colors.
    pub(super) fn theme(&self, name: &str) -> Theme {
        self.get(name)
            .map_or_else(terminal_colors, |listed| listed.theme.clone())
    }

    /// What is wrong with the themes when the setting names `chosen`.
    pub(super) fn problems(&self, chosen: &str) -> Vec<Problem> {
        let missing = self.get(chosen).is_none().then(|| {
            Problem::in_settings(format!(
                "settings: theme {chosen} is not one of the themes found; using {TERMINAL_COLORS}"
            ))
        });
        missing.into_iter().chain(self.problems.clone()).collect()
    }
}

/// The names of the themes in `directory`'s files that read as themes.
pub(super) fn names_in(directory: &Path) -> Vec<String> {
    let mut themes = Themes {
        listed: Vec::new(),
        problems: Vec::new(),
    };
    let files = themes.files(directory).unwrap_or_default();
    (files.iter())
        .filter_map(|file| {
            let text = std::fs::read_to_string(file).ok()?;
            let (name, _) = Theme::parse_named(&text).ok()?;
            let stem = || {
                file.file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into()
            };
            Some(name.unwrap_or_else(stem))
        })
        .collect()
}

fn is_json(path: &Path) -> bool {
    path.extension() == Some("json".as_ref()) && path.is_file()
}

pub(super) const TERMINAL_COLORS: &str = "terminal-colors";
/// The key of the main background among a theme's colors, which Scramjet's format lacks.
const BACKGROUND: &str = "background";

/// The built-in themes' names, in the order `/settings` lists them.
pub(super) const BUILT_IN: [&str; 4] = [
    TERMINAL_COLORS,
    "scramjet-dark",
    "scramjet-light",
    "pi-light",
];

/// The theme shown when the settings name none, as Scramjet's `resolveThemeName` picks it:
/// `scramjet-light` on a light background, `scramjet-dark` on a dark or unknown one.
pub(super) fn following(background: Option<(u8, u8, u8)>) -> &'static str {
    match background.map(super::palette::luminance) {
        Some(luminance) if luminance >= 0.2 => "scramjet-light",
        _ => "scramjet-dark",
    }
}

impl Theme {
    pub(super) fn color(&self, token: Token) -> Color {
        self.colors[token as usize]
    }

    /// The main background, under everything; the terminal's own unless the theme colors it.
    pub(super) fn background(&self) -> Color {
        self.background
    }

    /// A theme of exact colors: each token's, in `TOKENS`' order, on the main `background`, or
    /// on the terminal's own without one.
    pub(super) fn exact(colors: &[(u8, u8, u8)], background: Option<(u8, u8, u8)>) -> Self {
        let exact = |(r, g, b)| Color::Rgb(r, g, b);
        Self {
            colors: colors.iter().copied().map(exact).collect(),
            background: background.map_or(Color::Default, exact),
        }
    }

    /// The theme with each color `shown` gives an exact color for in that color, its other
    /// colors as they are.
    pub(super) fn exactly(&self, shown: impl Fn(Color) -> Option<(u8, u8, u8)>) -> Self {
        let exact = |color| shown(color).map_or(color, |(r, g, b)| Color::Rgb(r, g, b));
        Self {
            colors: self.colors.iter().copied().map(exact).collect(),
            background: exact(self.background),
        }
    }

    /// The built-in theme `name`.
    pub(super) fn built_in(name: &str) -> Option<Self> {
        let text = match name {
            TERMINAL_COLORS => return Some(terminal_colors()),
            "scramjet-dark" => include_str!("themes/scramjet-dark.json"),
            "scramjet-light" => include_str!("themes/scramjet-light.json"),
            "pi-light" => include_str!("themes/pi-light.json"),
            _ => return None,
        };
        Some(Self::parse(text).expect("the built-in themes parse"))
    }

    /// A theme in Scramjet's format, which names all its tokens' colors.
    pub(super) fn parse(text: &str) -> Result<Self, String> {
        Self::parse_named(text).map(|(_, theme)| theme)
    }

    /// A theme in Scramjet's format, and its `name` when it has one.
    fn parse_named(text: &str) -> Result<(Option<String>, Self), String> {
        let json: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let name = match json.get("name") {
            None => None,
            Some(Value::String(name)) if !name.trim().is_empty() => Some(name.clone()),
            Some(_) => return Err("name must be a theme's name".into()),
        };
        let empty = Map::new();
        let vars = match json.get("vars") {
            None => &empty,
            Some(Value::Object(vars)) => vars,
            Some(_) => return Err("vars must be an object".into()),
        };
        let Some(Value::Object(colors)) = json.get("colors") else {
            return Err("it has no colors".into());
        };
        let missing: Vec<&str> = (KEYS.iter())
            .filter(|key| !colors.contains_key(**key))
            .copied()
            .collect();
        if !missing.is_empty() {
            return Err(format!("colors lacks {}", missing.join(", ")));
        }
        let color = |key: &str| {
            resolve(&colors[key], vars, &mut Vec::new()).map_err(|e| format!("{key}: {e}"))
        };
        let background = match colors.contains_key(BACKGROUND) {
            true => color(BACKGROUND)?,
            false => Color::Default,
        };
        let colors = KEYS
            .iter()
            .map(|key| color(key))
            .collect::<Result<_, _>>()?;
        Ok((name, Self { colors, background }))
    }
}

/// The text of a theme file in Scramjet's format, named `name`, of exact colors: `vars` names
/// some, and each token (in `TOKENS`' order) and the main `background`, if the theme sets one,
/// take the first of those that is theirs by its name, or else their own; `extra` is one more
/// key at the top, which Scramjet's loader passes over.
pub(super) fn file_text(
    name: &str,
    vars: &[(String, (u8, u8, u8))],
    colors: &[(u8, u8, u8)],
    background: Option<(u8, u8, u8)>,
    extra: Option<(&str, &Value)>,
) -> String {
    let hex = |(r, g, b): (u8, u8, u8)| format!("#{r:02x}{g:02x}{b:02x}");
    let quoted = |text: &str| Value::String(text.to_owned()).to_string();
    let value = |color| match vars.iter().find(|(_, var)| *var == color) {
        Some((name, _)) => quoted(name),
        None => quoted(&hex(color)),
    };
    let vars: Vec<String> = (vars.iter())
        .map(|(name, color)| format!("    {}: {}", quoted(name), quoted(&hex(*color))))
        .collect();
    let keys = KEYS.iter().copied().chain([BACKGROUND]);
    let colors: Vec<String> = (keys.zip(colors.iter().copied().chain(background)))
        .map(|(key, color)| format!("    {}: {}", quoted(key), value(color)))
        .collect();
    let extra = extra.map_or_else(String::new, |(key, value)| {
        let value = serde_json::to_string_pretty(value).unwrap_or_default();
        format!(",\n  {}: {}", quoted(key), value.replace('\n', "\n  "))
    });
    format!(
        "{{\n  \"name\": {},\n  \"vars\": {{\n{}\n  }},\n  \"colors\": {{\n{}\n  }}{extra}\n}}\n",
        quoted(name),
        vars.join(",\n"),
        colors.join(",\n")
    )
}

/// How often the file of the theme in use is looked at, as the screen looks at the terminal's
/// size, and how long it stays as it changed before it is read, so that a file still being
/// written is not (Scramjet waits as long).
const CHECK: Duration = Duration::from_millis(250);
const SETTLE: Duration = Duration::from_millis(100);

/// What tells a file's change: its modification time, length and inode, which a save that
/// replaces the file changes.
type Stamp = (Option<std::time::SystemTime>, u64, u64);

fn stamp(file: &Path) -> Option<Stamp> {
    let metadata = std::fs::metadata(file).ok()?;
    Some((
        metadata.modified().ok(),
        metadata.len(),
        scramjet::os::inode(&metadata),
    ))
}

/// The file of the theme in use, read again when it changes, as Scramjet's own are.
#[derive(Debug)]
pub(super) struct Watched {
    pub(super) name: String,
    file: PathBuf,
    /// The file as it was read last.
    read: Option<Stamp>,
    /// The file as it was when it was first seen changed, and when.
    changed: Option<(Stamp, Instant)>,
    checked: Instant,
    /// It failed to read the last time.
    pub(super) failed: bool,
}

impl Watched {
    /// The listed theme's file, if it has one.
    pub(super) fn new(listed: &Listed) -> Option<Self> {
        let file = listed.file.clone()?;
        Some(Self {
            name: listed.name.clone(),
            read: stamp(&file),
            file,
            changed: None,
            checked: Instant::now(),
            failed: false,
        })
    }

    /// How long until it is looked at next.
    pub(super) fn due(&self, now: Instant) -> Duration {
        let at = match self.changed {
            Some((_, changed)) => changed + SETTLE,
            None => self.checked + CHECK,
        };
        at.saturating_duration_since(now)
    }

    /// The theme read again once its file changed and then stayed as it was for `SETTLE`, or
    /// why it could not be. A file gone, as while a save replaces it, changes nothing.
    pub(super) fn check(&mut self, now: Instant) -> Option<Result<Theme, String>> {
        if !self.due(now).is_zero() {
            return None;
        }
        self.checked = now;
        let Some(stamp) = stamp(&self.file) else {
            self.changed = None;
            return None;
        };
        if self.read == Some(stamp) {
            self.changed = None;
            return None;
        }
        match self.changed {
            Some((changed, _)) if changed == stamp => self.changed = None,
            _ => {
                self.changed = Some((stamp, now));
                return None;
            }
        }
        self.read = Some(stamp);
        let read = std::fs::read_to_string(&self.file).map_err(|error| error.to_string());
        let theme = read.and_then(|text| Theme::parse(&text));
        self.failed = theme.is_err();
        Some(theme)
    }
}

/// A color in the theme, following the palette's names to a color.
fn resolve<'a>(
    value: &'a Value,
    vars: &'a Map<String, Value>,
    seen: &mut Vec<&'a str>,
) -> Result<Color, String> {
    let text = match value {
        Value::Number(number) => {
            let index = number.as_u64().and_then(|n| u8::try_from(n).ok());
            return index
                .map(Color::Index)
                .ok_or(format!("{number} is not 0 to 255"));
        }
        Value::String(text) => text.as_str(),
        _ => return Err(format!("{value} is not a color")),
    };
    if text.is_empty() {
        return Ok(Color::Default);
    }
    if let Some(hex) = text.strip_prefix('#') {
        let channel = |at: usize| {
            hex.get(at..at + 2)
                .and_then(|c| u8::from_str_radix(c, 16).ok())
        };
        return match (hex.len(), channel(0), channel(2), channel(4)) {
            (6, Some(r), Some(g), Some(b)) => Ok(Color::Rgb(r, g, b)),
            _ => Err(format!("{text} is not #rrggbb")),
        };
    }
    if seen.contains(&text) {
        return Err(format!("{text} refers to itself"));
    }
    let Some(next) = vars.get(text) else {
        return Err(format!("{text} is not in vars"));
    };
    seen.push(text);
    resolve(next, vars, seen)
}

/// The terminal's own 16 colors, as scramjet-rs showed everything before it had themes.
fn terminal_colors() -> Theme {
    use Color::{Default, Faint, Index};
    use Token::*;
    let (red, green, yellow, blue, magenta, cyan) =
        (Index(1), Index(2), Index(3), Index(4), Index(5), Index(6));
    let color = |token| match token {
        Accent | BorderAccent | CustomMessageLabel | MdCode | MdListBullet | SyntaxType
        | ThinkingMedium => cyan,
        Border | MdLink | MdQuoteBorder | SyntaxKeyword | ThinkingLow => blue,
        Success | MdCodeBlock | ToolDiffAdded | SyntaxString | BashMode => green,
        Error | ToolDiffRemoved | ThinkingXhigh | SpellcheckError => red,
        Warning | MdHeading | SyntaxFunction | SyntaxNumber => yellow,
        SyntaxVariable | ThinkingHigh => magenta,
        BorderMuted | Muted | Dim | ThinkingText | CustomMessageText | ToolOutput | MdLinkUrl
        | MdCodeBlockBorder | MdQuote | MdHr | ToolDiffContext | SyntaxComment | ThinkingOff => {
            Faint
        }
        Text | SelectedBg | UserMessageBg | UserMessageText | CustomMessageBg | ToolPendingBg
        | ToolSuccessBg | ToolErrorBg | ToolTitle | SyntaxOperator | SyntaxPunctuation
        | ThinkingMinimal => Default,
    };
    Theme {
        colors: TOKENS.iter().map(|&token| color(token)).collect(),
        background: Default,
    }
}

#[cfg(test)]
mod tests;
