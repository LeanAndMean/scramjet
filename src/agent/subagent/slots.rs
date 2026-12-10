//! How many children run at once in this process, across every `subagent` call and conversation
//! thread: each takes a slot before it starts and gives it back when it ends, in the order they
//! asked. Only children hold slots and children cannot start children, so no holder waits on
//! another. The bound is this process's: another scramjet-rs counts its own.

use std::{
    collections::VecDeque,
    sync::{
        Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

/// How often a waiting child looks at its cancellation.
const CANCEL_POLL: Duration = Duration::from_millis(50);

pub(super) struct Slots {
    capacity: usize,
    state: Mutex<State>,
    changed: Condvar,
}

struct State {
    running: usize,
    waiting: VecDeque<u64>,
    next: u64,
}

/// A slot taken, given back when dropped.
pub(super) struct Slot<'a>(&'a Slots);

impl Slots {
    pub(super) const fn new(capacity: usize) -> Self {
        Self {
            capacity,
            state: Mutex::new(State {
                running: 0,
                waiting: VecDeque::new(),
                next: 0,
            }),
            changed: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for a slot after those who asked before; `None` once `cancel` is set.
    pub(super) fn take(&self, cancel: &AtomicBool) -> Option<Slot<'_>> {
        let mut state = self.lock();
        let ticket = state.next;
        state.next += 1;
        state.waiting.push_back(ticket);
        loop {
            if cancel.load(Ordering::Relaxed) {
                state.waiting.retain(|waiting| *waiting != ticket);
                self.changed.notify_all();
                return None;
            }
            if state.running < self.capacity && state.waiting.front() == Some(&ticket) {
                state.waiting.pop_front();
                state.running += 1;
                self.changed.notify_all();
                return Some(Slot(self));
            }
            state = (self.changed.wait_timeout(state, CANCEL_POLL))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        self.0.lock().running -= 1;
        self.0.changed.notify_all();
    }
}

#[cfg(test)]
mod tests;
