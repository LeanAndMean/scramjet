//! The status row's working animation (the `animation` setting): what turns before what the
//! agent does while it works, in the full screen and in line mode alike.

use super::style::{self, FADE, RESET, Style};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Animation {
    /// Scramjet's braille spinner.
    #[default]
    Braille,
    /// A short `━━▶` in the header banner's trail colors, flying across five cells.
    Contrail,
    /// A dot fading from the muted color to the accent and back.
    Pulse,
    /// A highlight sweeping across what the agent does, after Codex's, a dot before it.
    Shimmer,
    /// A short bar sweeping back and forth on a muted track.
    Scan,
    /// A dot that does not move.
    Still,
}

impl Animation {
    /// The default and the one `/settings` recommends.
    pub(super) const RECOMMENDED: Self = Self::Braille;

    pub(super) const ALL: [Self; 6] = [
        Self::Braille,
        Self::Contrail,
        Self::Pulse,
        Self::Shimmer,
        Self::Scan,
        Self::Still,
    ];

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Braille => "braille",
            Self::Contrail => "contrail",
            Self::Pulse => "pulse",
            Self::Shimmer => "shimmer",
            Self::Scan => "scan",
            Self::Still => "still",
        }
    }

    pub(super) fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|animation| animation.name() == name)
    }

    /// How long each frame shows; a still mark's is how often the seconds beside it are drawn.
    fn every(self) -> Duration {
        Duration::from_millis(match self {
            Self::Braille => 80,
            Self::Contrail => 90,
            Self::Pulse => 110,
            Self::Shimmer => 60,
            Self::Scan => 100,
            Self::Still => 250,
        })
    }
}

static CHOSEN: AtomicU8 = AtomicU8::new(0);

/// Draws the status row with `animation` from now on.
pub(super) fn set(animation: Animation) {
    CHOSEN.store(animation as u8, Ordering::Relaxed);
}

fn chosen() -> Animation {
    Animation::ALL[CHOSEN.load(Ordering::Relaxed) as usize]
}

/// Counted from one start, so that the animation turns on evenly as the activity changes.
static SPUN: LazyLock<Instant> = LazyLock::new(Instant::now);

/// The status row's start while the agent works: the animation's mark in `color` (the
/// spinner's, or the retrying one's), then `text` in the status style, which it is left in.
/// Shimmer sweeps over the first `head` characters of `text`, what the agent does.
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
/// The cells the contrail and the scan's track take.
const TRACK: usize = 5;
/// The scan's bar's place in its track, frame by frame.
const SCAN: [usize; 6] = [0, 1, 2, 3, 2, 1];
/// How far the shimmer's highlight reaches each side of its middle.
const REACH: usize = 3;

/// `animation`'s frame once it has turned for `spun`, then `text`. Gradients and fades show only
/// in the spinner's own color; in another, such as while a request waits to be retried, the
/// animation moves in that color alone.
fn drawn(animation: Animation, spun: Duration, color: Style, text: &str, head: usize) -> String {
    let n = (spun.as_millis() / animation.every().as_millis()) as usize;
    let own = color == style::SPINNER;
    let cell = |style: &str, mark: char| format!("{RESET}{style}{mark}");
    let mark = match animation {
        Animation::Braille => cell(color.get(), BRAILLE[n % BRAILLE.len()]),
        Animation::Contrail => {
            let trail = style::trail();
            let head = n % (TRACK + 3);
            (0..TRACK)
                .map(|at| match head.checked_sub(at) {
                    Some(0) => cell(color.get(), '▶'),
                    Some(1) if own => cell(&trail[trail.len() * 3 / 4], '━'),
                    Some(2) if own => cell(&trail[trail.len() / 2], '━'),
                    Some(1 | 2) => cell(color.get(), '━'),
                    _ => " ".to_owned(),
                })
                .collect()
        }
        Animation::Pulse if own => cell(style::fade(false, pulse(n)), '●'),
        Animation::Pulse | Animation::Still => cell(color.get(), '●'),
        Animation::Shimmer => cell(color.get(), '•'),
        Animation::Scan => {
            let at = SCAN[n % SCAN.len()];
            (0..TRACK)
                .map(|cell_at| match (at..at + 2).contains(&cell_at) {
                    true => cell(color.get(), '━'),
                    false => cell(style::STATUS.get(), '─'),
                })
                .collect()
        }
    };
    let text = match animation {
        Animation::Shimmer if own => shimmered(text, head, n),
        _ => format!("{}{text}", style::STATUS),
    };
    format!("{mark}{RESET} {}{text}", style::STATUS)
}

/// The pulse's step of its fade to the accent `n` frames in.
fn pulse(n: usize) -> usize {
    let step = n % (2 * (FADE - 1));
    step.min(2 * (FADE - 1) - step)
}

/// How far each of `count` characters is lit `n` frames into the shimmer's sweep over the first
/// `head`: brightest at its middle, `FADE - 1`, fading to none `REACH` characters away, with a
/// pause between sweeps as long as the highlight is wide.
fn lit(count: usize, head: usize, n: usize) -> impl Iterator<Item = usize> {
    let head = head.min(count);
    let middle = (n % (head + 4 * REACH)) as isize - REACH as isize;
    (0..count).map(move |at| {
        let off = (at as isize - middle).unsigned_abs();
        match at < head && off < REACH {
            true => (FADE - 1) * (REACH - off) / REACH,
            false => 0,
        }
    })
}

/// `text` in the status style, its first `head` characters lit as `lit` says.
fn shimmered(text: &str, head: usize, n: usize) -> String {
    let mut shown = String::new();
    let mut last = None;
    for (c, step) in text.chars().zip(lit(text.chars().count(), head, n)) {
        if last != Some(step) {
            shown += RESET;
            shown += match step {
                0 => style::STATUS.get(),
                step => style::fade(true, step),
            };
            last = Some(step);
        }
        shown.push(c);
    }
    shown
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
    fn the_contrail_flies_across_its_cells_and_the_scan_sweeps_back() {
        let contrail: Vec<String> = (0..9).map(|frame| at(Animation::Contrail, frame)).collect();
        let marks: Vec<&str> = contrail
            .iter()
            .map(|shown| &shown[..shown.len() - 11])
            .collect();
        assert_eq!(
            marks,
            [
                "▶    ",
                "━▶   ",
                "━━▶  ",
                " ━━▶ ",
                "  ━━▶",
                "   ━━",
                "    ━",
                "     ",
                "▶    "
            ]
        );
        let scan: Vec<String> = (0..7).map(|frame| at(Animation::Scan, frame)).collect();
        assert_eq!(
            scan,
            [
                "━━─── Running 3s",
                "─━━── Running 3s",
                "──━━─ Running 3s",
                "───━━ Running 3s",
                "──━━─ Running 3s",
                "─━━── Running 3s",
                "━━─── Running 3s",
            ]
        );
    }

    #[test]
    fn a_pulse_fades_to_the_accent_and_back_and_a_still_mark_stays() {
        assert_eq!(
            (0..11).map(pulse).collect::<Vec<_>>(),
            [0, 1, 2, 3, 4, 5, 4, 3, 2, 1, 0]
        );
        assert_eq!(at(Animation::Pulse, 3), "● Running 3s");
        assert_eq!(at(Animation::Still, 0), at(Animation::Still, 7));
        assert_eq!(at(Animation::Still, 0), "● Running 3s");
    }

    #[test]
    fn a_shimmer_sweeps_over_what_the_agent_does_and_not_the_seconds() {
        let steps = |n| lit(10, 7, n).collect::<Vec<_>>();
        assert_eq!(steps(0), [0; 10]);
        assert_eq!(steps(1), [1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(steps(3), [5, 3, 1, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(steps(6), [0, 1, 3, 5, 3, 1, 0, 0, 0, 0]);
        assert_eq!(steps(9), [0, 0, 0, 0, 1, 3, 5, 0, 0, 0]);
        assert_eq!(steps(11), [0, 0, 0, 0, 0, 0, 1, 0, 0, 0]);
        assert!((12..19).all(|n| steps(n) == [0; 10]));
        assert_eq!(steps(19), steps(0));
        assert_eq!(at(Animation::Shimmer, 6), "• Running 3s");
    }

    #[test]
    fn while_a_request_waits_to_be_retried_the_animation_moves_in_the_warning_color() {
        let retrying = |animation: Animation, frame: u32| {
            let spun = animation.every() * frame;
            drawn(animation, spun, style::SPINNER_RETRYING, "Retrying 2s", 8)
        };
        for animation in Animation::ALL {
            let shown = retrying(animation, 2);
            assert!(shown.contains(style::SPINNER_RETRYING.get()), "{shown:?}");
        }
        for still in [Animation::Pulse, Animation::Shimmer] {
            assert_eq!(retrying(still, 0), retrying(still, 5));
        }
    }

    #[test]
    fn every_animation_is_named_as_the_setting_names_it() {
        for animation in Animation::ALL {
            assert_eq!(Animation::named(animation.name()), Some(animation));
        }
        assert_eq!(Animation::named("spinner"), None);
    }
}
