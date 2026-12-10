use std::path::Path;
use std::time::Duration;

/// The ID of a process that has ended.
fn ended() -> u32 {
    let mut child = std::process::Command::new(if cfg!(windows) { "cmd" } else { "true" })
        .args(if cfg!(windows) {
            &["/c", "exit"][..]
        } else {
            &[]
        })
        .spawn()
        .unwrap();
    child.wait().unwrap();
    child.id()
}

#[test]
fn the_directories_of_runs_that_ended_are_removed_and_no_others() {
    let base = std::env::temp_dir().join(format!("scramjet-leftovers-{}", std::process::id()));
    let _base = crate::agent::tests::ScratchDir::new(base.clone());
    let gone = ended();
    let make = |name: &str| {
        let path = base.join(name);
        std::fs::create_dir_all(path.join("inner")).unwrap();
        std::fs::write(path.join("inner/dump.txt"), "kept by a killed run").unwrap();
        path
    };
    let unsaved = make(&format!("scramjet-unsaved-{gone}-0"));
    let scratch = make(&format!("scramjet-tmp-{gone}-3"));
    let held = make(&format!("scramjet-tmp-{gone}-4"));
    let _lock = super::hold(&held).unwrap();
    // As its run left it: closed, so free.
    drop(super::hold(&scratch).unwrap());
    let own = make(&format!("scramjet-tmp-{}-0", std::process::id()));
    let other_name = make(&format!("scramjet-tmpfiles-{gone}-0"));
    let unnumbered = make(&format!("scramjet-unsaved-{gone}"));
    let file = base.join(format!("scramjet-unsaved-{gone}-1"));
    std::fs::write(&file, "a file").unwrap();
    #[cfg(unix)]
    let link = {
        let link = base.join(format!("scramjet-tmp-{gone}-5"));
        std::os::unix::fs::symlink(&other_name, &link).unwrap();
        link
    };
    assert_eq!(
        super::sweep_in(&base, Duration::from_secs(3600)),
        [] as [&Path; 0]
    );
    let mut removed = super::sweep_in(&base, Duration::ZERO);
    removed.sort();
    assert_eq!(removed, [scratch.clone(), unsaved.clone()]);
    assert!(!unsaved.exists() && !scratch.exists());
    assert!(!super::lock_of(&scratch).exists() && super::lock_of(&held).exists());
    for kept in [&held, &own, &other_name, &unnumbered, &file] {
        assert!(kept.exists(), "{}", kept.display());
    }
    #[cfg(unix)]
    assert!(link.symlink_metadata().is_ok() && other_name.join("inner/dump.txt").exists());
    drop(_lock);
    // A child another test forked meanwhile shares the lock until it runs its program.
    let dropped = std::time::Instant::now();
    while super::held(&held) && dropped.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        super::sweep_in(&base, Duration::ZERO),
        std::slice::from_ref(&held)
    );
    assert!(!super::lock_of(&held).exists());
}
