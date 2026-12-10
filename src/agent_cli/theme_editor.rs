//! The theme editor in `/settings`: a theme made from a few main colors in a harmony, rolled
//! until it is close, its liked colors locked, stepped toward the harmony, toward more or less
//! contrast or a lighter or darker background, and each of its roles, one view away, set to
//! follow another main color or to an exact color, with undo and redo, while a sample session
//! shows it in the conversation's place. It can start from another theme's colors. It is saved
//! as a theme file in Scramjet's format, which keeps what the editor made it from, so that it
//! opens in the editor again.

use super::keymap::{self, Binding};
use super::keys::Key;
use super::palette::{
    self, Background, Built, CONTRAST_STEPS, Draft, HARMONIES, Kind, LIGHTNESS_STEPS, Meaning,
    Oklch, Pick, Rgb, Rng, Source, harmonies,
};
use super::record::Event;
use super::style::{self, Band, RESET};
use super::text::{self, Wrap};
use super::theme::{self, Color, KEYS, Mode, TOKENS, Theme, Token};
use scramjet::agent::{Compaction, Ending, StreamProgress, ToolDetail, UserCommand};
use serde_json::{Map, Value, json};
use std::time::{Duration, Instant};
use unicode_width::UnicodeWidthStr;

/// The most main colors a theme has.
const MOST: usize = 5;
/// How far Left and Right turn a main color's hue.
const HUE_STEP: f64 = 5.0;
/// The note under the rows takes at most as many.
const NOTE_ROWS: usize = 3;
/// The roles' view shows at most as many at a time.
const ROLE_ROWS: usize = 10;
/// The key of a theme file under which it keeps what the editor made it from.
const STATE: &str = "themeEditor";
/// Colors nearer each other than this in OKLab are taken as one main color.
const SAME: f64 = 0.02;

/// What the editor shows: the main colors and what makes the theme of them, or every role.
#[derive(Clone, Copy, Debug, PartialEq)]
enum View {
    Main,
    Roles,
}

/// A row of the editor.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Row {
    Count,
    Harmony,
    Background,
    Lightness,
    Contrast,
    Main(usize),
}

/// What a key ended the editor with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Ended {
    Save,
    Cancel,
}

pub(super) struct ThemeEditor {
    /// Each roll or step, after the one before; `at` is the one shown, and those after it what
    /// redo brings back.
    history: Vec<Draft>,
    at: usize,
    /// The main colors a roll keeps, which anchor the harmony.
    locked: Vec<bool>,
    row: usize,
    view: View,
    /// The role selected in the roles' view, an index into `TOKENS`, and the hex digits of an
    /// exact color being typed for it.
    role: usize,
    typing: Option<String>,
    rng: Rng,
    /// The terminal's own background, when it is known: a theme can be made on it.
    terminal: Option<Rgb>,
    /// A background of the theme's own, which it started on, offered beside the others.
    own: Option<Rgb>,
    /// The theme it started from, whose colors roles keep until they are lit anew.
    from: Option<String>,
    /// Said in place of the keys' hint until the next key (`true`: a warning).
    status: Option<(String, bool)>,
    /// The draft's colors, and how well its main colors fit the harmony.
    built: Built,
    score: f64,
}

impl ThemeEditor {
    /// Three main colors in a triadic harmony, rolled from `seed`, on `background`; `terminal`
    /// is the terminal's own, when known.
    pub(super) fn new(seed: u64, background: Background, terminal: Option<Rgb>) -> Self {
        let mut rng = Rng::new(seed);
        let draft = Draft::rolled(harmonies(3)[0], background, &mut rng);
        let locked = vec![false; draft.mains.len()];
        Self::on(draft, locked, rng, terminal)
    }

    /// The editor on the theme file `text` as it was saved from the editor: its main colors and
    /// locks, harmony, background, contrast and picked roles, the roles changed in the file
    /// since then set to their colors there. On the terminal's background, it is `terminal`'s
    /// when known, else the one it was saved on. `None` when the editor did not make the file.
    pub(super) fn open(text: &str, seed: u64, terminal: Option<Rgb>) -> Option<Self> {
        let file = Theme::parse(text).ok()?;
        let json: Value = serde_json::from_str(text).ok()?;
        let state = json.get(STATE)?;
        let (mut draft, locked) = saved_draft(state)?;
        let built = draft.build();
        for (at, &token) in TOKENS.iter().enumerate() {
            if let Some(rgb) = rgb(file.color(token))
                && built.colors[at] != rgb
            {
                draft.picks[at] = Some(Pick::Exact(rgb));
            }
        }
        // A background changed in the file is kept, the roles not changed there lit on it.
        let terminal = match (draft.background, rgb(file.background())) {
            (_, Some(own)) if built.own_background() != Some(own) => {
                draft.background = Background::Own(own);
                terminal
            }
            (Background::Terminal(saved), _) => {
                let now = terminal.unwrap_or(saved);
                draft.background = Background::Terminal(now);
                Some(now)
            }
            _ => terminal,
        };
        let mut editor = Self::on(draft, locked, Rng::new(seed), terminal);
        editor.from = state.get("from").and_then(Value::as_str).map(str::to_owned);
        Some(editor)
    }

    /// The editor on a new theme starting from `theme`, named `name`: its main colors those of
    /// its accent, border, headings, variables and strings, the distinct ones in turn, on its
    /// background, else the terminal's, else dark or light as its secondary text suits; each
    /// role keeps `theme`'s color until the color it would follow changes. `None` when it has
    /// none of those colors exactly, as the terminal's 16 colors until the terminal says what
    /// they are (`Theme::exactly`).
    pub(super) fn from_theme(
        name: &str,
        theme: &Theme,
        seed: u64,
        terminal: Option<Rgb>,
    ) -> Option<Self> {
        let of = |token| rgb(theme.color(token));
        let mut accents: Vec<Rgb> = Vec::new();
        for token in [
            Token::Accent,
            Token::Border,
            Token::MdHeading,
            Token::SyntaxVariable,
            Token::SyntaxString,
        ] {
            if let Some(color) = of(token)
                && (accents.iter()).all(|&known| palette::distance(known, color) > SAME)
            {
                accents.push(color);
            }
        }
        if accents.is_empty() {
            return None;
        }
        let background = match (rgb(theme.background()), terminal) {
            (Some(own), _) => Background::Own(own),
            (None, Some(terminal)) => Background::Terminal(terminal),
            _ if of(Token::Muted).is_some_and(palette::is_dark) => Background::Light,
            _ => Background::Dark,
        };
        let mut draft = Draft::of_accents(&accents, background);
        let built = draft.build();
        for (at, &token) in TOKENS.iter().enumerate() {
            draft.picks[at] =
                (of(token).filter(|&color| color != built.colors[at])).map(Pick::Kept);
        }
        let locked = vec![false; accents.len()];
        let mut editor = Self::on(draft, locked, Rng::new(seed), terminal);
        editor.from = Some(name.to_owned());
        editor.say(
            &format!("From {name}: its colors stay until what they follow changes hue"),
            false,
        );
        Some(editor)
    }

    fn on(draft: Draft, locked: Vec<bool>, rng: Rng, terminal: Option<Rgb>) -> Self {
        Self {
            own: match draft.background {
                Background::Own(own) => Some(own),
                _ => None,
            },
            from: None,
            built: draft.build(),
            score: draft.fit(&locked).score,
            locked,
            history: vec![draft],
            at: 0,
            row: 0,
            view: View::Main,
            role: 0,
            typing: None,
            rng,
            terminal,
            status: None,
        }
    }

    fn draft(&self) -> &Draft {
        &self.history[self.at]
    }

    /// The theme as it is now.
    pub(super) fn theme(&self) -> Theme {
        Theme::exact(&self.built.colors, self.built.own_background())
    }

    fn rows(&self) -> Vec<Row> {
        let mains = (0..self.draft().mains.len()).map(Row::Main);
        [
            Row::Count,
            Row::Harmony,
            Row::Background,
            Row::Lightness,
            Row::Contrast,
        ]
        .into_iter()
        .chain(mains)
        .collect()
    }

    /// Shows `draft` from now on, after the one shown, which undo goes back to.
    fn push(&mut self, mut draft: Draft) {
        let released = draft.carry(self.draft());
        self.history.truncate(self.at + 1);
        self.history.push(draft);
        self.show(self.at + 1);
        if released > 0 && self.status.is_none() {
            let from = self.started_from();
            let roles = match released {
                1 => "1 role follows".to_owned(),
                count => format!("{count} roles follow"),
            };
            self.say(&format!("{roles} the main colors now, not {from}'s"), false);
        }
    }

    fn started_from(&self) -> &str {
        self.from.as_deref().unwrap_or("the theme it started from")
    }

    /// Shows the draft at `at` in the history. The locks stay on their rows, or, when it has
    /// another number of colors or the same ones in another order, on the colors locked.
    fn show(&mut self, at: usize) {
        let before = std::mem::replace(&mut self.at, at);
        let (before, now) = (&self.history[before].mains, &self.history[at].mains);
        let moved = before != now && now.iter().all(|main| before.contains(main));
        if before.len() != now.len() || moved {
            let kept: Vec<_> = (before.iter().zip(&self.locked))
                .filter(|(_, locked)| **locked)
                .map(|(main, _)| main)
                .collect();
            self.locked = now.iter().map(|main| kept.contains(&main)).collect();
        }
        self.built = self.draft().build();
        self.rescore();
        self.row = self.row.min(self.rows().len() - 1);
    }

    fn rescore(&mut self) {
        self.score = self.draft().fit(&self.locked).score;
    }

    fn say(&mut self, status: &str, warning: bool) {
        self.status = Some((status.to_owned(), warning));
    }

    /// Changes the theme as `key` asks, or returns how it ended the editor.
    pub(super) fn key(&mut self, key: &Key) -> Option<Ended> {
        self.status = None;
        if self.typing.is_some() {
            self.type_color(key);
            return None;
        }
        match key {
            _ if key.is(Binding::SelectConfirm) => return Some(Ended::Save),
            _ if key.is(Binding::SelectCancel) => return Some(Ended::Cancel),
            _ if key.is(Binding::ThemeRoles) => {
                self.view = match self.view {
                    View::Main => View::Roles,
                    View::Roles => View::Main,
                }
            }
            _ if key.is(Binding::ThemeRoll) => self.roll(),
            _ if key.is(Binding::ThemeHarmonize) => self.harmonize(),
            _ if key.is(Binding::ThemeContrastUp) => self.change(Row::Contrast, 1),
            _ if key.is(Binding::ThemeContrastDown) => self.change(Row::Contrast, -1),
            _ if key.is(Binding::ThemeUndo) => match self.at {
                0 => self.say("Nothing to undo", true),
                at => self.show(at - 1),
            },
            _ if key.is(Binding::ThemeRedo) => match self.at + 1 < self.history.len() {
                true => self.show(self.at + 1),
                false => self.say("Nothing to redo", true),
            },
            _ if key.is(Binding::ThemeMoveUp) => self.move_main(-1),
            _ if key.is(Binding::ThemeMoveDown) => self.move_main(1),
            _ => match self.view {
                View::Main => self.main_key(key),
                View::Roles => self.roles_key(key),
            },
        }
        None
    }

    fn main_key(&mut self, key: &Key) {
        let rows = self.rows();
        let row = rows[self.row];
        match key {
            _ if key.is(Binding::SelectUp) => self.row = (self.row + rows.len() - 1) % rows.len(),
            _ if key.is(Binding::SelectDown) => self.row = (self.row + 1) % rows.len(),
            _ if key.is(Binding::CursorLeft) => self.change(row, -1),
            _ if key.is(Binding::CursorRight) => self.change(row, 1),
            _ if key.is(Binding::ThemeLock) => match row {
                Row::Main(index) => {
                    self.locked[index] = !self.locked[index];
                    self.rescore();
                }
                _ => self.say("Select a main color to lock it", true),
            },
            _ => {}
        }
    }

    fn roles_key(&mut self, key: &Key) {
        let count = TOKENS.len();
        match key {
            _ if key.is(Binding::SelectUp) => self.role = (self.role + count - 1) % count,
            _ if key.is(Binding::SelectDown) => self.role = (self.role + 1) % count,
            _ if key.is(Binding::SelectFirst) => self.role = 0,
            _ if key.is(Binding::SelectLast) => self.role = count - 1,
            _ if key.is(Binding::CursorLeft) => self.follow(-1),
            _ if key.is(Binding::CursorRight) => self.follow(1),
            _ if key.is(Binding::ThemeExact) => self.typing = Some(String::new()),
            Key::Paste(_) => {
                self.typing = Some(String::new());
                self.type_color(key);
            }
            _ if key.is(Binding::ThemeReset) => match self.draft().picks[self.role] {
                None => self.say("It follows its own color already", false),
                Some(_) => self.pick(None),
            },
            _ if key.is(Binding::ThemeLock) => {
                let roles = keymap::key(Binding::ThemeRoles).unwrap_or_default();
                self.say(
                    &format!("Lock main colors in the first view ({roles})"),
                    true,
                );
            }
            _ => {}
        }
    }

    /// Moves the selected main color a place up (`by` -1) or down (1), with its lock and the
    /// roles picked to follow it; the roles of each place take the colors now there.
    fn move_main(&mut self, by: i32) {
        let (View::Main, Row::Main(index)) = (self.view, self.rows()[self.row]) else {
            let roles = keymap::key(Binding::ThemeRoles).unwrap_or_default();
            let at = match self.view {
                View::Main => "Select a main color to move it".to_owned(),
                View::Roles => format!("Move main colors in the first view ({roles})"),
            };
            return self.say(&at, true);
        };
        let to = index as i32 + by;
        if !(0..self.draft().mains.len() as i32).contains(&to) {
            let end = if by < 0 { "first" } else { "last" };
            return self.say(&format!("It is the {end} color already"), true);
        }
        let to = to as usize;
        let mut draft = self.draft().clone();
        draft.mains.swap(index, to);
        for pick in &mut draft.picks {
            if let Some(Pick::Follow(at)) = pick {
                *at = match *at {
                    at if at == index => to,
                    at if at == to => index,
                    at => at,
                };
            }
        }
        self.row = (self.row as i32 + by) as usize;
        self.push(draft);
    }

    /// Sets the selected role's pick, as a step undo goes back from.
    fn pick(&mut self, pick: Option<Pick>) {
        let mut draft = self.draft().clone();
        draft.picks[self.role] = pick;
        self.push(draft);
    }

    /// Makes the selected role follow the next main color, `by` -1 or 1, or its own again: the
    /// main colors other than its own, in turn, after its own.
    fn follow(&mut self, by: i32) {
        let (_, own) = palette::own(TOKENS[self.role]);
        let mut choices = vec![None];
        let others = (0..self.draft().mains.len()).filter(|&index| own != Source::Main(index));
        choices.extend(others.map(|index| Some(Pick::Follow(index))));
        if choices.len() == 1 {
            return self.say("With one main color, it can follow only that one", true);
        }
        let count = choices.len() as i32;
        let at = match choices
            .iter()
            .position(|&choice| choice == self.draft().picks[self.role])
        {
            Some(at) => (at as i32 + by).rem_euclid(count),
            None if by > 0 => 0,
            None => count - 1,
        };
        self.pick(choices[at as usize]);
    }

    /// Takes `key` toward the exact color being typed: its hex digits, Backspace, Enter to set
    /// it, Escape to leave it.
    fn type_color(&mut self, key: &Key) {
        let mut typed = self.typing.take().unwrap_or_default();
        match key {
            Key::Text(text) | Key::Paste(text) => {
                let text = text.trim();
                let text = text.strip_prefix('#').unwrap_or(text);
                let fits = text.chars().all(|c| c.is_ascii_hexdigit());
                if fits && typed.len() + text.len() <= 6 {
                    typed.push_str(&text.to_ascii_lowercase());
                } else {
                    self.say("A color is six hex digits, such as ff8800", true);
                }
            }
            _ if key.is(Binding::DeleteCharBackward) => {
                typed.pop();
            }
            _ if key.is(Binding::SelectConfirm) => match hex(&typed) {
                Some(rgb) => return self.pick(Some(Pick::Exact(rgb))),
                None => self.say("Type six hex digits, or three", true),
            },
            _ if key.is(Binding::SelectCancel) => return,
            _ => {}
        }
        self.typing = Some(typed);
    }

    /// Rolls the colors not locked, and the background.
    fn roll(&mut self) {
        let mut draft = self.draft().clone();
        draft.roll(&self.locked, &mut self.rng);
        if self.locked.iter().all(|&locked| locked) {
            self.say("Every color is locked: only the background rolled", false);
        }
        self.push(draft);
    }

    fn harmonize(&mut self) {
        let mut draft = self.draft().clone();
        match draft.harmonize(&self.locked) {
            true => self.push(draft),
            false if self.score >= 0.995 => self.say("Already in harmony", false),
            false => self.say("The locked colors keep it from fitting better", true),
        }
    }

    /// Changes `row`'s value a step: `by` -1 or 1.
    fn change(&mut self, row: Row, by: i32) {
        let mut draft = self.draft().clone();
        match row {
            Row::Count => {
                let count = draft.mains.len() as i32 + by;
                if !(1..=MOST as i32).contains(&count) {
                    return self.say(&format!("A theme has 1 to {MOST} main colors"), true);
                }
                let locked = self.locked.iter().filter(|&&locked| locked).count();
                if (count as usize) < locked {
                    return self.say(
                        &format!("{locked} colors are locked: unlock one first"),
                        true,
                    );
                }
                // The locked colors stay, first.
                let mut order: Vec<usize> = (0..draft.mains.len()).collect();
                order.sort_by_key(|&index| !self.locked[index]);
                draft.mains = order
                    .iter()
                    .map(|&index| draft.mains[index].clone())
                    .collect();
                let mut locked: Vec<bool> = order.iter().map(|&index| self.locked[index]).collect();
                draft.mains.truncate(count as usize);
                locked.resize(count as usize, false);
                // Roles following a main color follow it where it went, or their own if it went.
                for pick in &mut draft.picks {
                    if let Some(Pick::Follow(index)) = *pick {
                        let to = order.iter().position(|&from| from == index);
                        *pick = (to.filter(|&to| to < count as usize)).map(Pick::Follow);
                    }
                }
                draft.harmony = harmonies(count as usize)[0];
                draft.roll(&locked, &mut self.rng);
            }
            Row::Harmony => {
                let choices = harmonies(draft.mains.len());
                if choices.len() == 1 {
                    let only = HARMONIES[draft.harmony].name;
                    return self.say(
                        &format!("With this many colors, {only} is the only one"),
                        true,
                    );
                }
                let at = choices.iter().position(|&harmony| harmony == draft.harmony);
                let at = (at.unwrap_or(0) as i32 + by).rem_euclid(choices.len() as i32);
                draft.harmony = choices[at as usize];
            }
            Row::Background => {
                let choices: Vec<Background> = (self.terminal.map(Background::Terminal))
                    .into_iter()
                    .chain([Background::Dark, Background::Light])
                    .chain(self.own.map(Background::Own))
                    .collect();
                let kind = std::mem::discriminant(&draft.background);
                let at = (choices.iter())
                    .position(|choice| std::mem::discriminant(choice) == kind)
                    .unwrap_or(0);
                let at = (at as i32 + by).rem_euclid(choices.len() as i32);
                draft.background = choices[at as usize];
            }
            Row::Lightness => {
                let steps = draft.lightness + by;
                if steps.abs() > LIGHTNESS_STEPS {
                    let end = if by > 0 { "lightest" } else { "darkest" };
                    return self.say(&format!("The background is at its {end}"), true);
                }
                draft.lightness = steps;
            }
            Row::Contrast => {
                let steps = draft.contrast + by;
                if steps.abs() > CONTRAST_STEPS {
                    let end = if by > 0 { "highest" } else { "lowest" };
                    return self.say(&format!("Contrast is at its {end}"), true);
                }
                draft.contrast = steps;
            }
            Row::Main(index) => {
                let main = &mut draft.mains[index];
                main.hue = (main.hue + HUE_STEP * f64::from(by)).rem_euclid(360.0);
            }
        }
        self.push(draft);
    }

    /// What each row shows, and the note under it when it is selected.
    fn row(&self, row: Row) -> (String, String, String) {
        let draft = self.draft();
        let left_right = keymap::keys(&[Binding::CursorLeft, Binding::CursorRight]);
        let left_right = left_right.as_deref().unwrap_or("Left and Right");
        match row {
            Row::Count => (
                "Colors".into(),
                draft.mains.len().to_string(),
                format!(
                    "How many main colors the theme is made of, 1 to {MOST}. {left_right} \
                     changes it and rolls the colors not locked."
                ),
            ),
            Row::Harmony => {
                let harmony = &HARMONIES[draft.harmony];
                let about = harmony.about;
                let toward = keymap::key(Binding::ThemeHarmonize).unwrap_or_default();
                (
                    "Harmony".into(),
                    harmony.name.into(),
                    format!(
                        "{about} {left_right} chooses another and keeps the colors; {toward} \
                         steps them toward it."
                    ),
                )
            }
            Row::Background => (
                "Background".into(),
                match draft.background {
                    Background::Dark => "dark".to_owned(),
                    Background::Light => "light".to_owned(),
                    Background::Terminal(rgb) => format!("the terminal's, {}", hex_text(rgb)),
                    Background::Own(rgb) => format!("its own, {}", hex_text(rgb)),
                },
                {
                    let own = match self.own {
                        Some(_) => ", or its own, which it started on",
                        None => "",
                    };
                    match self.terminal {
                        Some(_) => format!(
                            "The terminal's own, which the theme leaves as it is, or dark or \
                             light, tinted toward the first color{own}; every color is lit to \
                             read well on it. {left_right} switches."
                        ),
                        None => format!(
                            "Dark or light, tinted toward the first color{own}; every color is \
                             lit to read well on it. The terminal did not say what its own \
                             background is, so no theme can be made on it. {left_right} \
                             switches."
                        ),
                    }
                },
            ),
            Row::Lightness => (
                "Lightness".into(),
                match draft.lightness {
                    0 => "as rolled".to_owned(),
                    steps if steps == LIGHTNESS_STEPS => format!("+{steps}, the lightest"),
                    steps if steps == -LIGHTNESS_STEPS => format!("{steps}, the darkest"),
                    steps if steps > 0 => format!("+{steps}, lighter"),
                    steps => format!("{steps}, darker"),
                },
                {
                    let on = match draft.background {
                        Background::Terminal(_) => {
                            " A step from the terminal's own makes the theme set its own."
                        }
                        _ => "",
                    };
                    format!(
                        "How much lighter or darker the background is than the one rolled or \
                         chosen; rolls keep the steps, and every color is lit anew to read well \
                         on it.{on} {left_right} steps it."
                    )
                },
            ),
            Row::Contrast => (
                "Contrast".into(),
                match draft.contrast {
                    0 => "middle".to_owned(),
                    steps if steps == CONTRAST_STEPS => format!("+{steps}, the highest"),
                    steps if steps == -CONTRAST_STEPS => format!("{steps}, the lowest"),
                    steps if steps > 0 => format!("+{steps}"),
                    steps => steps.to_string(),
                },
                format!(
                    "How far text and colors stand out from the background, always within \
                     readable bounds; only their lightness changes. {left_right} steps it."
                ),
            ),
            Row::Main(index) => {
                let rgb = draft.accent(index, self.built.background);
                let (r, g, b) = rgb;
                let swatch = swatch(rgb);
                let name = palette::hue_name(Oklch::of(rgb));
                let lock = match self.locked[index] {
                    true => " · locked",
                    false => "",
                };
                let lock_key = keymap::key(Binding::ThemeLock).unwrap_or_default();
                let moves = keymap::keys(&[Binding::ThemeMoveUp, Binding::ThemeMoveDown])
                    .map(|keys| {
                        format!(
                            " {keys} moves it up or down: each place lights its own roles, and \
                             the first tints the background."
                        )
                    })
                    .unwrap_or_default();
                (
                    format!("Color {}", index + 1),
                    format!("{swatch} #{r:02x}{g:02x}{b:02x} {name}{lock}"),
                    format!(
                        "{left_right} turns its hue a little. {lock_key} locks it: a roll keeps \
                         the locked colors and places the others in the harmony around them.\
                         {moves}"
                    ),
                )
            }
        }
    }

    /// The harmony's score and the contrast of the text and of the faintest text, each in the
    /// color of how good it is, then how many roles were picked by hand and kept from the theme
    /// it started from.
    fn scores(&self) -> String {
        use style::STATUS;
        let background = self.built.background;
        let ratio = |token| palette::contrast(self.built.color(token), background);
        let (text, dim) = (ratio(Token::Text), ratio(Token::Dim));
        let mode = Mode::detect();
        // The value on its quality's color, in the background's.
        let chip = |value: String, quality: f64| {
            let (r, g, b) = palette::quality_color(quality, background);
            let on = Color::Rgb(r, g, b).background(mode).unwrap_or_default();
            let (r, g, b) = background;
            let ink = Color::Rgb(r, g, b).foreground(mode).unwrap_or_default();
            format!("\x1b[{on};{ink}m {value} {RESET}{STATUS}")
        };
        let mut parts: Vec<String> = [
            (
                "Harmony",
                format!("{:.0}%", self.score * 100.0),
                palette::harmony_quality(self.score),
            ),
            (
                "Text contrast",
                format!("{text:.1}:1"),
                palette::contrast_quality(text, Kind::Text),
            ),
            (
                "Footer contrast",
                format!("{dim:.1}:1"),
                palette::contrast_quality(dim, Kind::Dim),
            ),
        ]
        .into_iter()
        .map(|(label, value, quality)| format!("{label} {}", chip(value, quality)))
        .collect();
        let picks: Vec<_> = self.draft().picks.iter().flatten().collect();
        let kept = (picks.iter())
            .filter(|pick| matches!(pick, Pick::Kept(_)))
            .count();
        match picks.len() - kept {
            0 => {}
            1 => parts.push("1 role picked by hand".to_owned()),
            count => parts.push(format!("{count} roles picked by hand")),
        }
        if kept > 0 {
            let roles = if kept == 1 { "role" } else { "roles" };
            parts.push(format!("{kept} {roles} from {}", self.started_from()));
        }
        parts.join(" · ")
    }

    /// What the role at `at` takes its color from, in plain words.
    fn follows(&self, at: usize) -> String {
        let named = |source| self.source_words(at, source);
        match self.draft().picks[at] {
            None => named(palette::own(TOKENS[at]).1),
            Some(Pick::Follow(index)) => named(Source::Main(index)) + ", picked",
            Some(Pick::Exact(_)) => "set by hand".to_owned(),
            Some(Pick::Kept(_)) => format!("{}'s", self.started_from()),
        }
    }

    /// `source` in plain words, as the role at `at` takes its color from it.
    fn source_words(&self, at: usize, source: Source) -> String {
        let (kind, _) = palette::own(TOKENS[at]);
        let count = self.draft().mains.len();
        match source {
            Source::Main(slot) => {
                let main = slot % count + 1;
                match (kind, slot < count) {
                    (Kind::Accent, true) => format!("color {main}"),
                    (Kind::Accent, false) => format!("a shade of color {main}"),
                    _ => format!("a tint of color {main}"),
                }
            }
            Source::Meaning(meaning) => meaning.words().to_owned(),
        }
    }

    /// The row of the role at `at`: its name, its color, its contrast with the background in
    /// its kind's words and what it follows, which the keys change, or the color being typed.
    fn role_row(&self, at: usize, selected: bool) -> String {
        let name = KEYS.iter().map(|key| key.len()).max().unwrap_or(0);
        let rgb = self.built.colors[at];
        let (r, g, b) = rgb;
        let (kind, _) = palette::own(TOKENS[at]);
        let ratio = palette::contrast(rgb, self.built.background);
        let words = palette::contrast_words(ratio, kind);
        let source = match (&self.typing, selected) {
            (Some(typed), true) => {
                let cursor = style::SEARCH_CURSOR;
                let typed_swatch =
                    hex(typed).map_or(String::new(), |rgb| format!(" {}", swatch(rgb)));
                format!("‹ #{typed}{cursor} {RESET}{typed_swatch} ›")
            }
            (None, true) => format!("‹ {} ›", self.follows(at)),
            _ => self.follows(at),
        };
        format!(
            "{:name$}  {} #{r:02x}{g:02x}{b:02x}  {ratio:>4.1}:1 {words:11}  {source}",
            KEYS[at],
            swatch(rgb),
        )
    }

    /// The note under the roles: what the selected one colors and what the keys do with it.
    fn role_note(&self) -> String {
        if self.typing.is_some() {
            return "Type the color as six hex digits, such as ff8800, or three, such as f80. \
                    Its contrast shows once it is set; undo takes it back."
                .to_owned();
        }
        let token = TOKENS[self.role];
        let range = match palette::own(token).1 {
            Source::Meaning(meaning) => {
                let hues = match meaning {
                    Meaning::Error => "errors' reds",
                    Meaning::Warning => "warnings' ambers",
                    Meaning::Success => "success's greens",
                };
                format!(" Its hue stays within {hues} unless it follows a main color.")
            }
            Source::Main(_) => String::new(),
        };
        let kept = match self.draft().picks[self.role] {
            Some(Pick::Kept(_)) => format!(
                " It has {}'s color, lighter or darker as the contrast and the background \
                 change, until {} changes.",
                self.started_from(),
                self.source_words(self.role, palette::own(token).1),
            ),
            _ => String::new(),
        };
        let left_right = keymap::keys(&[Binding::CursorLeft, Binding::CursorRight]);
        let left_right = left_right.as_deref().unwrap_or("Left and Right");
        let exact = keymap::key(Binding::ThemeExact).unwrap_or_default();
        let reset = keymap::key(Binding::ThemeReset).unwrap_or_default();
        let shown = match (prompt_rule(token), token) {
            (Some(_), _) => " Shown on the rule under the editor while selected.",
            (None, Token::SelectedBg) => " Shown behind the selected row while selected.",
            _ => "",
        };
        format!(
            "{}{range}{kept}{shown} {left_right} picks the main color it follows, {exact} an \
             exact color, {reset} its own again.",
            about(token)
        )
    }

    /// The style of the rule under the editor: a dialog's, or, while a role of the prompt's
    /// rules is selected, that role's, which the sample does not show.
    pub(super) fn rule(&self) -> style::Style {
        (self.view == View::Roles)
            .then(|| prompt_rule(TOKENS[self.role]))
            .flatten()
            .unwrap_or(style::DIALOG_RULE)
    }

    /// The editor's rows for a dock of `(width, height)`: the title and keys, the main colors'
    /// rows each with its value or a window of the roles' rows, the scores, the keys that change
    /// the theme and the selected row's note, the note left out first when there is no room,
    /// then the keys.
    pub(super) fn lines(&self, (width, height): (usize, usize)) -> Vec<String> {
        use style::{MUTED, SELECTED, SELECTOR_DONE, SELECTOR_MARK, SELECTOR_TITLE};
        use style::{SELECTOR_WARNING, STATUS};
        let width = width.saturating_sub(1).max(8);
        let part = keymap::part;
        let hint = match (self.view, &self.typing) {
            (View::Main, _) => keymap::hint([
                part(&[Binding::SelectUp, Binding::SelectDown], "move"),
                part(&[Binding::CursorLeft, Binding::CursorRight], "change"),
                part(&[Binding::ThemeRoles], "every role"),
                part(&[Binding::SelectConfirm], "save"),
                part(&[Binding::SelectCancel], "cancel"),
            ]),
            (View::Roles, None) => keymap::hint([
                part(&[Binding::SelectUp, Binding::SelectDown], "move"),
                part(&[Binding::CursorLeft, Binding::CursorRight], "follow"),
                part(&[Binding::ThemeExact], "exact"),
                part(&[Binding::ThemeRoles], "back"),
                part(&[Binding::SelectConfirm], "save"),
                part(&[Binding::SelectCancel], "cancel"),
            ]),
            (View::Roles, Some(_)) => keymap::hint([
                part(&[Binding::SelectConfirm], "set the color"),
                part(&[Binding::SelectCancel], "leave it"),
            ]),
        };
        let (status, status_style) = match &self.status {
            Some((status, true)) => (status.as_str(), SELECTOR_WARNING),
            Some((status, false)) => (status.as_str(), SELECTOR_DONE),
            None => (hint.as_str(), MUTED),
        };
        let title = match self.view {
            View::Main => "Theme editor".to_owned(),
            View::Roles => format!("Theme editor · role {} of {}", self.role + 1, TOKENS.len()),
        };
        let status = text::clip(status, width.saturating_sub(title.width() + 2));
        let mut lines = vec![format!(
            "{SELECTOR_TITLE}{title}{RESET}  {status_style}{status}{RESET}"
        )];
        let row = |text: &str, selected: bool| {
            let text = text::clip(text, width - 2);
            match selected {
                true => {
                    let text = text.replace(RESET, &format!("{RESET}{SELECTED}"));
                    format!("{SELECTOR_MARK}›{RESET} {SELECTED}{text}{RESET}")
                }
                false => format!("  {text}"),
            }
        };
        let mut wrap = Wrap::new(width - 2);
        let note = match self.view {
            View::Main => {
                let rows = self.rows();
                let shown: Vec<_> = rows.iter().map(|&row| self.row(row)).collect();
                let label = (shown.iter())
                    .map(|(label, ..)| label.width())
                    .max()
                    .unwrap_or(0);
                for (at, (name, value, _)) in shown.iter().enumerate() {
                    let text = match at == self.row {
                        true => format!("{name:label$}  ‹ {value} ›"),
                        false => format!("{name:label$}  {value}"),
                    };
                    lines.push(row(&text, at == self.row));
                }
                wrap.push(&shown[self.row].2) + &wrap.finish()
            }
            View::Roles => {
                let note = wrap.push(&self.role_note()) + &wrap.finish();
                // The title and the scores, then the keys, then the blank row and the note,
                // each once the rows above them have room enough.
                let full = 4 + note.split('\n').take(NOTE_ROWS).count();
                let room = match height {
                    height if height >= full + 5 => height - full,
                    height if height >= 6 => height - 3,
                    height => height.saturating_sub(2),
                };
                let room = room.clamp(1, ROLE_ROWS);
                let first = (self.role.saturating_sub(room / 2)).min(TOKENS.len() - room);
                // As `/resume` and `/tree` paint theirs, which the sample does not show.
                let painted = TOKENS[self.role] == Token::SelectedBg;
                for at in first..first + room {
                    let line = row(&self.role_row(at, at == self.role), at == self.role);
                    lines.push(match at == self.role && painted {
                        true => format!("{}{line}", Band::Selected.mark()),
                        false => line,
                    });
                }
                note
            }
        };
        let note: Vec<&str> = note.split('\n').take(NOTE_ROWS).collect();
        let scores = text::clip(&self.scores(), width - 2);
        let keys = keymap::hint([
            part(&[Binding::ThemeRoll], "roll"),
            match self.view {
                View::Main => part(&[Binding::ThemeLock], "lock"),
                View::Roles => None,
            },
            part(&[Binding::ThemeHarmonize], "toward the harmony"),
            part(
                &[Binding::ThemeContrastUp, Binding::ThemeContrastDown],
                "contrast",
            ),
            part(&[Binding::ThemeUndo], "undo"),
            part(&[Binding::ThemeRedo], "redo"),
        ]);
        let keys = text::clip(&keys, width - 2);
        let mut under = vec![format!("  {STATUS}{scores}{RESET}")];
        if height >= lines.len() + 2 {
            under.push(format!("  {MUTED}{keys}{RESET}"));
        }
        if height >= lines.len() + 3 + note.len() {
            under.insert(0, String::new());
            under.extend(note.iter().map(|row| format!("  {MUTED}{row}{RESET}")));
        }
        lines.extend(under);
        lines.truncate(height.max(1));
        lines
    }

    /// The text of the theme's file, named `name`: the main colors under their hues' names,
    /// with the background and the text's shades, which the tokens refer to where they are
    /// theirs.
    pub(super) fn file_text(&self, name: &str) -> String {
        let draft = self.draft();
        let built = &self.built;
        let mut vars: Vec<(String, Rgb)> = Vec::new();
        let mut add = |name: &str, color: Rgb| {
            let mut unique = name.to_owned();
            let mut number = 2;
            while vars.iter().any(|(known, _)| *known == unique) {
                unique = format!("{name}{number}");
                number += 1;
            }
            vars.push((unique, color));
        };
        for index in 0..draft.mains.len() {
            let color = draft.accent(index, built.background);
            add(palette::hue_name(Oklch::of(color)), color);
        }
        if let Some(background) = built.own_background() {
            add("background", background);
        }
        for (name, token) in [
            ("text", Token::Text),
            ("muted", Token::Muted),
            ("dim", Token::Dim),
            ("faint", Token::BorderMuted),
        ] {
            add(name, built.color(token));
        }
        let state = self.state();
        let extra = Some((STATE, &state));
        theme::file_text(name, &vars, &built.colors, built.own_background(), extra)
    }

    /// What the theme is made from, as its file keeps it: the main colors with their locks,
    /// numbered from 1 where a role follows one, and the roles picked by their keys.
    fn state(&self) -> Value {
        let draft = self.draft();
        let mains: Vec<Value> = (draft.mains.iter().zip(&self.locked))
            .map(|(main, locked)| {
                json!({"hue": main.hue, "chroma": main.chroma, "lift": main.lift, "locked": locked})
            })
            .collect();
        let picks: Map<String, Value> = (KEYS.iter().zip(&draft.picks))
            .filter_map(|(key, pick)| {
                let pick = match (*pick)? {
                    Pick::Follow(index) => json!({"follow": index + 1}),
                    Pick::Exact(rgb) => json!(hex_text(rgb)),
                    Pick::Kept(rgb) => json!({"kept": hex_text(rgb)}),
                };
                Some(((*key).to_owned(), pick))
            })
            .collect();
        let mut state = json!({
            "harmony": HARMONIES[draft.harmony].name,
            "background": match draft.background {
                Background::Dark => "dark",
                Background::Light => "light",
                Background::Terminal(_) => "terminal",
                Background::Own(_) => "own",
            },
            "depth": draft.depth,
            "tint": draft.tint,
            "contrast": draft.contrast,
            "lightness": draft.lightness,
            "mains": mains,
            "picks": picks,
        });
        match draft.background {
            Background::Terminal(rgb) => state["terminal"] = json!(hex_text(rgb)),
            Background::Own(rgb) => state["own"] = json!(hex_text(rgb)),
            _ => {}
        }
        if let Some(from) = &self.from {
            state["from"] = json!(from);
        }
        state
    }
}

/// The draft and locks a theme file keeps (`ThemeEditor::state`); `None` unless every part of
/// it is one the editor makes.
fn saved_draft(state: &Value) -> Option<(Draft, Vec<bool>)> {
    let unit = |value: &Value| value.as_f64().filter(|value| (0.0..=1.0).contains(value));
    let name = state.get("harmony")?.as_str()?;
    let harmony = HARMONIES.iter().position(|harmony| harmony.name == name)?;
    let mut mains = Vec::new();
    let mut locked = Vec::new();
    for main in state.get("mains")?.as_array()? {
        let hue = main.get("hue")?.as_f64().filter(|hue| hue.is_finite())?;
        let chroma = main
            .get("chroma")?
            .as_f64()
            .filter(|c| (0.0..=0.4).contains(c))?;
        mains.push(palette::Main {
            hue: hue.rem_euclid(360.0),
            chroma,
            lift: unit(main.get("lift")?)?,
        });
        locked.push(main.get("locked").and_then(Value::as_bool).unwrap_or(false));
    }
    if mains.len() != HARMONIES[harmony].count() {
        return None;
    }
    let background = match state.get("background")?.as_str()? {
        "dark" => Background::Dark,
        "light" => Background::Light,
        "terminal" => Background::Terminal(hex_value(state.get("terminal")?)?),
        "own" => Background::Own(hex_value(state.get("own")?)?),
        _ => return None,
    };
    let contrast = state.get("contrast")?.as_i64()?;
    if contrast.abs() > i64::from(CONTRAST_STEPS) {
        return None;
    }
    let lightness = match state.get("lightness") {
        None => 0,
        Some(steps) => steps.as_i64()?,
    };
    if lightness.abs() > i64::from(LIGHTNESS_STEPS) {
        return None;
    }
    let mut picks = vec![None; TOKENS.len()];
    for (key, pick) in state.get("picks")?.as_object()? {
        let at = KEYS.iter().position(|known| known == key)?;
        picks[at] = Some(match pick {
            Value::String(_) => Pick::Exact(hex_value(pick)?),
            pick if pick.get("kept").is_some() => Pick::Kept(hex_value(&pick["kept"])?),
            pick => {
                let main = pick.get("follow")?.as_u64()? as usize;
                (1..=mains.len()).contains(&main).then_some(())?;
                Pick::Follow(main - 1)
            }
        });
    }
    let draft = Draft {
        harmony,
        background,
        depth: unit(state.get("depth")?)?,
        tint: unit(state.get("tint")?)?,
        contrast: contrast as i32,
        lightness: lightness as i32,
        picks,
        mains,
    };
    Some((draft, locked))
}

fn hex_text((r, g, b): Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// The color of a text such as `"#ff8800"`.
fn hex_value(value: &Value) -> Option<Rgb> {
    hex(value.as_str()?.strip_prefix('#')?)
}

/// The exact color `color` is, if it is one.
fn rgb(color: Color) -> Option<Rgb> {
    match color {
        Color::Rgb(r, g, b) => Some((r, g, b)),
        _ => None,
    }
}

/// The color of hex digits typed: six, or three, each doubled.
fn hex(digits: &str) -> Option<Rgb> {
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let digits = match digits.len() {
        3 => digits.chars().flat_map(|c| [c, c]).collect(),
        6 => digits.to_owned(),
        _ => return None,
    };
    let channel = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
    Some((channel(0)?, channel(2)?, channel(4)?))
}

/// What `token` colors here, in a line, Scramjet's meaning where scramjet-rs does not show it.
#[rustfmt::skip]
fn about(token: Token) -> &'static str {
    use Token as T;
    match token {
        T::Accent => "The main accent: the spinner, a selected row's mark, a sent prompt's > or card, the banner's name, a question's title, a path.",
        T::Border => "Borders: the rule under lists and dialogs, this editor's too, and around a question the model asks.",
        T::BorderAccent => "Highlighted borders: compactions in /tree.",
        T::BorderMuted => "Quiet borders: the rails beside reasoning, a finished call in the margin look and the rule above a prompt; the card banner's.",
        T::Success => "Success: calls and subagents that went well, their rail, label or card, the current session or model, models on.",
        T::Error => "Errors: failed calls, commands and subagents, a turn's error, a full context, what a list's key cannot do.",
        T::Warning => "Warnings: retries, notices, running calls and subagents, a filling context, labels and named sessions, a read's lines.",
        T::Muted => "Secondary text: the status line, notes such as Took 1.4s, hints, next steps.",
        T::Dim => "Faint text: the footer, the banner's keys and lists, the tree lines in lists, models switched off.",
        T::Text => "Text: replies, the rail beside them in the rails look, and everything without a color of its own.",
        T::ThinkingText => "The reasoning a model shows.",
        T::SelectedBg => "Behind the selected row in /resume and /tree.",
        T::UserMessageBg => "Behind your prompts, in the panels look.",
        T::UserMessageText => "Your prompts once sent.",
        T::CustomMessageBg => "Behind compaction and branch summaries and what a command or skill sent.",
        T::CustomMessageText => "Compaction and branch summaries, and what a command or skill sent.",
        T::CustomMessageLabel => "The labels of compaction and branch summaries and of what a command or skill sent: [compaction].",
        T::ToolPendingBg => "Behind a call while it runs, in the panels look.",
        T::ToolSuccessBg => "Behind a call that went well, in the panels look.",
        T::ToolErrorBg => "Behind a call that failed, in the panels look.",
        T::ToolTitle => "A subagent's name, and a call's tool.",
        T::ToolOutput => "What a call returned, under it.",
        T::MdHeading => "Headings in replies, in lists such as /settings, and the banner's.",
        T::MdLink => "A link's text in replies.",
        T::MdLinkUrl => "A link's address, after its text.",
        T::MdCode => "Code in a line of text.",
        T::MdCodeBlock => "A code block where it is not highlighted.",
        T::MdCodeBlockBorder => "The fence lines around a code block.",
        T::MdQuote => "Quoted text in replies.",
        T::MdQuoteBorder => "The bar before quoted text.",
        T::MdHr => "Horizontal rules in replies.",
        T::MdListBullet => "List bullets and numbers.",
        T::ToolDiffAdded => "Added lines in a diff.",
        T::ToolDiffRemoved => "Removed lines in a diff.",
        T::ToolDiffContext => "The unchanged lines around a diff's changes.",
        T::SyntaxComment => "Comments in highlighted code, and a diff's headers.",
        T::SyntaxKeyword => "Keywords in highlighted code.",
        T::SyntaxFunction => "Function names in highlighted code.",
        T::SyntaxVariable => "Variables, parameters and keys in highlighted code.",
        T::SyntaxString => "Strings in highlighted code.",
        T::SyntaxNumber => "Numbers, and values such as true, in highlighted code.",
        T::SyntaxType => "Types and built-ins in highlighted code.",
        T::SyntaxOperator => "Operators in Scramjet 1's highlighted code; Scramjet leaves them plain.",
        T::SyntaxPunctuation => "Punctuation in Scramjet 1's highlighted code; Scramjet leaves it plain.",
        T::ThinkingOff => "The rules above and below the prompt with thinking off, or for a model that does not reason.",
        T::ThinkingMinimal => "The rules above and below the prompt at minimal thinking.",
        T::ThinkingLow => "The rules above and below the prompt at low thinking.",
        T::ThinkingMedium => "The rules above and below the prompt at medium thinking.",
        T::ThinkingHigh => "The rules above and below the prompt at high thinking.",
        T::ThinkingXhigh => "The rules above and below the prompt at extra high and max thinking.",
        T::BashMode => "Commands you run with !: the prompt's rules while it starts with !, the rules around their output and the command's line.",
        T::SpellcheckError => "Misspelled words in the prompt, in Scramjet 1; Scramjet does not check spelling yet.",
    }
}

/// The style of the prompt's rules that `token` colors, if it colors them.
fn prompt_rule(token: Token) -> Option<style::Style> {
    use Token as T;
    Some(match token {
        T::ThinkingOff => style::PROMPT_OFF,
        T::ThinkingMinimal => style::PROMPT_MINIMAL,
        T::ThinkingLow => style::PROMPT_LOW,
        T::ThinkingMedium => style::PROMPT_MEDIUM,
        T::ThinkingHigh => style::PROMPT_HIGH,
        T::ThinkingXhigh => style::PROMPT_XHIGH,
        T::BashMode => style::PROMPT_COMMAND,
        _ => return None,
    })
}

/// A block of `color`, as the terminal shows it.
fn swatch((r, g, b): Rgb) -> String {
    let color = Color::Rgb(r, g, b).foreground(Mode::detect());
    format!("\x1b[{}m████{RESET}", color.unwrap_or_default())
}

/// A sample session with every element the theme colors, in parts as the screen keeps a
/// conversation: a turn that thinks, runs a failing command, edits, runs it again and replies
/// in markdown, a command the user ran, a compaction and a notice.
pub(super) fn sample() -> Vec<Vec<Event>> {
    let start = Instant::now();
    let after = |seconds: f64| start + Duration::from_secs_f64(seconds);
    let reasoning = "**Looking at the splitter**\n\nThe test expects runs of spaces to collapse, \
                     so `split(' ')` must be the problem.\n\n";
    let failed = "test tests::splits_on_spaces ... FAILED\nassertion `left == right` failed\n\n\
                  Command exited with code 101";
    let diff = " 1 /// Splits `text` into words.\n 2 pub fn words(text: &str) -> Vec<&str> {\n\
                -3     text.split(' ').collect()\n+3     text.split_whitespace().collect()\n 4 }\n";
    let passed = "running 1 test\n.\ntest result: ok. 1 passed; 0 failed";
    let reply = "Fixed: `words` split on **every** space, so `\"a b  c\"` gave an *empty* word.\n\n\
                 ## What changed\n\n\
                 - `src/lib.rs` calls [split_whitespace](https://doc.rust-lang.org/std/primitive.str.html), \
                 which also skips tabs.\n\
                 - The test `splits_on_spaces` passes.\n\n\
                 ```rust\n/// Splits `text` into words.\npub fn words(text: &str) -> Vec<&str> {\n    \
                 text.split_whitespace().collect()\n}\n\n#[test]\nfn splits_on_spaces() {\n    \
                 assert_eq!(words(\"a b  c\").len(), 3);\n}\n```\n\n\
                 What `words(\"a b  c\")` gives:\n\n\
                 ```\nbefore: [\"a\", \"b\", \"\", \"c\"]\nafter:  [\"a\", \"b\", \"c\"]\n```\n\n\
                 ---\n\n\
                 > Leading and trailing spaces are dropped too.";
    let call = |name: &str, summary: &str| Event::ToolCall(name.into(), summary.into(), None);
    let turn = vec![
        Event::UserPrompt("The words test fails. Fix it.".into()),
        Event::Progress(StreamProgress::Reasoning(reasoning.into())),
        call("bash", "cargo test -q"),
        Event::ToolRunning(after(0.0)),
        Event::ToolResult("bash".into(), failed.into(), None, true, after(1.4)),
        call("edit", "src/lib.rs"),
        Event::ToolRunning(after(1.5)),
        Event::ToolResult(
            "edit".into(),
            "Successfully replaced 1 block(s) in src/lib.rs.".into(),
            Some(ToolDetail::Diff(diff.into())),
            false,
            after(1.5),
        ),
        call("bash", "cargo test -q"),
        Event::ToolRunning(after(1.6)),
        Event::ToolResult("bash".into(), passed.into(), None, false, after(2.4)),
        Event::Progress(StreamProgress::Text(reply.into())),
        Event::Assistant(reply.into()),
    ];
    let command = UserCommand {
        command: "git status --short".into(),
        include: true,
        output: " M src/lib.rs\n".into(),
        ending: Ending::Done,
    };
    let compaction = Compaction {
        tokens_before: 48_200,
        kept_items: 6,
        summary: "The words test failed: `words` split on **single** spaces. It splits on any \
                  whitespace now, and the test passes."
            .into(),
    };
    let notice = "/fix is waiting for you: it asked a question. Reply to continue.";
    let running = vec![
        Event::UserPrompt("Yes, and run clippy too.".into()),
        call("bash", "cargo clippy -q"),
        Event::ToolRunning(after(3.0)),
        Event::ToolOutput("    Checking words v0.1.0 (/home/me/words)".into()),
    ];
    vec![
        turn,
        vec![
            Event::CommandStarted(command.command.clone(), true),
            Event::CommandResult(command),
        ],
        vec![Event::Compacted(compaction, None)],
        vec![Event::Notice(notice.into())],
        running,
    ]
}

#[cfg(test)]
mod tests;
