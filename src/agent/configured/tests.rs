use super::*;

fn commanded(header: &str, prefix: &'static str, command: &str) -> Commanded {
    Commanded {
        header: header.to_owned(),
        prefix,
        command: command.to_owned(),
        what: "apiKey".to_owned(),
    }
}

fn headers(commanded: &[Commanded]) -> Result<Vec<(String, String)>, String> {
    kept_for(commanded, Duration::ZERO).map(|given| given.headers)
}

fn kept_for(commanded: &[Commanded], ttl: Duration) -> Result<Given, String> {
    let given = [("x-a".to_owned(), "a".to_owned())];
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(headers_kept_for(&given, commanded, ttl))
}

#[test]
#[cfg_attr(windows, ignore = "runs `sh` commands")]
fn a_command_runs_once_for_each_request_unkept_and_its_output_is_the_value() {
    let path = std::env::temp_dir().join(format!("scramjet-configured-{}", std::process::id()));
    let scratch = crate::agent::tests::ScratchDir::new(path);
    let count = scratch.0.join("count");
    let command = format!("echo run >> '{}'; printf '  sk-1\\n\\n'", count.display());
    let key = [
        commanded("x-api-key", "", &command),
        commanded("authorization", "Bearer ", &command),
    ];
    let sent = headers(&key).unwrap();
    assert_eq!(
        sent,
        [
            ("x-a".to_owned(), "a".to_owned()),
            ("x-api-key".to_owned(), "sk-1".to_owned()),
            ("authorization".to_owned(), "Bearer sk-1".to_owned()),
        ]
    );
    assert_eq!(std::fs::read_to_string(&count).unwrap(), "run\n");
    headers(&key).unwrap();
    assert_eq!(std::fs::read_to_string(&count).unwrap(), "run\nrun\n");
}

#[test]
#[cfg_attr(windows, ignore = "runs `sh` commands")]
fn a_kept_value_serves_later_requests_until_its_time_passes_or_it_is_forgotten() {
    let path = std::env::temp_dir().join(format!("scramjet-kept-{}", std::process::id()));
    let scratch = crate::agent::tests::ScratchDir::new(path);
    let count = scratch.0.join("count");
    let command = format!("echo run >> '{0}'; wc -l < '{0}'", count.display());
    let key = [commanded("x-api-key", "", &command)];
    let runs = || std::fs::read_to_string(&count).unwrap().lines().count();
    let sent = |ttl| {
        let given = kept_for(&key, ttl).unwrap();
        (given.headers[1].1.clone(), given.kept)
    };
    let long = Duration::from_secs(600);
    assert_eq!(sent(long), ("1".to_owned(), false));
    assert_eq!(sent(long), ("1".to_owned(), true));
    assert_eq!(runs(), 1);
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(sent(Duration::from_millis(10)), ("2".to_owned(), false));
    forget(&key);
    assert_eq!(sent(long), ("3".to_owned(), false));
    // Requests made together wait for one run.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    forget(&key);
    let together = runtime.block_on(async {
        let one = || headers_kept_for(&[], &key, long);
        let (a, b, c) = tokio::join!(one(), one(), one());
        [a, b, c].map(|given| given.unwrap().headers[0].1.clone())
    });
    assert_eq!(together, ["4", "4", "4"]);
    assert_eq!(runs(), 4);
}

#[test]
#[cfg_attr(windows, ignore = "runs `sh` commands")]
fn a_command_that_fails_says_how_and_never_what_it_printed() {
    let failed = |command: &str| headers(&[commanded("x-k", "", command)]).unwrap_err();
    assert_eq!(
        failed("echo secret; exit 3"),
        "apiKey: its command `echo secret; exit 3` exited with 3"
    );
    assert_eq!(
        failed("echo secret >&2"),
        "apiKey: its command `echo secret >&2` printed nothing"
    );
    assert_eq!(
        failed("printf 'sec\\nret'"),
        "apiKey: its command `printf 'sec\\nret'` printed a value not valid in HTTP"
    );
    assert_eq!(
        failed("printf '\\377'"),
        "apiKey: its command `printf '\\377'` printed no text"
    );
}

#[test]
#[cfg(unix)]
fn a_cancelled_command_ends_with_what_it_started() {
    let path = std::env::temp_dir().join(format!("scramjet-cancel-{}", std::process::id()));
    let scratch = crate::agent::tests::ScratchDir::new(path);
    let pid = scratch.0.join("pid");
    let command = format!("sleep 60 & echo $! > '{}'; wait", pid.display());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let running = run(&command);
        tokio::pin!(running);
        for _ in 0..200 {
            if std::fs::read_to_string(&pid).is_ok_and(|p| p.ends_with('\n')) {
                break;
            }
            let _ = tokio::time::timeout(Duration::from_millis(10), &mut running).await;
        }
    });
    let pid: i32 = std::fs::read_to_string(&pid)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let gone = (0..200).any(|_| {
        let alive =
            rustix::process::test_kill_process(rustix::process::Pid::from_raw(pid).unwrap())
                .is_ok();
        std::thread::sleep(Duration::from_millis(10));
        !alive
    });
    assert!(gone, "the command's `sleep` still runs");
}

#[test]
fn values_name_a_command_a_variable_or_themselves() {
    assert!(matches!(read("!pass show k"), Configured::Command(c) if c == "pass show k"));
    assert!(matches!(read("PATH"), Configured::Text(t) if t != "PATH"));
    let unset = "SCRAMJET_RS_TEST_UNSET_VARIABLE";
    assert!(matches!(read(unset), Configured::Text(t) if t == unset));
}
