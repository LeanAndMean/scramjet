//! `/loop`, as Claude Code's: a prompt sent again on an interval while the session waits for
//! the user. It is due at once when set, then an interval after each run; one due during a
//! turn runs once the turn ends, never twice. As Claude Code's recurring tasks, it ends after
//! `LIFETIME`, firing once more first.
use super::Agent;
use std::time::{Duration, Instant};

/// How long a loop lasts, as Claude Code's `recurringMaxAgeMs`.
pub const LIFETIME: Duration = Duration::from_secs(7 * 24 * 60 * 60);

#[derive(Clone, Debug)]
pub struct Loop {
    pub prompt: String,
    pub every: Duration,
    /// How many times it was sent.
    pub runs: usize,
    next: Instant,
    ends: Instant,
}

impl Loop {
    /// How long until it is due, from `now`.
    pub fn due_in(&self, now: Instant) -> Duration {
        self.next.saturating_duration_since(now)
    }

    /// Its interval as the cron step Claude Code's `/loop` writes: seconds rounded up to a
    /// minute, and past an hour or a day, up to the next whole one.
    pub fn schedule(&self) -> String {
        let minutes = self.every.as_secs().div_ceil(60).max(1);
        let step = |every: u64| match every {
            1 => "*".to_owned(),
            every => format!("*/{every}"),
        };
        match minutes {
            ..60 => format!("{} * * * *", step(minutes)),
            60..1440 => format!("0 {} * * *", step(minutes.div_ceil(60))),
            _ => format!("0 0 {} * *", step(minutes.div_ceil(1440))),
        }
    }
}

/// A due loop's prompt, and whether this run is its last.
#[derive(Debug, PartialEq)]
pub struct Due {
    pub prompt: String,
    pub last: bool,
}

impl Agent {
    /// Starts sending `prompt` every `every`, the first time at once, in place of any loop.
    pub fn start_loop(&mut self, prompt: &str, every: Duration, now: Instant) {
        self.recurring = Some(Loop {
            prompt: prompt.to_owned(),
            every,
            runs: 0,
            next: now,
            ends: now + LIFETIME,
        });
    }

    pub fn stop_loop(&mut self) -> Option<Loop> {
        self.recurring.take()
    }

    pub fn looping(&self) -> Option<&Loop> {
        self.recurring.as_ref()
    }

    /// The loop's prompt if it is due at `now`, counted as sent; the next run is an interval
    /// later. After its last run the loop ends.
    pub fn loop_due(&mut self, now: Instant) -> Option<Due> {
        let looping = self
            .recurring
            .as_mut()
            .filter(|looping| now >= looping.next)?;
        looping.runs += 1;
        looping.next = now + looping.every;
        let last = looping.next >= looping.ends;
        let prompt = looping.prompt.clone();
        if last {
            self.recurring = None;
        }
        Some(Due { prompt, last })
    }
}

/// `every` as `/loop` takes it, larger units first: `5m`, `1h 30m`.
pub fn interval(every: Duration) -> String {
    let mut left = every.as_secs();
    let mut parts = Vec::new();
    for (unit, seconds) in [("d", 86400), ("h", 3600), ("m", 60), ("s", 1)] {
        if left >= seconds {
            parts.push(format!("{}{unit}", left / seconds));
            left %= seconds;
        }
    }
    match parts.is_empty() {
        true => "0s".to_owned(),
        false => parts.join(" "),
    }
}

#[cfg(test)]
mod tests;
