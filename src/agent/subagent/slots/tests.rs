use super::*;
use std::{
    sync::{Arc, mpsc},
    thread,
};

#[test]
fn no_more_than_the_capacity_run_and_the_rest_start_in_the_order_they_asked() {
    let slots = Arc::new(Slots::new(2));
    let never = AtomicBool::new(false);
    let first = slots.take(&never).unwrap();
    let second = slots.take(&never).unwrap();
    let (started, order) = mpsc::channel();
    let mut waiters = Vec::new();
    for name in ["third", "fourth"] {
        let (mine, started) = (slots.clone(), started.clone());
        waiters.push(thread::spawn(move || {
            let slot = mine.take(&AtomicBool::new(false)).unwrap();
            started.send(name).unwrap();
            thread::sleep(Duration::from_millis(20));
            drop(slot);
        }));
        // The next asks only once this one waits.
        while slots.lock().waiting.len() < waiters.len() {
            thread::yield_now();
        }
    }
    assert!(order.recv_timeout(Duration::from_millis(200)).is_err());
    drop(first);
    assert_eq!(order.recv_timeout(Duration::from_secs(5)), Ok("third"));
    assert_eq!(slots.lock().running, 2);
    drop(second);
    assert_eq!(order.recv_timeout(Duration::from_secs(5)), Ok("fourth"));
    for waiter in waiters {
        waiter.join().unwrap();
    }
    assert_eq!(slots.lock().running, 0);
}

#[test]
fn a_child_cancelled_while_waiting_takes_no_slot_and_holds_up_no_one() {
    let slots = Arc::new(Slots::new(1));
    let held = slots.take(&AtomicBool::new(false)).unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancelled = {
        let (slots, cancel) = (slots.clone(), cancel.clone());
        thread::spawn(move || slots.take(&cancel).is_none())
    };
    while slots.lock().waiting.is_empty() {
        thread::yield_now();
    }
    let behind = {
        let slots = slots.clone();
        thread::spawn(move || slots.take(&AtomicBool::new(false)).map(drop).is_some())
    };
    while slots.lock().waiting.len() < 2 {
        thread::yield_now();
    }
    cancel.store(true, Ordering::Relaxed);
    assert!(cancelled.join().unwrap());
    drop(held);
    assert!(behind.join().unwrap());
    assert_eq!(slots.lock().running, 0);
    assert!(slots.lock().waiting.is_empty());
}
