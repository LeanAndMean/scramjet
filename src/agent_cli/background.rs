//! The terminal's own colors: its background, which the full screen asks each time it is shown,
//! as it answers OSC 11, else as `COLORFGBG` or Apple's Terminal says, as Scramjet decides it;
//! and its text color and 16 colors, as it answers OSC 10 and OSC 4, which Scramjet does not
//! ask and `/settings` asks as its themes open, for the theme editor.

use super::palette::Rgb;
use super::theme::Color;
use std::sync::{Mutex, PoisonError};

/// What the terminal is asked: its background, its text color and each of its 16 colors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Asked {
    Background,
    Foreground,
    Palette(u8),
}

/// The question for the background; the answers come in with the keys (`Key::Answer`).
pub(super) const BACKGROUND_QUESTION: &str = "\x1b]11;?\x1b\\";

/// The questions for the text color and the 16 colors, each on its own, as not every terminal
/// takes several colors in one OSC 4.
pub(super) fn color_questions() -> String {
    let palette = (0..16).map(|index| format!("\x1b]4;{index};?\x1b\\"));
    std::iter::once("\x1b]10;?\x1b\\".to_owned())
        .chain(palette)
        .collect()
}

/// The terminal's colors, as far as it answered.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Answers {
    background: Option<Rgb>,
    foreground: Option<Rgb>,
    palette: [Option<Rgb>; 16],
}

static ANSWERED: Mutex<Answers> = Mutex::new(Answers {
    background: None,
    foreground: None,
    palette: [None; 16],
});

/// Keeps the terminal's answer, the latest replacing any before it.
pub(super) fn answered(asked: Asked, rgb: Rgb) {
    ANSWERED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .set(asked, rgb);
}

/// The terminal's colors as it answered.
pub(super) fn answers() -> Answers {
    *ANSWERED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The terminal's background as it answered, else as the environment says; `None` when
/// nothing says.
pub(super) fn terminal() -> Option<Rgb> {
    let var = |name| std::env::var(name).unwrap_or_default();
    (answers().background).or_else(|| from_environment(&var("COLORFGBG"), &var("TERM_PROGRAM")))
}

impl Answers {
    /// The terminal answered its text color and all its 16 colors.
    pub(super) fn has_colors(&self) -> bool {
        self.foreground.is_some() && self.palette.iter().all(Option::is_some)
    }

    fn set(&mut self, asked: Asked, rgb: Rgb) {
        let slot = match asked {
            Asked::Background => &mut self.background,
            Asked::Foreground => &mut self.foreground,
            Asked::Palette(index) => &mut self.palette[usize::from(index)],
        };
        *slot = Some(rgb);
    }

    /// The exact color the terminal shows `color` in, as it answered: one of its 16 colors,
    /// another of its 256 as xterm's, which terminals rarely change, or faint text halfway from
    /// its text color to its background, as terminals dim it toward the background or black.
    /// `None` for its own text color and background, which a theme leaves to the terminal, and
    /// what it did not answer.
    pub(super) fn shown(&self, color: Color) -> Option<Rgb> {
        match color {
            Color::Rgb(r, g, b) => Some((r, g, b)),
            Color::Index(index @ 0..16) => self.palette[usize::from(index)],
            Color::Index(index) => Some(xterm(index)),
            Color::Faint => {
                let ((r1, g1, b1), (r2, g2, b2)) = (self.foreground?, self.background?);
                let half = |a: u8, b: u8| ((u16::from(a) + u16::from(b)).div_ceil(2)) as u8;
                Some((half(r1, r2), half(g1, g2), half(b1, b2)))
            }
            Color::Default => None,
        }
    }
}

/// The question an OSC answer's text, after `ESC ]`, answers, and the color it names.
pub(super) fn answer(text: &str) -> Option<(Asked, Rgb)> {
    let (asked, color) = match text.split_once(';')? {
        ("11", color) => (Asked::Background, color),
        ("10", color) => (Asked::Foreground, color),
        ("4", rest) => {
            let (index, color) = rest.split_once(';')?;
            let index = index.parse::<u8>().ok().filter(|&index| index < 16)?;
            (Asked::Palette(index), color)
        }
        _ => return None,
    };
    Some((asked, parse(color)?))
}

/// `COLORFGBG`'s last field, the background's index among xterm's 256 colors, in xterm's own
/// colors, as the terminal's palette is not known; else white for Apple's Terminal.
fn from_environment(colorfgbg: &str, program: &str) -> Option<Rgb> {
    let index = (colorfgbg.rsplit_once(';')).and_then(|(_, last)| last.parse::<u8>().ok());
    match index {
        Some(index) => Some(xterm(index)),
        None => (program == "Apple_Terminal").then_some((255, 255, 255)),
    }
}

/// The color of xterm's 256-color `index`, as Scramjet takes it.
fn xterm(index: u8) -> Rgb {
    const BASIC: [Rgb; 16] = [
        (0, 0, 0),
        (128, 0, 0),
        (0, 128, 0),
        (128, 128, 0),
        (0, 0, 128),
        (128, 0, 128),
        (0, 128, 128),
        (192, 192, 192),
        (128, 128, 128),
        (255, 0, 0),
        (0, 255, 0),
        (255, 255, 0),
        (0, 0, 255),
        (255, 0, 255),
        (0, 255, 255),
        (255, 255, 255),
    ];
    let level = |step: u8| if step == 0 { 0 } else { 55 + step * 40 };
    match index {
        0..16 => BASIC[usize::from(index)],
        16..232 => {
            let cube = index - 16;
            (level(cube / 36), level(cube / 6 % 6), level(cube % 6))
        }
        _ => {
            let gray = 8 + (index - 232) * 10;
            (gray, gray, gray)
        }
    }
}

/// The color an answer names after its question's number: `rgb:R/G/B`, each 1 to 4 hex digits,
/// or `#` and 3, 6, 9 or 12 of them.
fn parse(text: &str) -> Option<Rgb> {
    let channels: Vec<&str> = match (text.strip_prefix("rgb:"), text.strip_prefix('#')) {
        (Some(rgb), _) => rgb.split('/').collect(),
        (_, Some(hash)) if matches!(hash.len(), 3 | 6 | 9 | 12) && hash.is_ascii() => {
            let length = hash.len() / 3;
            (0..3).map(|at| &hash[at * length..][..length]).collect()
        }
        _ => return None,
    };
    let scaled = |digits: &str| {
        let fits = (1..=4).contains(&digits.len()) && digits.chars().all(|c| c.is_ascii_hexdigit());
        let value = u32::from_str_radix(digits, 16).ok().filter(|_| fits)?;
        let most = (1u32 << (4 * digits.len())) - 1;
        Some(((value * 255 + most / 2) / most) as u8)
    };
    match channels[..] {
        [r, g, b] => Some((scaled(r)?, scaled(g)?, scaled(b)?)),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
