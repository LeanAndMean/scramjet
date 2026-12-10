use super::*;
use crate::agent::tests::agent;

#[test]
fn a_loop_runs_at_once_then_each_interval_after_a_run_and_ends_after_its_lifetime() {
    let (mut agent, _scratch) = agent("127.0.0.1:9".parse().unwrap(), "loop");
    let start = Instant::now();
    let minute = Duration::from_secs(60);
    agent.start_loop("check the deploy", 5 * minute, start);
    let due = agent.loop_due(start);
    assert_eq!(
        due,
        Some(Due {
            prompt: "check the deploy".to_owned(),
            last: false
        })
    );
    assert_eq!(agent.loop_due(start + 4 * minute), None);
    assert_eq!(agent.looping().unwrap().due_in(start + 4 * minute), minute);
    // Due during a long turn, it runs once when the turn ends, and the next is an interval
    // after that run.
    let late = start + 12 * minute;
    assert!(agent.loop_due(late).is_some());
    assert_eq!(agent.loop_due(late + 4 * minute), None);
    assert!(agent.loop_due(late + 5 * minute).is_some());
    assert_eq!(agent.looping().unwrap().runs, 3);
    let near_end = start + LIFETIME - minute;
    assert_eq!(agent.loop_due(near_end).map(|due| due.last), Some(true));
    assert!(agent.looping().is_none());
    assert_eq!(agent.loop_due(near_end + 10 * minute), None);
}
