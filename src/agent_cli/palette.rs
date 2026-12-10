//! The theme editor's colors: OKLCH, a perceptual space in which lightness and chroma stay as
//! they are while the hue turns; contrast as WCAG 2's ratio; the harmonies, scored on hue; and a
//! whole theme made from a few main colors, every role's contrast with the main background
//! within its kind's band.

use super::theme::{TOKENS, Token};

pub(super) type Rgb = (u8, u8, u8);

/// A color in OKLCH: lightness from 0 to 1, chroma from 0 (gray), hue in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Oklch {
    pub(super) l: f64,
    pub(super) c: f64,
    pub(super) h: f64,
}

fn linear(channel: u8) -> f64 {
    let c = channel as f64 / 255.0;
    match c <= 0.04045 {
        true => c / 12.92,
        false => ((c + 0.055) / 1.055).powf(2.4),
    }
}

fn encoded(value: f64) -> u8 {
    let v = value.clamp(0.0, 1.0);
    let c = match v <= 0.0031308 {
        true => 12.92 * v,
        false => 1.055 * v.powf(1.0 / 2.4) - 0.055,
    };
    (c * 255.0).round() as u8
}

impl Oklch {
    pub(super) fn of((r, g, b): Rgb) -> Self {
        let (r, g, b) = (linear(r), linear(g), linear(b));
        let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
        let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
        let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
        let a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
        let b = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;
        Self {
            l: 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
            c: a.hypot(b),
            h: b.atan2(a).to_degrees().rem_euclid(360.0),
        }
    }

    fn linear(self) -> [f64; 3] {
        let (a, b) = (
            self.c * self.h.to_radians().cos(),
            self.c * self.h.to_radians().sin(),
        );
        let l = (self.l + 0.3963377774 * a + 0.2158037573 * b).powi(3);
        let m = (self.l - 0.1055613458 * a - 0.0638541728 * b).powi(3);
        let s = (self.l - 0.0894841775 * a - 1.2914855480 * b).powi(3);
        [
            4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
            -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
            -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
        ]
    }

    /// As a screen shows it, in sRGB: with less chroma where there is too much for its
    /// lightness and hue.
    pub(super) fn rgb(self) -> Rgb {
        let fits = |color: Oklch| {
            (color.linear().iter()).all(|&value| (-1e-4..=1.0 + 1e-4).contains(&value))
        };
        let mut color = Oklch {
            l: self.l.clamp(0.0, 1.0),
            c: self.c.max(0.0),
            ..self
        };
        if !fits(color) {
            let (mut low, mut high) = (0.0, color.c);
            for _ in 0..24 {
                let middle = (low + high) / 2.0;
                match fits(Oklch { c: middle, ..color }) {
                    true => low = middle,
                    false => high = middle,
                }
            }
            color.c = low;
        }
        let [r, g, b] = color.linear();
        (encoded(r), encoded(g), encoded(b))
    }
}

/// WCAG 2's relative luminance.
pub(super) fn luminance((r, g, b): Rgb) -> f64 {
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/// WCAG 2's contrast ratio, from 1 (none) to 21 (black on white).
pub(super) fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn lab(color: Oklch) -> [f64; 3] {
    let h = color.h.to_radians();
    [color.l, color.c * h.cos(), color.c * h.sin()]
}

/// The color `share` of the way from `a` to `b` (0 to 1), blended directly in OKLab.
pub(super) fn mix(a: Rgb, b: Rgb, share: f64) -> Rgb {
    let (a, b) = (lab(Oklch::of(a)), lab(Oklch::of(b)));
    let [l, x, y] = [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * share);
    let h = y.atan2(x).to_degrees().rem_euclid(360.0);
    Oklch {
        l,
        c: x.hypot(y),
        h,
    }
    .rgb()
}

/// How far apart two colors look: their distance in OKLab, where about 0.02 is just noticeable.
pub(super) fn distance(a: Rgb, b: Rgb) -> f64 {
    let (a, b) = (lab(Oklch::of(a)), lab(Oklch::of(b)));
    (a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum::<f64>()).sqrt()
}

/// The turn from hue `from` to hue `to`, the shorter way round: from -180 to 180 degrees.
fn turn(from: f64, to: f64) -> f64 {
    let turn = (to - from).rem_euclid(360.0);
    if turn > 180.0 { turn - 360.0 } else { turn }
}

/// A hue's everyday name, as OKLCH places the named colors: dark cyan is teal and dark magenta
/// purple; `gray` with hardly any chroma.
pub(super) fn hue_name(color: Oklch) -> &'static str {
    const NAMES: [(f64, &str); 12] = [
        (15.0, "pink"),
        (45.0, "red"),
        (70.0, "orange"),
        (100.0, "amber"),
        (125.0, "yellow"),
        (140.0, "lime"),
        (175.0, "green"),
        (215.0, "cyan"),
        (245.0, "azure"),
        (280.0, "blue"),
        (315.0, "violet"),
        (340.0, "magenta"),
    ];
    if color.c < 0.03 {
        return "gray";
    }
    let name = (NAMES.iter())
        .find(|(end, _)| color.h < *end)
        .map_or("pink", |(_, name)| name);
    match name {
        "cyan" if color.l < 0.6 => "teal",
        "magenta" if color.l < 0.55 => "purple",
        name => name,
    }
}

/// Main colors that go together by where their hues are on the wheel, as artists' color
/// schemes do.
pub(super) struct Harmony {
    pub(super) name: &'static str,
    /// Its hues, in degrees from the first.
    offsets: &'static [f64],
    /// What it is, in one plain line.
    pub(super) about: &'static str,
}

impl Harmony {
    pub(super) fn count(&self) -> usize {
        self.offsets.len()
    }
}

/// The harmonies, by how many main colors they have.
pub(super) const HARMONIES: [Harmony; 11] = [
    Harmony {
        name: "monochrome",
        offsets: &[0.0],
        about: "One hue in several shades: calm and unified.",
    },
    Harmony {
        name: "complementary",
        offsets: &[0.0, 180.0],
        about: "Two hues from opposite sides of the wheel: bold, each makes the other stand out.",
    },
    Harmony {
        name: "analogous",
        offsets: &[0.0, 30.0],
        about: "Two neighboring hues: gentle and close.",
    },
    Harmony {
        name: "triadic",
        offsets: &[0.0, 120.0, 240.0],
        about: "Three hues evenly around the wheel: lively and balanced.",
    },
    Harmony {
        name: "split-complementary",
        offsets: &[0.0, 150.0, 210.0],
        about: "One hue and the two beside its opposite: contrast, with less tension than two \
                opposites.",
    },
    Harmony {
        name: "analogous",
        offsets: &[-30.0, 0.0, 30.0],
        about: "Three neighboring hues: smooth, like a gradient.",
    },
    Harmony {
        name: "square",
        offsets: &[0.0, 90.0, 180.0, 270.0],
        about: "Four hues evenly around the wheel: rich and playful.",
    },
    Harmony {
        name: "rectangle",
        offsets: &[0.0, 60.0, 180.0, 240.0],
        about: "Two pairs of opposite hues: varied, one pair warmer than the other.",
    },
    Harmony {
        name: "analogous",
        offsets: &[-45.0, -15.0, 15.0, 45.0],
        about: "Four neighboring hues across a quarter of the wheel: smooth and warm or cool.",
    },
    Harmony {
        name: "pentagon",
        offsets: &[0.0, 72.0, 144.0, 216.0, 288.0],
        about: "Five hues evenly around the wheel: colorful, each one distinct.",
    },
    Harmony {
        name: "analogous",
        offsets: &[-60.0, -30.0, 0.0, 30.0, 60.0],
        about: "Five neighboring hues across a third of the wheel: a rainbow's slice.",
    },
];

/// The harmonies with `count` main colors, as indices into `HARMONIES`.
pub(super) fn harmonies(count: usize) -> Vec<usize> {
    (0..HARMONIES.len())
        .filter(|&index| HARMONIES[index].count() == count)
        .collect()
}

/// How far a hue may be from one of a harmony's own and still be in it: each is a sector.
pub(super) const SECTOR: f64 = 10.0;
/// How far outside its sector a hue is, on average, when the harmony's score is 0.
const MISS: f64 = 60.0;

/// How main colors fit a harmony.
#[derive(Debug, PartialEq)]
pub(super) struct Fit {
    /// How far the harmony's hues are turned around the wheel.
    pub(super) rotation: f64,
    /// Each color's place among the harmony's hues.
    pub(super) places: Vec<usize>,
    /// From 0 to 1, when every color is in its sector.
    pub(super) score: f64,
}

/// Every way to give each of `count` colors a place of its own among `places`.
fn arrangements(count: usize, places: usize) -> Vec<Vec<usize>> {
    let mut all: Vec<Vec<usize>> = vec![Vec::new()];
    for _ in 0..count {
        let mut longer = Vec::new();
        for taken in &all {
            for place in (0..places).filter(|place| !taken.contains(place)) {
                longer.push([taken.as_slice(), &[place]].concat());
            }
        }
        all = longer;
    }
    all
}

/// How well `hues`, each with its weight, fit the harmony at `offsets`, turned as best fits
/// them or as `rotation` gives, each in a place of its own. A hue counts by how far it is outside
/// its sector, by its weight; among turns that fit as well, the one nearest each sector's middle.
pub(super) fn fit(hues: &[(f64, f64)], offsets: &[f64], rotation: Option<f64>) -> Fit {
    let mut arrangements = arrangements(hues.len(), offsets.len());
    let cost = |rotation: f64, places: &[usize]| -> (f64, f64) {
        (hues.iter().zip(places)).fold((0.0, 0.0), |(miss, off), (&(hue, weight), &place)| {
            let away = turn(hue, rotation + offsets[place]).abs();
            let outside = (away - SECTOR).max(0.0);
            (
                miss + weight * outside * outside,
                off + weight * away * away,
            )
        })
    };
    let search = |best: &mut (f64, f64, usize), rotations: &mut dyn Iterator<Item = f64>| {
        for rotation in rotations {
            for (index, places) in arrangements.iter().enumerate() {
                let (miss, off) = cost(rotation, places);
                let total = miss + 1e-4 * off;
                if total < best.0 {
                    *best = (total, rotation, index);
                }
            }
        }
    };
    let mut best = (f64::INFINITY, 0.0, 0);
    match rotation {
        Some(rotation) => search(&mut best, &mut std::iter::once(rotation)),
        None => {
            search(&mut best, &mut (0..360).map(f64::from));
            let around = best.1;
            let near = (-20..=20).map(|step| around + f64::from(step) * 0.05);
            search(&mut best, &mut near.into_iter());
        }
    }
    let places = arrangements.swap_remove(best.2);
    let weight: f64 = hues.iter().map(|&(_, weight)| weight).sum();
    let (miss, _) = cost(best.1, &places);
    let score = match weight <= 1e-9 {
        true => 1.0,
        false => 1.0 - ((miss / weight).sqrt() / MISS).min(1.0),
    };
    Fit {
        rotation: best.1.rem_euclid(360.0),
        places,
        score,
    }
}

/// A seeded generator of numbers that look random, SplitMix64's.
pub(super) struct Rng(u64);

impl Rng {
    pub(super) fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    /// From 0 to 1.
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.unit()
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for index in (1..items.len()).rev() {
            items.swap(index, (self.next() % (index as u64 + 1)) as usize);
        }
    }
}

/// How far from its harmony's own a rolled hue may land: at times past its sector, which a
/// step toward the harmony mends.
const JITTER: f64 = 16.0;

/// One of a theme's main colors: its hue and chroma, and where its contrast is in the
/// accents' band, from 0 (the least) to 1.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Main {
    pub(super) hue: f64,
    pub(super) chroma: f64,
    pub(super) lift: f64,
}

/// What the user made of a role: lit as its kind is from another main color than its own, out
/// of any meaning's hue range, or an exact color; or the color the theme the draft started
/// from had, made lighter or darker with the contrast and the background, until the color it
/// would follow changes in hue or chroma (`Draft::carry`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Pick {
    Follow(usize),
    Exact(Rgb),
    Kept(Rgb),
}

/// The main background a theme is lit on: dark or light, tinted toward the first main color,
/// the terminal's own, which the theme leaves to the terminal, or an exact one of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Background {
    Dark,
    Light,
    Terminal(Rgb),
    Own(Rgb),
}

/// What the theme editor makes a theme from: its main colors in a harmony, its main
/// background, how much contrast, and what the user picked for single roles.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Draft {
    /// An index into `HARMONIES`, with as many hues as there are main colors.
    pub(super) harmony: usize,
    pub(super) mains: Vec<Main>,
    pub(super) background: Background,
    /// A dark or light background's place in its range of lightness, from 0 (the darkest), and
    /// how much of the first main color's hue it has, from 0 (gray) to 1.
    pub(super) depth: f64,
    pub(super) tint: f64,
    /// Steps of contrast above or below each band's middle.
    pub(super) contrast: i32,
    /// Steps of the main background's lightness above or below the one it has without them.
    pub(super) lightness: i32,
    /// Each token's pick, in `TOKENS`' order; `None` follows its own source.
    pub(super) picks: Vec<Option<Pick>>,
}

/// The highest step of contrast either way, at which every role is at its band's edge.
pub(super) const CONTRAST_STEPS: i32 = 3;

/// The highest step of the background's lightness either way, at which it reaches the lightest
/// or darkest a dark or light background goes (`LIGHTNESS`).
pub(super) const LIGHTNESS_STEPS: i32 = 3;

/// The OKLCH lightness a dark and a light background stay within when stepped, where every
/// role still reaches the bottom of its contrast band.
const LIGHTNESS: [(f64, f64); 2] = [(0.06, 0.30), (0.88, 1.0)];

/// What a role is drawn as: its contrast band and how much chroma it has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    Text,
    /// Secondary text: notes, reasoning, tool output, quotes.
    Secondary,
    /// Dim text: comments, link addresses.
    Dim,
    /// Rules and quiet borders.
    Faint,
    Accent,
    /// Blocks' backgrounds under text.
    Block,
}

impl Kind {
    /// The WCAG 2 contrast ratios with the main background it stays between: readable, and
    /// not harsh.
    pub(super) fn band(self) -> (f64, f64) {
        match self {
            Self::Text => (8.0, 16.0),
            Self::Secondary => (4.8, 8.0),
            Self::Dim => (3.8, 6.0),
            Self::Faint => (2.0, 3.6),
            Self::Accent => (4.5, 11.0),
            Self::Block => (1.05, 1.3),
        }
    }

    /// The chroma it has at most, tinted toward its main color; accents have their main's.
    fn chroma(self) -> f64 {
        match self {
            Self::Text => 0.012,
            Self::Secondary => 0.022,
            Self::Dim | Self::Faint => 0.03,
            Self::Block => 0.035,
            Self::Accent => f64::INFINITY,
        }
    }
}

/// Colors with a meaning, which keep their hue ranges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Meaning {
    Success,
    Error,
    Warning,
}

impl Meaning {
    /// Its hues, in OKLCH degrees.
    fn range(self) -> (f64, f64) {
        match self {
            Self::Error => (10.0, 40.0),
            Self::Warning => (65.0, 100.0),
            Self::Success => (130.0, 165.0),
        }
    }

    /// Its hues and what they mean, in plain words.
    pub(super) fn words(self) -> &'static str {
        match self {
            Self::Error => "red, for errors",
            Self::Warning => "amber, for warnings",
            Self::Success => "green, for success",
        }
    }

    /// Its hue: of the hues in its range, the one nearest a main color's, which is that main
    /// color's own when one is in the range.
    fn hue(self, mains: &[Main]) -> f64 {
        let (from, to) = self.range();
        let nearest = |hue: f64| match hue >= from && hue <= to {
            true => (hue, 0.0),
            false => {
                let (before, after) = (turn(hue, from).abs(), turn(hue, to).abs());
                if before <= after {
                    (from, before)
                } else {
                    (to, after)
                }
            }
        };
        (mains.iter())
            .map(|main| nearest(main.hue))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or((from + to) / 2.0, |(hue, _)| hue)
    }
}

/// Where a role takes its hue and chroma from: a slot of the main colors, the first ones each
/// a main color in turn and the later ones each a shade of one, or a meaning.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Source {
    Main(usize),
    Meaning(Meaning),
}

/// How the later slots change a main color: a turn of its place in the band (folded back at
/// its ends) and a factor of its chroma, so that one main color gives several accents.
const SHADES: [(f64, f64); 6] = [
    (0.0, 1.0),
    (0.35, 0.7),
    (-0.3, 1.15),
    (0.6, 0.5),
    (-0.5, 0.85),
    (0.2, 0.4),
];

/// Each token's kind, source and, but for accents of a main color, which use its `lift`, its
/// place in its kind's band.
fn role(token: Token) -> (Kind, Source, f64) {
    use Kind as K;
    use Meaning as M;
    use Token as T;
    let main = Source::Main;
    match token {
        T::Accent
        | T::BorderAccent
        | T::MdCode
        | T::MdListBullet
        | T::SyntaxType
        | T::ThinkingMedium => (K::Accent, main(0), 0.0),
        T::Border | T::MdLink | T::MdQuoteBorder | T::SyntaxKeyword | T::ThinkingLow => {
            (K::Accent, main(1), 0.0)
        }
        T::MdHeading | T::SyntaxFunction | T::CustomMessageLabel | T::ThinkingXhigh => {
            (K::Accent, main(2), 0.0)
        }
        T::SyntaxVariable | T::ThinkingHigh => (K::Accent, main(3), 0.0),
        T::SyntaxString => (K::Accent, main(4), 0.0),
        T::SyntaxNumber | T::SyntaxOperator => (K::Accent, main(5), 0.0),
        T::Success | T::ToolDiffAdded | T::BashMode => {
            (K::Accent, Source::Meaning(M::Success), 0.5)
        }
        T::Error | T::ToolDiffRemoved | T::SpellcheckError => {
            (K::Accent, Source::Meaning(M::Error), 0.5)
        }
        T::Warning => (K::Accent, Source::Meaning(M::Warning), 0.5),
        T::Text | T::UserMessageText | T::CustomMessageText | T::ToolTitle | T::MdCodeBlock => {
            (K::Text, main(0), 0.5)
        }
        T::Muted | T::ThinkingText | T::ToolOutput | T::MdQuote | T::ToolDiffContext => {
            (K::Secondary, main(0), 0.5)
        }
        T::Dim | T::SyntaxComment | T::SyntaxPunctuation | T::ThinkingMinimal => {
            (K::Dim, main(0), 0.5)
        }
        T::MdLinkUrl => (K::Dim, main(1), 0.5),
        T::BorderMuted | T::MdCodeBlockBorder | T::MdHr | T::ThinkingOff => {
            (K::Faint, main(0), 0.5)
        }
        T::UserMessageBg => (K::Block, main(0), 0.6),
        T::ToolPendingBg => (K::Block, main(0), 0.3),
        T::SelectedBg => (K::Block, main(1), 0.8),
        T::CustomMessageBg => (K::Block, main(2), 0.5),
        T::ToolSuccessBg => (K::Block, Source::Meaning(M::Success), 0.45),
        T::ToolErrorBg => (K::Block, Source::Meaning(M::Error), 0.45),
    }
}

/// What `token` is drawn as, and where it takes its color from unless a pick says otherwise.
pub(super) fn own(token: Token) -> (Kind, Source) {
    let (kind, source, _) = role(token);
    (kind, source)
}

/// `place` folded back into 0 to 1 at its ends.
fn folded(place: f64) -> f64 {
    let place = place.rem_euclid(2.0);
    if place > 1.0 { 2.0 - place } else { place }
}

/// A theme's colors: each token's, in `TOKENS`' order, and the main background they are lit
/// on, which the theme sets unless it is the terminal's own.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Built {
    pub(super) colors: Vec<Rgb>,
    pub(super) background: Rgb,
    pub(super) terminal: bool,
}

impl Built {
    pub(super) fn color(&self, token: Token) -> Rgb {
        self.colors[token as usize]
    }

    /// The main background the theme sets: none on the terminal's own.
    pub(super) fn own_background(&self) -> Option<Rgb> {
        (!self.terminal).then_some(self.background)
    }
}

impl Draft {
    /// A draft in `harmony`, its main colors and background rolled.
    pub(super) fn rolled(harmony: usize, background: Background, rng: &mut Rng) -> Self {
        let mut draft = Self {
            harmony,
            mains: Vec::new(),
            background,
            depth: 0.5,
            tint: 0.5,
            contrast: 0,
            lightness: 0,
            picks: vec![None; TOKENS.len()],
        };
        draft.roll(&[], rng);
        draft
    }

    /// A draft whose main colors are `accents` (1 to 5) as they are on `background`: each its
    /// hue and chroma, and its contrast's place in the accents' band, in the harmony of their
    /// count that they fit best.
    pub(super) fn of_accents(accents: &[Rgb], background: Background) -> Self {
        let choices = harmonies(accents.len());
        let mains = (accents.iter())
            .map(|&rgb| {
                let color = Oklch::of(rgb);
                Main {
                    hue: color.h,
                    chroma: color.c,
                    lift: 0.5,
                }
            })
            .collect();
        let mut draft = Self {
            harmony: choices[0],
            mains,
            background,
            depth: 0.5,
            tint: 0.5,
            contrast: 0,
            lightness: 0,
            picks: vec![None; TOKENS.len()],
        };
        let on = draft.build().background;
        let (low, high) = Kind::Accent.band();
        for (main, &rgb) in draft.mains.iter_mut().zip(accents) {
            let place = (contrast(rgb, on).ln() - low.ln()) / (high.ln() - low.ln());
            main.lift = place.clamp(0.0, 1.0);
        }
        let mut best = (f64::NEG_INFINITY, choices[0]);
        for harmony in choices {
            draft.harmony = harmony;
            let score = draft.fit(&[]).score;
            if score > best.0 {
                best = (score, harmony);
            }
        }
        draft.harmony = best.1;
        draft
    }

    /// Carries each role kept from the theme the draft started from through the change from
    /// `before`. Where the color it would follow changed only in contrast or background, its own
    /// is relit to a contrast changed by as much, with its hue and chroma; where that color
    /// changed in hue or chroma, the role follows it from now on. How many did.
    pub(super) fn carry(&mut self, before: &Draft) -> usize {
        let (was_on, now_on) = (before.build().background, self.build().background);
        let mut released = 0;
        for (at, &token) in TOKENS.iter().enumerate() {
            let Some(Pick::Kept(rgb)) = self.picks[at] else {
                continue;
            };
            let (kind, source, place) = role(token);
            let (hue, chroma, was) = before.aim(kind, source, place);
            let (now_hue, now_chroma, now) = self.aim(kind, source, place);
            if (hue, chroma) != (now_hue, now_chroma) {
                self.picks[at] = None;
                released += 1;
            } else if was != now || was_on != now_on {
                let color = Oklch::of(rgb);
                let wanted = contrast(rgb, was_on) * now / was;
                self.picks[at] = Some(Pick::Kept(lit(color.h, color.c, now_on, wanted)));
            }
        }
        released
    }

    /// The main colors' hues, each with its chroma as its weight, so that grays barely count.
    fn hues(&self) -> Vec<(f64, f64)> {
        (self.mains.iter())
            .map(|main| (main.hue, main.chroma))
            .collect()
    }

    /// How the main colors fit the harmony. Those `locked` marks anchor it: it is turned as
    /// best fits them, and the others go to the places left.
    pub(super) fn fit(&self, locked: &[bool]) -> Fit {
        let offsets = HARMONIES[self.harmony].offsets;
        let anchors: Vec<(f64, f64)> = (self.hues().into_iter().enumerate())
            .filter(|&(index, _)| locked.get(index) == Some(&true))
            .map(|(_, hue)| hue)
            .collect();
        let rotation = match anchors.is_empty() {
            true => None,
            false => Some(fit(&anchors, offsets, None).rotation),
        };
        fit(&self.hues(), offsets, rotation)
    }

    /// Rolls the main colors but those `locked` marks, each a hue of the harmony around the
    /// locked ones, with its chroma and contrast, and the main background's depth and tint.
    pub(super) fn roll(&mut self, locked: &[bool], rng: &mut Rng) {
        let offsets = HARMONIES[self.harmony].offsets;
        let count = offsets.len();
        let kept: Vec<usize> = (0..self.mains.len().min(count))
            .filter(|&index| locked.get(index) == Some(&true))
            .collect();
        let (rotation, taken) = match kept.is_empty() {
            true => (rng.between(0.0, 360.0), Vec::new()),
            false => {
                let hues: Vec<_> = (kept.iter())
                    .map(|&index| (self.mains[index].hue, self.mains[index].chroma))
                    .collect();
                let fit = fit(&hues, offsets, None);
                (fit.rotation, fit.places)
            }
        };
        let mut free: Vec<usize> = (0..count).filter(|place| !taken.contains(place)).collect();
        rng.shuffle(&mut free);
        let chroma = rng.between(0.07, 0.19);
        let mains = (0..count)
            .map(|index| match kept.contains(&index) {
                true => self.mains[index].clone(),
                false => {
                    let place = free.pop().expect("a place for each color not kept");
                    let hue = rotation + offsets[place] + rng.between(-JITTER, JITTER);
                    Main {
                        hue: hue.rem_euclid(360.0),
                        chroma: (chroma + rng.between(-0.03, 0.03)).clamp(0.04, 0.24),
                        lift: rng.unit(),
                    }
                }
            })
            .collect();
        self.mains = mains;
        self.depth = rng.unit();
        self.tint = rng.unit();
    }

    /// Turns each main color `locked` leaves free a step toward its hue in the harmony: a third
    /// of the way into its sector, at least 2 degrees, so that steps end in it. `false` when
    /// none had a step to take.
    pub(super) fn harmonize(&mut self, locked: &[bool]) -> bool {
        let offsets = HARMONIES[self.harmony].offsets;
        let fit = self.fit(locked);
        let mut moved = false;
        for (index, main) in self.mains.iter_mut().enumerate() {
            if locked.get(index) == Some(&true) {
                continue;
            }
            let off = turn(main.hue, fit.rotation + offsets[fit.places[index]]);
            let outside = off.abs() - SECTOR;
            if outside <= 1e-9 {
                continue;
            }
            let step = (outside / 3.0).max(2.0).min(outside);
            main.hue = (main.hue + step * off.signum()).rem_euclid(360.0);
            moved = true;
        }
        moved
    }

    /// The main background, then each token's color.
    pub(super) fn build(&self) -> Built {
        let first = &self.mains[0];
        let ((low, high), tint) = match self.background {
            Background::Light => ((0.955, 0.995), 0.02),
            Background::Dark => ((0.14, 0.23), 0.035),
            Background::Terminal(background) => {
                return self.built(self.stepped(background), self.lightness == 0);
            }
            Background::Own(background) => return self.built(self.stepped(background), false),
        };
        let background = Oklch {
            l: low + (high - low) * self.depth,
            c: tint * self.tint,
            h: first.hue,
        }
        .rgb();
        self.built(self.stepped(background), false)
    }

    /// `background` made lighter or darker by the steps of lightness, each a third of the way
    /// to the end of its range, with its hue and chroma.
    fn stepped(&self, background: Rgb) -> Rgb {
        if self.lightness == 0 {
            return background;
        }
        let color = Oklch::of(background);
        let (low, high) = LIGHTNESS[usize::from(!is_dark(background))];
        let end = match self.lightness > 0 {
            true => high.max(color.l),
            false => low.min(color.l),
        };
        let share = f64::from(self.lightness.abs()) / f64::from(LIGHTNESS_STEPS);
        Oklch {
            l: color.l + (end - color.l) * share,
            ..color
        }
        .rgb()
    }

    fn built(&self, background: Rgb, terminal: bool) -> Built {
        let colors = (TOKENS.iter())
            .map(|&token| self.color(token, background))
            .collect();
        Built {
            colors,
            background,
            terminal,
        }
    }

    /// The color of `slot` as an accent: what the editor shows for a main color.
    pub(super) fn accent(&self, slot: usize, background: Rgb) -> Rgb {
        self.lit(Kind::Accent, Source::Main(slot), 0.0, background)
    }

    fn color(&self, token: Token, background: Rgb) -> Rgb {
        let (kind, source, place) = role(token);
        match self.picks[token as usize] {
            None => self.lit(kind, source, place, background),
            Some(Pick::Follow(index)) => self.lit(kind, Source::Main(index), place, background),
            Some(Pick::Exact(rgb) | Pick::Kept(rgb)) => rgb,
        }
    }

    fn lit(&self, kind: Kind, source: Source, place: f64, background: Rgb) -> Rgb {
        let (hue, chroma, target) = self.aim(kind, source, place);
        lit(hue, chroma, background, target)
    }

    /// The hue, chroma and contrast with the main background a role is lit to.
    fn aim(&self, kind: Kind, source: Source, place: f64) -> (f64, f64, f64) {
        let count = self.mains.len();
        let mean = self.mains.iter().map(|main| main.chroma).sum::<f64>() / count as f64;
        let (hue, chroma, place) = match source {
            Source::Main(slot) => {
                let main = &self.mains[slot % count];
                let (turn, factor) = SHADES[(slot / count).min(SHADES.len() - 1)];
                match kind {
                    Kind::Accent => (main.hue, main.chroma * factor, folded(main.lift + turn)),
                    kind => (main.hue, kind.chroma().min(main.chroma), place),
                }
            }
            Source::Meaning(meaning) => {
                let chroma = match kind {
                    Kind::Accent => mean.max(0.13),
                    kind => kind.chroma(),
                };
                (meaning.hue(&self.mains), chroma, place)
            }
        };
        let place = (place + 0.15 * f64::from(self.contrast)).clamp(0.0, 1.0);
        let (low, high) = kind.band();
        let target = (low.ln() + (high.ln() - low.ln()) * place).exp();
        (hue, chroma, target)
    }
}

/// The color of `hue` and `chroma` whose contrast with `background` is nearest `target`: only
/// its lightness is chosen, lighter than a dark background or darker than a light one.
pub(super) fn lit(hue: f64, chroma: f64, background: Rgb, target: f64) -> Rgb {
    let dark = is_dark(background);
    let from = Oklch::of(background).l;
    let (mut low, mut high) = if dark { (from, 1.0) } else { (0.0, from) };
    let at = |l: f64| {
        Oklch {
            l,
            c: chroma,
            h: hue,
        }
        .rgb()
    };
    for _ in 0..32 {
        let middle = (low + high) / 2.0;
        match (contrast(at(middle), background) < target) == dark {
            true => low = middle,
            false => high = middle,
        }
    }
    // Of the two colors around the target, the one nearer it.
    let (low, high) = (at(low), at(high));
    let miss = |color| (contrast(color, background) / target).ln().abs();
    if miss(low) <= miss(high) { low } else { high }
}

/// Whether text on `background` is light: it is darker than the middle gray.
pub(super) fn is_dark(background: Rgb) -> bool {
    luminance(background) < 0.18
}

/// A contrast ratio in plain words, by where it is in `kind`'s band.
pub(super) fn contrast_words(ratio: f64, kind: Kind) -> &'static str {
    let (low, high) = kind.band();
    let place = (ratio.ln() - low.ln()) / (high.ln() - low.ln());
    match place {
        place if place < -0.02 => "too faint",
        place if place < 0.25 => "a bit faint",
        place if place <= 0.75 => "good",
        place if place <= 1.02 => "strong",
        _ => "harsh",
    }
}

/// How good a contrast ratio is for `kind`, from 0 (unreadable) to 1: best in the middle of its
/// band, a little less toward its ends, falling to 0 half a band below it and to 0.4 above it,
/// as harsh text tires the eyes but stays readable.
pub(super) fn contrast_quality(ratio: f64, kind: Kind) -> f64 {
    let (low, high) = kind.band();
    let place = (ratio.ln() - low.ln()) / (high.ln() - low.ln());
    match place {
        place if place < 0.25 => (0.7 + 1.2 * place.max(0.0) + 1.4 * place.min(0.0)).max(0.0),
        place if place <= 0.75 => 1.0,
        place if place <= 1.0 => 1.0 - 0.6 * (place - 0.75),
        place => (0.85 - 0.9 * (place - 1.0)).max(0.4),
    }
}

/// How good a harmony's score is, from 0 (scattered, at half or less) to 1 (cohesive).
pub(super) fn harmony_quality(score: f64) -> f64 {
    ((score - 0.5) / 0.4).clamp(0.0, 1.0)
}

/// The color that shows a `quality` from 0 to 1 on `background`: red for bad through amber to
/// green for good, each as readable as an accent.
pub(super) fn quality_color(quality: f64, background: Rgb) -> Rgb {
    let (low, high) = Kind::Accent.band();
    lit(
        25.0 + 120.0 * quality.clamp(0.0, 1.0),
        0.16,
        background,
        (low * high).sqrt(),
    )
}

#[cfg(test)]
mod tests;
