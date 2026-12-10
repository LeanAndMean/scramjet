use super::*;

/// Each copy of `PING.EXE` started stands for a session still running that program.
#[test]
fn the_running_program_is_moved_aside_while_earlier_ones_still_run() {
    let directory =
        std::env::temp_dir().join(format!("scramjet-rs-swap-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let ping = Path::new(&std::env::var_os("SystemRoot").unwrap()).join(r"System32\PING.EXE");
    let program = directory.join(PROGRAM);
    let new = directory.join("new");
    let start = || {
        Command::new(&program)
            .args(["-n", "60", "127.0.0.1"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap()
    };
    let names = || {
        let mut names: Vec<String> = fs::read_dir(&directory)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    };
    fs::copy(&ping, &program).unwrap();
    let mut running = vec![start()];
    for _ in 0..2 {
        fs::copy(&ping, &new).unwrap();
        swap(&new, &program).unwrap();
        running.push(start());
    }
    assert_eq!(
        names(),
        [
            PROGRAM,
            &format!("{PROGRAM}.old"),
            &format!("{PROGRAM}.old-1")
        ]
    );
    running.remove(0).kill().unwrap();
    std::thread::sleep(Duration::from_millis(500));
    fs::copy(&ping, &new).unwrap();
    swap(&new, &program).unwrap();
    assert_eq!(
        names(),
        [
            PROGRAM,
            &format!("{PROGRAM}.old"),
            &format!("{PROGRAM}.old-1")
        ]
    );
    for mut child in running {
        child.kill().unwrap();
        child.wait().unwrap();
    }
    std::thread::sleep(Duration::from_millis(500));
    fs::copy(&ping, &new).unwrap();
    swap(&new, &program).unwrap();
    assert_eq!(names(), [PROGRAM, &format!("{PROGRAM}.old")]);
    let _ = fs::remove_dir_all(&directory);
}
