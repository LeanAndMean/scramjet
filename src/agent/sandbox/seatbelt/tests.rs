use super::*;

fn args(command: &Command) -> Vec<String> {
    let args = command
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned());
    args.collect()
}

/// The profile's text with each parameter replaced by its path, to read in assertions.
fn spelled(command: &Command) -> String {
    let args = args(command);
    assert_eq!(command.get_program(), PROGRAM);
    assert_eq!(
        (args[0].as_str(), args.last().unwrap().as_str()),
        ("-p", "--")
    );
    let mut text = args[1].clone();
    let params = &args[2..args.len() - 1];
    for (index, param) in params.iter().enumerate().rev() {
        let path = param.strip_prefix(&format!("-DP{index}=")).unwrap();
        text = text.replace(&format!("(param \"P{index}\")"), &format!("\"{path}\""));
    }
    let depth = text.chars().try_fold(0i32, |depth, c| {
        let depth = depth + (c == '(') as i32 - (c == ')') as i32;
        (depth >= 0).then_some(depth)
    });
    assert_eq!(depth, Some(0), "parentheses balance:\n{text}");
    text
}

#[test]
fn a_read_only_profile_writes_only_temporary_files_and_has_no_network() {
    let (file, directory) = (
        PathBuf::from("/Users/u/.netrc"),
        PathBuf::from("/Users/u/.ssh"),
    );
    let process = closed(
        Path::new("/w"),
        Closed {
            writable: vec!["/private/tmp".into()],
            protected: Vec::new(),
            anchored: Vec::new(),
            network: false,
            hidden: Hiding {
                files: vec![&file],
                directories: vec![&directory],
                reopened: Vec::new(),
            },
        },
    );
    assert_eq!(process.get_current_dir(), Some(Path::new("/w")));
    let text = spelled(&process);
    assert!(text.starts_with("(version 1)\n(deny default)\n"), "{text}");
    assert!(text.contains("(allow file-read*)\n"));
    assert!(text.contains("(allow file-write* (require-all (subpath \"/private/tmp\")))\n"));
    assert!(!text.contains("network-outbound)") && !text.contains("unix-socket))\n(allow"));
    let hidden = [
        "(deny file-read* file-write* (literal \"/Users/u/.netrc\"))",
        "(deny file-read* file-write* (subpath \"/Users/u/.ssh\"))",
        "(deny network-outbound (remote unix-socket (subpath \"/Users/u/.ssh\")))",
        "(deny file-write-unlink (require-all (vnode-type DIRECTORY) (literal \"/Users/u\")))",
        "(deny file-write-unlink (require-all (vnode-type DIRECTORY) (literal \"/Users\")))",
    ];
    let allowed = text.rfind("(allow").unwrap();
    for rule in hidden {
        let at = text
            .find(rule)
            .unwrap_or_else(|| panic!("{rule} in\n{text}"));
        assert!(at > allowed, "{rule} after every allowance");
    }
    assert!(!text.contains("(literal \"/\")"));
    assert!(text.ends_with(CLOSED));
}

#[test]
fn a_path_reopened_in_a_hidden_directory_is_allowed_after_it_and_what_it_hides_after_that() {
    let (notes, shared) = (
        PathBuf::from("/Users/u/notes"),
        PathBuf::from("/Users/u/notes/shared"),
    );
    let store = shared.join(".netrc");
    let process = closed(
        Path::new("/w"),
        Closed {
            writable: vec!["/Users/u".into()],
            protected: vec![shared.join(".git")],
            anchored: Vec::new(),
            network: false,
            hidden: Hiding {
                files: vec![&store],
                directories: vec![&notes],
                reopened: vec![(&shared, true)],
            },
        },
    );
    let text = spelled(&process);
    let order = [
        "(deny file-read* file-write* (subpath \"/Users/u/notes\"))",
        "(allow file-read* (subpath \"/Users/u/notes/shared\"))",
        "(allow file-write* (require-all (subpath \"/Users/u/notes/shared\") \
                (require-not (literal \"/Users/u/notes/shared/.git\")) \
                (require-not (subpath \"/Users/u/notes/shared/.git\"))))",
        "(deny file-read* file-write* (literal \"/Users/u/notes/shared/.netrc\"))",
    ];
    let places: Vec<usize> = (order.iter())
        .map(|rule| (text.find(rule)).unwrap_or_else(|| panic!("{rule} in\n{text}")))
        .collect();
    assert!(places.is_sorted(), "{order:?} in this order in\n{text}");
}

#[test]
fn a_workspace_profile_writes_the_project_but_what_it_protects_and_shares_the_network() {
    let root = PathBuf::from("/Users/u/my \"project\"");
    let process = closed(
        &root,
        Closed {
            writable: vec![root.clone(), "/private/tmp".into()],
            protected: vec![root.join(".git"), root.join(".agents")],
            anchored: vec![root.clone()],
            network: true,
            hidden: Hiding::default(),
        },
    );
    let text = spelled(&process);
    let project = "(allow file-write* (require-all (subpath \"/Users/u/my \"project\"\") \
            (require-not (literal \"/Users/u/my \"project\"/.git\")) \
            (require-not (subpath \"/Users/u/my \"project\"/.git\")) \
            (require-not (literal \"/Users/u/my \"project\"/.agents\")) \
            (require-not (subpath \"/Users/u/my \"project\"/.agents\"))))";
    assert!(text.contains(project), "{text}");
    assert!(text.contains("(allow file-write* (require-all (subpath \"/private/tmp\")))"));
    assert!(text.contains("(allow network-outbound network-inbound network-bind)"));
    assert!(text.contains(
        "(deny file-write-unlink (require-all (vnode-type DIRECTORY) \
             (literal \"/Users/u/my \"project\"\")))"
    ));
    // The path reaches sandbox-exec only as a parameter, whatever it holds.
    assert!(!args(&process)[1].contains("project"));
}

#[test]
fn a_project_under_a_temporary_directory_stays_read_only_and_cannot_be_moved() {
    let tmp = std::fs::canonicalize("/tmp").unwrap();
    let scratch = tmp.join(format!("seatbelt-test-{}", std::process::id()));
    let root = scratch.join("clone");
    std::fs::create_dir_all(&root).unwrap();
    let hidden = super::super::Hidden::default();
    let text = spelled(&super::super::closed(
        &root,
        &hidden,
        false,
        false,
        &[],
        &[],
    ));
    std::fs::remove_dir_all(&scratch).unwrap();
    let (tmp, root) = (tmp.display(), root.display());
    assert!(
        text.contains(&format!(
            "(subpath \"{tmp}\") (require-not (literal \"{root}\")) \
             (require-not (subpath \"{root}\")))"
        )),
        "{text}"
    );
    for directory in [root.to_string(), scratch.display().to_string()] {
        let anchor = format!("(vnode-type DIRECTORY) (literal \"{directory}\"))");
        assert!(text.contains(&anchor), "{anchor} in\n{text}");
    }
    assert!(!text.contains("(literal \"/\")"));
}

#[test]
fn granted_directories_are_writable_but_their_protected_paths() {
    let (build, other) = (
        PathBuf::from("/Users/u/p/build"),
        PathBuf::from("/Users/u/o"),
    );
    let hidden = super::super::Hidden::default();
    let granted = [build.clone(), other.clone(), other.join(".agents")];
    let kept = [other.join(".git")];
    let profile = super::super::closed(
        Path::new("/Users/u/p"),
        &hidden,
        false,
        false,
        &granted,
        &kept,
    );
    let text = spelled(&profile);
    let not = |path: &str| {
        format!("(require-not (literal \"{path}\")) (require-not (subpath \"{path}\"))")
    };
    let build = format!(
        "(allow file-write* (require-all (subpath \"/Users/u/p/build\") {} {} {}))",
        not("/Users/u/p/build/.agents"),
        not("/Users/u/p/build/.git"),
        not("/Users/u/p/build/.scramjet"),
    );
    assert!(text.contains(&build), "{build} in\n{text}");
    // `.agents` granted by name.
    let other = text
        .lines()
        .find(|line| line.starts_with("(allow file-write* (require-all (subpath \"/Users/u/o\")"))
        .unwrap();
    assert!(other.contains(&not("/Users/u/o/.git")), "{other}");
    assert!(other.contains(&not("/Users/u/o/.scramjet")), "{other}");
    assert!(!other.contains(&not("/Users/u/o/.agents")), "{other}");
    assert!(text.contains("(allow file-write* (require-all (subpath \"/Users/u/o/.agents\") "));
    assert!(!text.contains("(subpath \"/Users/u/p\")"), "{text}");
    let anchor = "(vnode-type DIRECTORY) (literal \"/Users/u/o\"))";
    assert!(text.contains(anchor), "{text}");
}

#[test]
fn an_open_profile_only_hides_the_stores() {
    let tmux = PathBuf::from("/private/tmp/tmux-501");
    let hidden = Hiding {
        directories: vec![&tmux],
        ..Hiding::default()
    };
    let text = spelled(&open(Path::new("/w"), hidden, true));
    assert!(text.starts_with("(version 1)\n(allow default)\n"), "{text}");
    assert!(text.contains("(deny file-read* file-write* (subpath \"/private/tmp/tmux-501\"))"));
    assert!(text.contains(
        "(deny network-outbound (remote unix-socket (subpath \"/private/tmp/tmux-501\")))"
    ));
    assert!(!text.contains("deny default") && !text.contains("xpc"));
    assert!(
        !text.contains("(deny network*)") && !text.contains("mach"),
        "{text}"
    );
    let offline = spelled(&open(Path::new("/w"), Hiding::default(), false));
    assert!(
        offline.starts_with(
            "(version 1)\n(allow default)\n(deny network*)\n(deny mach-lookup)\n\
(deny lsopen job-creation)\n(allow mach-lookup\n"
        ),
        "{offline}"
    );
    assert!(offline.contains("(global-name \"com.apple.cfprefsd.agent\")"));
}
