use super::*;

#[test]
fn the_screen_thread_panicking_stops_the_turn_and_ending_does_not() {
    let cancel = Arc::new(AtomicBool::new(false));
    let ended = std::thread::spawn({
        let cancel = cancel.clone();
        move || drop(StopsTurnOnPanic(cancel))
    });
    assert!(ended.join().is_ok());
    assert!(!cancel.load(Ordering::Relaxed));
    let panicked = std::thread::spawn({
        let cancel = cancel.clone();
        move || {
            let _stops = StopsTurnOnPanic(cancel);
            panic!("a bug in the screen");
        }
    });
    assert!(panicked.join().is_err());
    assert!(cancel.load(Ordering::Relaxed));
}
