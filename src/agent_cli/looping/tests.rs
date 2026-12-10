use super::*;

fn minutes(minutes: u64) -> Duration {
    Duration::from_secs(minutes * 60)
}

#[test]
fn the_interval_is_read_as_claude_codes_loop_reads_it() {
    let parsed = parse;
    assert_eq!(
        parsed("5m /babysit-prs"),
        Ok((minutes(5), "/babysit-prs".to_owned()))
    );
    assert_eq!(
        parsed("check the deploy every 20m"),
        Ok((minutes(20), "check the deploy".to_owned()))
    );
    assert_eq!(
        parsed("run tests every 5 minutes"),
        Ok((minutes(5), "run tests".to_owned()))
    );
    assert_eq!(
        parsed("1h /standup 1"),
        Ok((minutes(60), "/standup 1".to_owned()))
    );
    assert_eq!(
        parsed("30s ping"),
        Ok((Duration::from_secs(30), "ping".to_owned()))
    );
    assert_eq!(
        parsed("check every PR"),
        Ok((minutes(10), "check every PR".to_owned()))
    );
    assert_eq!(
        parsed("check the deploy"),
        Ok((minutes(10), "check the deploy".to_owned()))
    );
    assert_eq!(parsed("5m"), Err("No prompt given".to_owned()));
    assert_eq!(
        parsed("0m ping"),
        Err("The interval must be more than 0".to_owned())
    );
}

#[test]
fn the_time_to_the_next_run_is_said_to_the_second_or_the_minute() {
    assert_eq!(interval(rounded(Duration::from_millis(61_500))), "1m 2s");
    assert_eq!(interval(rounded(Duration::from_secs(3601))), "1h 1m");
}
