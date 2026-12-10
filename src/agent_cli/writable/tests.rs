use super::*;

#[test]
fn names_each_path_and_gives_one_command_per_kind() {
    let home = Path::new("/home/u");
    let blocked = [
        Blocked {
            path: "/home/u/.local/state".into(),
            owner: Some(0),
        },
        Blocked {
            path: "/home/u/.config/scramjet/auth.json".into(),
            owner: Some(501),
        },
        Blocked {
            path: "/home/u/.local/state/scramjet/x".into(),
            owner: Some(0),
        },
        Blocked {
            path: "/srv/my data".into(),
            owner: None,
        },
    ];
    let message = message(&blocked, Some(home), ("cannot write here", "start again"));
    let lines: Vec<&str> = message.lines().collect();
    assert_eq!(lines[0], "cannot write here:");
    assert_eq!(lines[5], "Run this, then start again:");
    assert_eq!(
        lines[1],
        "  /home/u/.config/scramjet/auth.json is owned by user 501, not you"
    );
    assert_eq!(lines[2], "  /home/u/.local/state is owned by root, not you");
    assert_eq!(lines[3], "  /srv/my data is yours but not writable");
    assert_eq!(lines[4], "A command run with sudo most likely made it so.");
    assert_eq!(
        lines[6],
        "  sudo chown -R \"$USER\" /home/u/.config/scramjet/auth.json /home/u/.local/state"
    );
    assert_eq!(lines[7], "  chmod u+rwx '/srv/my data'");
    assert_eq!(lines.len(), 8);
}

#[test]
fn a_program_in_a_directory_of_roots_is_managed_and_ones_own_is_not() {
    assert!(managed(Path::new("/scramjet")));
    assert!(managed(Path::new("/usr/bin/scramjet")));
    let own = std::env::temp_dir().join(format!("managed-{}", std::process::id()));
    std::fs::create_dir_all(&own).unwrap();
    assert!(!managed(&own.join("scramjet")));
    std::fs::remove_dir_all(&own).unwrap();
}

#[test]
fn quotes_what_a_shell_would_split() {
    assert_eq!(quoted(Path::new("/a/b.c")), "/a/b.c");
    assert_eq!(quoted(Path::new("/a/it's")), r"'/a/it'\''s'");
}

#[test]
fn a_directory_of_ones_own_is_not_blocked() {
    let scratch = std::env::temp_dir().join(format!("writable-{}", std::process::id()));
    std::fs::create_dir_all(scratch.join("root")).unwrap();
    std::fs::write(scratch.join("root/settings.json"), "{}").unwrap();
    assert!(blocked(&scratch.join("root")).is_empty());
    assert!(blocked(&scratch.join("missing/root")).is_empty());
    std::fs::remove_dir_all(&scratch).unwrap();
}
