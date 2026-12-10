use super::*;
use crate::agent::tests::ScratchDir;

fn scratch(name: &str) -> (ScratchDir, PathBuf) {
    let scratch = ScratchDir::new(
        std::env::temp_dir().join(format!("scramjet-rs-lock-{name}-{}", std::process::id())),
    );
    let config = scratch.0.join("autonomy.yaml");
    (scratch, config)
}

/// The id of a process that has ended.
fn ended() -> u32 {
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("--list")
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    child.wait().unwrap();
    pid
}

fn names(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn the_lock_names_this_process_while_held_and_goes_after() {
    let (scratch, config) = scratch("held");
    let lock = scratch.0.join("autonomy.yaml.lock");
    let held = locked(&config, || Ok(std::fs::read_to_string(&lock).unwrap())).unwrap();
    let owner: serde_json::Value = serde_json::from_str(&held).unwrap();
    assert_eq!(owner["pid"], std::process::id());
    assert_eq!(owner["token"].as_str().unwrap().len(), 36);
    assert!(names(&scratch.0).is_empty(), "{:?}", names(&scratch.0));
    let failed: Result<(), _> = locked(&config, || Err("no".to_owned()));
    assert_eq!(failed.unwrap_err(), "no");
    assert!(names(&scratch.0).is_empty());
}

#[test]
fn a_lock_held_by_a_running_process_is_waited_for_then_busy() {
    let (scratch, config) = scratch("busy");
    let lock = scratch.0.join("autonomy.yaml.lock");
    let content = format!(r#"{{"pid":{},"token":"t"}}"#, std::process::id());
    std::fs::write(&lock, &content).unwrap();
    let started = std::time::Instant::now();
    let error = locked(&config, || Ok(())).unwrap_err();
    assert!(error.starts_with("update lock is busy: "), "{error}");
    assert!(started.elapsed() >= ATTEMPTS * RETRY);
    assert_eq!(std::fs::read_to_string(&lock).unwrap(), content);
    assert_eq!(names(&scratch.0), ["autonomy.yaml.lock"]);
}

#[test]
fn a_lock_whose_process_ended_is_taken_back() {
    let (scratch, config) = scratch("stale");
    let lock = scratch.0.join("autonomy.yaml.lock");
    let pid = ended();
    for content in [format!(r#"{{"pid":{pid},"token":"t"}}"#), pid.to_string()] {
        std::fs::write(&lock, &content).unwrap();
        let held = locked(&config, || Ok(std::fs::read_to_string(&lock).unwrap())).unwrap();
        assert_ne!(held, content);
        assert!(names(&scratch.0).is_empty(), "{:?}", names(&scratch.0));
    }
}

#[test]
fn a_lock_naming_no_process_is_kept_until_it_is_old() {
    let (scratch, config) = scratch("unnamed");
    let lock = scratch.0.join("autonomy.yaml.lock");
    std::fs::write(&lock, "").unwrap();
    assert!(locked(&config, || Ok(())).is_err());
    let old = SystemTime::now() - 2 * INCOMPLETE;
    std::fs::File::options()
        .write(true)
        .open(&lock)
        .unwrap()
        .set_modified(old)
        .unwrap();
    locked(&config, || Ok(())).unwrap();
    assert!(names(&scratch.0).is_empty());
}

#[test]
fn a_claim_whose_process_ended_is_removed_with_its_snapshot() {
    let (scratch, config) = scratch("claim");
    let pid = ended();
    let lock = scratch.0.join("autonomy.yaml.lock");
    std::fs::write(&lock, format!(r#"{{"pid":{pid},"token":"a"}}"#)).unwrap();
    let claim = format!(r#"{{"pid":{pid},"token":"b","lockToken":"a"}}"#);
    std::fs::write(scratch.0.join("autonomy.yaml.lock.reclaim"), claim).unwrap();
    std::fs::write(scratch.0.join("autonomy.yaml.lock.reclaim-snapshot.b"), "").unwrap();
    locked(&config, || Ok(())).unwrap();
    assert!(names(&scratch.0).is_empty(), "{:?}", names(&scratch.0));
}

#[test]
fn prepared_files_of_ended_processes_are_removed_and_others_kept() {
    let (scratch, config) = scratch("orphans");
    let dead = ended();
    let live = std::process::id();
    for (name, pid) in [
        (format!("autonomy.yaml.lock.owner.{dead}.x"), dead),
        (format!("autonomy.yaml.lock.reclaim.owner.{dead}.y"), dead),
        (format!("autonomy.yaml.lock.owner.{live}.z"), live),
    ] {
        let content = format!(r#"{{"pid":{pid},"token":"t"}}"#);
        std::fs::write(scratch.0.join(name), content).unwrap();
    }
    locked(&config, || Ok(())).unwrap();
    assert_eq!(
        names(&scratch.0),
        [format!("autonomy.yaml.lock.owner.{live}.z")]
    );
}

#[test]
fn changes_made_at_once_under_the_lock_are_all_kept() {
    let (scratch, config) = scratch("counter");
    std::fs::write(&config, "0").unwrap();
    std::thread::scope(|threads| {
        for _ in 0..4 {
            threads.spawn(|| {
                // A loaded machine can keep a thread waiting past the lock's half second:
                // refused as busy, its change is not made, and it tries again.
                let mut made = 0;
                while made < 25 {
                    let changed = locked(&config, || {
                        let n: u32 = std::fs::read_to_string(&config).unwrap().parse().unwrap();
                        std::thread::yield_now();
                        std::fs::write(&config, (n + 1).to_string()).map_err(|e| e.to_string())
                    });
                    match changed {
                        Ok(()) => made += 1,
                        Err(error) => {
                            assert!(error.starts_with("update lock is busy"), "{error}")
                        }
                    }
                }
            });
        }
    });
    assert_eq!(std::fs::read_to_string(&config).unwrap(), "100");
    assert_eq!(names(&scratch.0), ["autonomy.yaml"]);
}
