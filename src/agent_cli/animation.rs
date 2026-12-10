//! The status row's working animation (the `animation` setting): what moves in the status row
//! while the agent works, in the full screen and in line mode alike. Each keeps to the row's
//! room: the mark's cell and the space after it, or the text's own cells, the text always where
//! braille's is.

use super::style::{self, FADE, RESET, Style};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Animation {
    /// A dot lapping a racetrack: up through the space before what the agent does, along it,
    /// down the space after it and back.
    #[default]
    Orbit,
    /// Scramjet's braille spinner.
    Braille,
    /// A highlight sweeping across what the agent does, after Codex's.
    Shimmer,
    /// A dot falling down the mark, splashing, and a ripple spreading through the text.
    Drop,
    /// A faint tint filling the background behind what the agent does, then draining.
    Tide,
    /// A heartbeat line scrolling through the mark's cell and the space after it.
    Trace,
    /// Grains falling down the mark and piling up, the text glowing once it is full.
    Sand,
    /// A reverse-video caret walking through what the agent does, then blinking.
    Typing,
}

impl Animation {
    /// The default and the one `/settings` recommends.
    pub(super) const RECOMMENDED: Self = Self::Orbit;

    pub(super) const ALL: [Self; 8] = [
        Self::Orbit,
        Self::Braille,
        Self::Shimmer,
        Self::Drop,
        Self::Tide,
        Self::Trace,
        Self::Sand,
        Self::Typing,
    ];

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Braille => "braille",
            Self::Shimmer => "shimmer",
            Self::Orbit => "orbit",
            Self::Drop => "drop",
            Self::Tide => "tide",
            Self::Trace => "trace",
            Self::Sand => "sand",
            Self::Typing => "typing",
        }
    }

    pub(super) fn named(name: &str) -> Option<Self> {
        (Self::ALL.into_iter()).find(|animation| animation.name() == name)
    }

    /// How long each frame shows.
    fn every(self) -> Duration {
        Duration::from_millis(match self {
            Self::Braille => 80,
            Self::Shimmer => 60,
            Self::Orbit => 60,
            Self::Drop => 70,
            Self::Tide => 90,
            Self::Trace => 100,
            Self::Sand => 70,
            Self::Typing => 90,
        })
    }
}

static CHOSEN: AtomicU8 = AtomicU8::new(Animation::RECOMMENDED as u8);

/// Draws the status row with `animation` from now on.
pub(super) fn set(animation: Animation) {
    CHOSEN.store(animation as u8, Ordering::Relaxed);
}

fn chosen() -> Animation {
    Animation::ALL[CHOSEN.load(Ordering::Relaxed) as usize]
}

/// Counted from one start, so that the animation turns on evenly as the activity changes.
static SPUN: LazyLock<Instant> = LazyLock::new(Instant::now);

/// The status row while the agent works: the animation in `color` (the spinner's, or the
/// retrying one's) over its mark and `text`, which is in the status style and left in it. What
/// moves through the text moves through its first `head` characters, what the agent does.
pub(super) fn working(color: Style, text: &str, head: usize) -> String {
    drawn(chosen(), SPUN.elapsed(), color, text, head)
}

/// How long until the animation's next frame.
pub(super) fn next_frame() -> Duration {
    let every = chosen().every();
    let spun = SPUN.elapsed();
    every.saturating_sub(Duration::from_millis(
        (spun.as_millis() % every.as_millis()) as u64,
    ))
}

const BRAILLE: [char; 10] = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
/// A braille cell's dots, row by row from the top, in its left column and in its right one.
const LEFT: [u8; 4] = [0x01, 0x02, 0x04, 0x40];
const RIGHT: [u8; 4] = [0x08, 0x10, 0x20, 0x80];
/// How lit the shimmer's highlight is at each distance from its middle.
const BAND: [usize; 4] = [FULL, FULL, 3, 1];
/// The brightest step of a fade.
const FULL: usize = FADE - 1;

fn dots(bits: u8) -> char {
    char::from_u32(0x2800 + u32::from(bits)).unwrap_or(' ')
}

/// One cell of the row: the escape sequences of its style, and its character.
type Cell = (String, char);

/// How an animation colors what it lights.
#[derive(Clone, Copy)]
struct Paint {
    color: Style,
    /// In the spinner's own color, which fades and blends; in another, such as while a request
    /// waits to be retried, the animation moves in that color alone.
    own: bool,
}

impl Paint {
    fn mark(self, mark: char) -> Cell {
        (self.color.get().to_owned(), mark)
    }
    /// `step` of a fade from the muted color to the accent, or with `text` to the text's color.
    fn lit(self, text: bool, step: usize) -> String {
        match step {
            0 => style::STATUS.get().to_owned(),
            step if self.own => style::fade(text, step).to_owned(),
            step if 2 * step >= FADE => self.color.get().to_owned(),
            _ => style::STATUS.get().to_owned(),
        }
    }
}

/// `cells`, each style written only where it changes, left in the status style.
fn run(cells: impl IntoIterator<Item = Cell>) -> String {
    let mut shown = String::new();
    let mut last = None;
    for (style, c) in cells {
        if last.as_ref() != Some(&style) {
            shown += RESET;
            shown += &style;
            last = Some(style);
        }
        shown.push(c);
    }
    shown + RESET + style::STATUS.get()
}

/// `text`'s characters, each in the style `lit` gives its place.
fn lit_text(text: &[char], lit: impl Fn(usize) -> String) -> impl Iterator<Item = Cell> {
    text.iter().enumerate().map(move |(at, &c)| (lit(at), c))
}

fn blank() -> Cell {
    (style::STATUS.get().to_owned(), ' ')
}

/// `animation`'s frame once it has turned for `spun`, with `text` after or under it.
fn drawn(animation: Animation, spun: Duration, color: Style, text: &str, head: usize) -> String {
    let n = (spun.as_millis() / animation.every().as_millis()) as usize;
    let paint = Paint {
        color,
        own: color == style::SPINNER,
    };
    let chars: Vec<char> = text.chars().collect();
    let head = head.min(chars.len());
    let status = || style::STATUS.get().to_owned();
    let marked = |mark: Cell, lit: &dyn Fn(usize) -> String| -> String {
        run([mark, blank()].into_iter().chain(lit_text(&chars, lit)))
    };
    let unmarked = |lit: &dyn Fn(usize) -> String| marked(blank(), lit);
    match animation {
        Animation::Braille => marked(paint.mark(BRAILLE[n % BRAILLE.len()]), &|_| status()),
        Animation::Shimmer => {
            let steps: Vec<usize> = shimmer(chars.len(), head, n).collect();
            unmarked(&|at| match steps[at] {
                FULL => paint.lit(false, FULL) + "\x1b[1m",
                step => paint.lit(false, step),
            })
        }
        Animation::Orbit => run(orbit(&chars, head, n, paint)),
        Animation::Drop => {
            let (mark, steps) = drop(head, n);
            let mark = match mark {
                Some((mark, step)) if step == FULL => paint.mark(mark),
                Some((mark, step)) => (paint.lit(false, step), mark),
                None => blank(),
            };
            marked(mark, &|at| {
                paint.lit(false, steps.get(at).copied().unwrap_or(0))
            })
        }
        Animation::Tide => {
            let warning = !paint.own;
            if style::tint(warning, FULL).is_empty() {
                return drawn(Animation::Braille, spun, color, text, head);
            }
            let steps = tide(head, n);
            unmarked(&|at| {
                let step = steps.get(at).copied().unwrap_or(0);
                style::tint(warning, step).to_owned() + style::STATUS.get()
            })
        }
        Animation::Trace => {
            let (older, newer) = trace(n);
            let cells = [(paint.lit(false, 2), older), paint.mark(newer)];
            run(cells.into_iter().chain(lit_text(&chars, |_| status())))
        }
        Animation::Sand => {
            let (mark, glow) = sand(n);
            marked(paint.mark(mark), &|at| match at < head {
                true => paint.lit(false, glow),
                false => status(),
            })
        }
        Animation::Typing => {
            let (steps, caret) = typing(chars.len(), head, n);
            unmarked(&|at| match caret == Some(at) {
                true => paint.lit(false, FULL) + "\x1b[7m",
                false => paint.lit(false, steps[at]),
            })
        }
    }
}

/// How far each of `count` characters is lit `n` frames into the shimmer's sweep over the first
/// `head`: `BAND` about its middle, with a pause between sweeps as long as the highlight is wide.
fn shimmer(count: usize, head: usize, n: usize) -> impl Iterator<Item = usize> {
    let head = head.min(count);
    let reach = BAND.len();
    let middle = (n % (head + 3 * reach)) as isize - reach as isize;
    (0..count).map(move |at| {
        let off = (at as isize - middle).unsigned_abs();
        match at < head {
            true => BAND.get(off).copied().unwrap_or(0),
            false => 0,
        }
    })
}

/// Where orbit's dot is: a braille frame in the space before what the agent does or the space
/// after it (the turns), or on a character of what it does, going out or back.
#[derive(Clone, Copy, PartialEq)]
enum Spot {
    Gap(char),
    Out(usize),
    Turn(char),
    Back(usize),
}

/// The laps of orbit's racetrack, the far turn only where a space follows what the agent does.
fn track(text: &[char], head: usize) -> Vec<Spot> {
    let turn = text.get(head) == Some(&' ');
    let near = ['⣀', '⡄', '⠆', '⠃', '⠉'].map(Spot::Gap);
    let far = ['⠉', '⠘', '⠰', '⢠', '⣀'].map(Spot::Turn);
    (near.into_iter())
        .chain((0..head).map(Spot::Out))
        .chain(far.into_iter().filter(|_| turn))
        .chain((0..head).rev().map(Spot::Back))
        .collect()
}

/// Orbit's row `n` frames in: the dot in the accent on its braille frames and on the text, a
/// tail fading behind it, back in the text's color.
fn orbit(text: &[char], head: usize, n: usize, paint: Paint) -> Vec<Cell> {
    let track = track(text, head);
    let at = n % track.len();
    let behind = |back: usize| track[(at + track.len() - back) % track.len()];
    let dot = track[at];
    let step = |spot: Spot| match () {
        _ if dot == spot => FULL,
        _ if behind(1) == spot => 3,
        _ if behind(2) == spot => 1,
        _ => 0,
    };
    let braille = |frame: fn(char) -> Spot, otherwise: Cell| {
        ['⡄', '⠆', '⠃', '⠉', '⠘', '⠰', '⢠', '⣀']
            .into_iter()
            .find(|&c| dot == frame(c))
            .map_or(otherwise, |c| paint.mark(c))
    };
    let mut cells = vec![blank(), braille(Spot::Gap, blank())];
    for (at, &c) in text.iter().enumerate() {
        cells.push(match (at < head, at == head) {
            (true, _) => match (step(Spot::Out(at)), step(Spot::Back(at))) {
                (0, 0) => (style::STATUS.get().to_owned(), c),
                (out, 0) => (paint.lit(false, out), c),
                (_, back) => (paint.lit(true, back), c),
            },
            (false, true) => braille(Spot::Turn, (style::STATUS.get().to_owned(), c)),
            _ => (style::STATUS.get().to_owned(), c),
        });
    }
    cells
}

/// Drop's mark and how lit it is, and how lit each of the first `head` characters is, `n`
/// frames in: the dot falls, splashes, and a ripple runs out through the text, fading with
/// distance; then it rests.
fn drop(head: usize, n: usize) -> (Option<(char, usize)>, Vec<usize>) {
    const FALL: [char; 4] = ['⠁', '⠂', '⠄', '⡀'];
    const REST: usize = 8;
    let ripple = head + 2;
    let frame = n % (FALL.len() + 1 + ripple + REST);
    let mut steps = vec![0; head];
    let mark = match frame.checked_sub(FALL.len()) {
        None => Some((FALL[frame], FULL)),
        Some(0) => Some(('⣀', FULL)),
        Some(after) if after <= ripple => {
            let front = after - 1;
            let strength = (FULL * (head + 1 - front.min(head))).div_ceil(head + 1);
            for (behind, step) in [(0, strength), (1, strength / 2)] {
                if let Some(at) = front.checked_sub(behind).filter(|&at| at < head) {
                    steps[at] = step;
                }
            }
            (after <= 2).then_some(('⣀', 2))
        }
        Some(_) => None,
    };
    (mark, steps)
}

/// How tinted each of the first `head` characters' backgrounds is `n` frames in: the tint rises
/// half a cell a frame from the left, its edge at half, holds, drains back and rests.
fn tide(head: usize, n: usize) -> Vec<usize> {
    const HOLD: usize = 6;
    const REST: usize = 5;
    let high = 2 * head;
    let frame = n % (2 * high + HOLD + REST + 1);
    let level = match frame {
        rising if rising <= high => rising,
        held if held <= high + HOLD => high,
        draining if draining <= 2 * high + HOLD => 2 * high + HOLD - draining,
        _ => 0,
    };
    (0..head)
        .map(|at| match level {
            level if level >= 2 * at + 2 => FULL,
            level if level == 2 * at + 1 => FULL / 2,
            _ => 0,
        })
        .collect()
}

/// A heartbeat, a column of dots a sample: the baseline, a small bump, the spike up and down.
const BEAT: [u8; 14] = [
    0b0100, 0b0100, 0b0100, 0b0010, 0b0100, 0b0100, 0b0111, 0b1100, 0b0100, 0b0100, 0b0100, 0b0100,
    0b0100, 0b0100,
];

/// Trace's two cells `n` frames in, the older samples' and the newest's, scrolling left.
fn trace(n: usize) -> (char, char) {
    let sample = |back: usize| BEAT[(n + 4 * BEAT.len() - back) % BEAT.len()];
    let cell = |left: u8, right: u8| {
        let column = |sample: u8, side: [u8; 4]| {
            (0..4)
                .filter(|row| sample & (1 << row) != 0)
                .map(|row| side[row])
                .sum::<u8>()
        };
        dots(column(left, LEFT) + column(right, RIGHT))
    };
    (cell(sample(3), sample(2)), cell(sample(1), sample(0)))
}

/// Sand's mark and how lit the text is `n` frames in: eight grains fall one at a time, the
/// left column's first, each down to the top of the pile; full, the pile empties from the top
/// as the text glows once.
fn sand(n: usize) -> (char, usize) {
    const GLOW: [usize; 10] = [1, 3, 5, 5, 4, 3, 2, 1, 0, 0];
    let grain = |k: usize| match k % 2 {
        0 => LEFT[3 - k / 2],
        _ => RIGHT[3 - k / 2],
    };
    let pile = |count: usize| (0..count).map(grain).sum::<u8>();
    let falls = (0..8).map(|k| 4 - k / 2);
    let filling: usize = falls.clone().sum();
    let frame = n % (filling + GLOW.len());
    let mut left = frame;
    for (k, rows) in falls.enumerate() {
        if left < rows {
            let side = match k % 2 {
                0 => LEFT,
                _ => RIGHT,
            };
            return (dots(pile(k) + side[left]), 0);
        }
        left -= rows;
    }
    let pile = pile(8 - left.saturating_sub(1).min(8));
    (dots(pile), GLOW[left])
}

/// How lit each of `count` characters is `n` frames into typing's walk over the first `head`,
/// and where the caret is: it walks through what the agent does, each letter lit as it passes
/// and fading back; at its end it blinks twice and goes back to the start.
fn typing(count: usize, head: usize, n: usize) -> (Vec<usize>, Option<usize>) {
    const BLINK: [bool; 8] = [true, true, false, false, true, true, false, false];
    let head = head.min(count);
    if head == 0 {
        return (vec![0; count], None);
    }
    let at = n % (head + BLINK.len());
    let steps = (0..count)
        .map(|i| match i < head && i < at {
            true => FULL.saturating_sub(at - i),
            false => 0,
        })
        .collect();
    let end = head.min(count - 1);
    let caret = match at.checked_sub(head) {
        None => Some(at),
        Some(blink) => BLINK[blink].then_some(end),
    };
    (steps, caret)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_cli::text::plain;

    fn at(animation: Animation, frame: usize) -> String {
        let spun = animation.every() * frame as u32;
        plain(&drawn(animation, spun, style::SPINNER, "Running 3s", 7))
    }

    #[test]
    fn braille_shows_scramjets_frames_in_turn() {
        let frames = [0, 1, 2, 9, 10].map(|frame| at(Animation::Braille, frame));
        assert_eq!(
            frames.each_ref().map(|shown| shown.chars().next().unwrap()),
            ['⠋', '⠙', '⠹', '⠏', '⠋']
        );
        assert_eq!(frames[0], "⠋ Running 3s");
        let between = drawn(
            Animation::Braille,
            Duration::from_millis(79),
            style::SPINNER,
            "",
            0,
        );
        assert_eq!(plain(&between), "⠋ ");
        assert!(next_frame() > Duration::ZERO && next_frame() <= Duration::from_millis(250));
    }

    #[test]
    fn a_shimmer_sweeps_a_wide_band_over_what_the_agent_does_without_a_mark() {
        let steps = |n| shimmer(10, 7, n).collect::<Vec<_>>();
        assert_eq!(steps(0), [0; 10]);
        assert_eq!(steps(1), [1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(steps(4), [5, 5, 3, 1, 0, 0, 0, 0, 0, 0]);
        assert_eq!(steps(7), [1, 3, 5, 5, 5, 3, 1, 0, 0, 0]);
        assert_eq!(steps(12), [0, 0, 0, 0, 0, 1, 3, 0, 0, 0]);
        assert_eq!(steps(13), [0, 0, 0, 0, 0, 0, 1, 0, 0, 0]);
        assert!((14..19).all(|n| steps(n) == [0; 10]));
        assert_eq!(steps(19), steps(0));
        assert_eq!(at(Animation::Shimmer, 7), "  Running 3s");
        let shown = drawn(
            Animation::Shimmer,
            Animation::Shimmer.every() * 7,
            style::SPINNER,
            "Running 3s",
            7,
        );
        assert!(shown.contains("\x1b[1mnni"), "{shown:?}");
    }

    #[test]
    fn the_text_stays_where_braille_puts_it() {
        for animation in Animation::ALL {
            for frame in 0..40 {
                let shown: Vec<char> = at(animation, frame).chars().collect();
                let text: String = shown[2..9].iter().collect();
                assert_eq!(text, "Running", "{animation:?} {frame}");
                assert_eq!(shown.len(), 12, "{animation:?} {frame}");
            }
        }
    }

    #[test]
    fn orbit_laps_up_the_mark_along_the_text_down_after_it_and_back() {
        let laps: Vec<String> = (0..25).map(|frame| at(Animation::Orbit, frame)).collect();
        assert_eq!(
            laps.len(),
            track(&"Running 3s".chars().collect::<Vec<_>>(), 7).len() + 1
        );
        assert_eq!(
            laps[..5],
            [
                " ⣀Running 3s",
                " ⡄Running 3s",
                " ⠆Running 3s",
                " ⠃Running 3s",
                " ⠉Running 3s"
            ]
        );
        assert_eq!(laps[5], "  Running 3s");
        assert_eq!(
            laps[12..17],
            [
                "  Running⠉3s",
                "  Running⠘3s",
                "  Running⠰3s",
                "  Running⢠3s",
                "  Running⣀3s"
            ]
        );
        assert_eq!(laps[23], "  Running 3s");
        assert_eq!(laps[24], laps[0]);
        let text: Vec<char> = "Running 3s".chars().collect();
        let paint = Paint {
            color: style::SPINNER,
            own: true,
        };
        // Out along the text, its tail behind it to the left; back, to the right.
        let lit = |frame, at: usize| orbit(&text, 7, frame, paint)[2 + at].0.clone();
        assert_eq!(lit(8, 3), style::fade(false, FULL));
        assert_eq!(lit(8, 2), style::fade(false, 3));
        assert_eq!(lit(8, 1), style::fade(false, 1));
        assert_eq!(lit(8, 4), style::STATUS.get());
        assert_eq!(lit(20, 3), style::fade(true, FULL));
        assert_eq!(lit(20, 4), style::fade(true, 3));
        // Without a space after what the agent does, it turns back at once.
        let tight: Vec<char> = "Thinking".chars().collect();
        assert!(
            !track(&tight, 8)
                .iter()
                .any(|spot| matches!(spot, Spot::Turn(_)))
        );
    }

    #[test]
    fn a_drop_falls_splashes_and_ripples_out_fading() {
        let marks: Vec<char> = (0..7)
            .map(|frame| at(Animation::Drop, frame).chars().next().unwrap())
            .collect();
        assert_eq!(marks, ['⠁', '⠂', '⠄', '⡀', '⣀', '⣀', '⣀']);
        assert_eq!(drop(7, 5).1, [5, 0, 0, 0, 0, 0, 0]);
        assert_eq!(drop(7, 6).1, [2, 5, 0, 0, 0, 0, 0]);
        assert_eq!(drop(7, 11).1, [0, 0, 0, 0, 0, 1, 2]);
        assert_eq!(drop(7, 13).1, [0; 7]);
        assert_eq!(drop(7, 13).0, None);
        assert_eq!(at(Animation::Drop, 20), "  Running 3s");
        assert_eq!(at(Animation::Drop, 22), at(Animation::Drop, 0));
    }

    #[test]
    fn a_tide_fills_from_the_left_with_a_soft_edge_and_drains() {
        assert_eq!(tide(3, 0), [0, 0, 0]);
        assert_eq!(tide(3, 1), [2, 0, 0]);
        assert_eq!(tide(3, 2), [5, 0, 0]);
        assert_eq!(tide(3, 5), [5, 5, 2]);
        assert_eq!(tide(3, 6), [5, 5, 5]);
        assert_eq!(tide(3, 12), [5, 5, 5]);
        assert_eq!(tide(3, 13), [5, 5, 2]);
        assert_eq!(tide(3, 18), [0, 0, 0]);
        assert_eq!(tide(3, 24), [0, 0, 0]);
        assert_eq!(tide(3, 25), tide(3, 1));
    }

    #[test]
    fn a_trace_scrolls_a_heartbeat_through_two_cells() {
        assert_eq!(trace(0), ('⠤', '⠤'));
        assert_eq!(trace(3), ('⠤', '⠔'));
        assert_eq!(trace(7), ('⠤', '⢧'));
        assert_eq!(trace(9), ('⢧', '⠤'));
        assert_eq!(trace(BEAT.len()), trace(0));
        assert_eq!(at(Animation::Trace, 0), "⠤⠤Running 3s");
    }

    #[test]
    fn sand_piles_up_grain_by_grain_then_empties_from_the_top_with_a_glow() {
        let marks: String = (0..10).map(|n| sand(n).0).collect();
        assert_eq!(marks, "⠁⠂⠄⡀⡈⡐⡠⣀⣁⣂");
        let piles: Vec<char> = (0..8)
            .map(|k| sand((0..=k).map(|k| 4 - k / 2).sum::<usize>() - 1).0)
            .collect();
        assert_eq!(piles, ['⡀', '⣀', '⣄', '⣤', '⣦', '⣶', '⣷', '⣿']);
        let emptying: Vec<(char, usize)> = (20..31).map(sand).collect();
        assert_eq!(
            emptying,
            [
                ('⣿', 1),
                ('⣿', 3),
                ('⣷', 5),
                ('⣶', 5),
                ('⣦', 4),
                ('⣤', 3),
                ('⣄', 2),
                ('⣀', 1),
                ('⡀', 0),
                ('⠀', 0),
                ('⠁', 0),
            ]
        );
    }

    #[test]
    fn typing_walks_a_caret_through_what_the_agent_does_and_blinks_at_its_end() {
        assert_eq!(typing(10, 7, 0), (vec![0; 10], Some(0)));
        assert_eq!(
            typing(10, 7, 3),
            (vec![2, 3, 4, 0, 0, 0, 0, 0, 0, 0], Some(3))
        );
        let blinks: Vec<Option<usize>> = (7..15).map(|n| typing(10, 7, n).1).collect();
        assert_eq!(
            blinks,
            [Some(7), Some(7), None, None, Some(7), Some(7), None, None]
        );
        assert_eq!(typing(10, 7, 15).1, Some(0));
        assert_eq!(typing(7, 7, 7).1, Some(6));
        let shown = drawn(
            Animation::Typing,
            Animation::Typing.every() * 2,
            style::SPINNER,
            "Running 3s",
            7,
        );
        assert!(shown.contains("\x1b[7mn"), "{shown:?}");
        assert_eq!(plain(&shown), "  Running 3s");
    }

    #[test]
    fn while_a_request_waits_to_be_retried_each_moves_in_the_warning_color() {
        let retrying = |animation: Animation, frame: u32| {
            let spun = animation.every() * frame;
            drawn(animation, spun, style::SPINNER_RETRYING, "Retrying 2s", 8)
        };
        for animation in Animation::ALL {
            let frames: Vec<String> = (0..40).map(|frame| retrying(animation, frame)).collect();
            assert!(
                frames
                    .iter()
                    .any(|shown| shown.contains(style::SPINNER_RETRYING.get())),
                "{animation:?}"
            );
            assert!(
                frames.iter().any(|shown| *shown != frames[0]),
                "{animation:?}"
            );
        }
    }

    #[test]
    fn every_animation_is_named_as_the_setting_names_it_and_a_removed_one_is_unknown() {
        for animation in Animation::ALL {
            assert_eq!(Animation::named(animation.name()), Some(animation));
        }
        for unknown in ["spinner", "contrail", "pulse", "scan", "still"] {
            assert_eq!(Animation::named(unknown), None);
        }
    }

    #[test]
    fn the_default_is_listed_first_and_each_is_kept_as_its_place_in_the_list() {
        assert_eq!(Animation::ALL[0], Animation::RECOMMENDED);
        assert_eq!(Animation::default(), Animation::RECOMMENDED);
        for (place, animation) in Animation::ALL.into_iter().enumerate() {
            assert_eq!(animation as usize, place, "{animation:?}");
        }
    }
}
