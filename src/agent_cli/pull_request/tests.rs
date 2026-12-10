use super::*;
use std::os::unix::fs::PermissionsExt;

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@localhost"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(root)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

/// A `gh` that writes `listed`, or fails when it is `None`, and records its arguments.
fn gh(bin: &Path, listed: Option<&str>) {
    let body = match listed {
        Some(listed) => format!("echo '{listed}'"),
        None => "echo 'not logged in' >&2; exit 1".to_owned(),
    };
    let script = bin.join("gh");
    let log = bin.join("gh.log");
    std::fs::write(
        &script,
        format!("#!/bin/sh\necho \"$@\" >> '{}'\n{body}\n", log.display()),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn only_one_open_pull_request_from_a_github_branch_is_shown() {
    let guard = Scratch(
        std::env::temp_dir().join(format!("scramjet-rs-pull-request-{}", std::process::id())),
    );
    let scratch = &guard.0;
    let _ = std::fs::remove_dir_all(scratch);
    let (root, bin) = (scratch.join("repo"), scratch.join("bin"));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    let mut path = OsString::from(&bin);
    path.push(":");
    path.push(std::env::var_os("PATH").unwrap_or_default());
    let look = || lookup(&root, Some(&path));

    // Not a repository yet.
    gh(&bin, Some(r#"[{"number":72}]"#));
    assert_eq!(look(), None);
    git(&root, &["init", "-q"]);
    git(&root, &["commit", "-q", "--allow-empty", "-m", "start"]);
    git(&root, &["checkout", "-q", "-b", "feature/x"]);
    // No `origin`, then one elsewhere than GitHub: `gh` is not asked.
    assert_eq!(look(), None);
    git(
        &root,
        &["remote", "add", "origin", "https://gitlab.com/o/r.git"],
    );
    assert_eq!(look(), Some(("feature/x".into(), None)));
    assert!(!bin.join("gh.log").exists());

    git(
        &root,
        &["remote", "set-url", "origin", "git@github.com:o/r.git"],
    );
    assert_eq!(look(), Some(("feature/x".into(), Some(72))));
    let asked = std::fs::read_to_string(bin.join("gh.log")).unwrap();
    assert_eq!(
        asked,
        "pr list --head feature/x --state open --json number\n"
    );
    for listed in [
        Some("[]"),
        Some(r#"[{"number":1},{"number":2}]"#),
        Some("{"),
        None,
    ] {
        gh(&bin, listed);
        assert_eq!(look(), Some(("feature/x".into(), None)), "{listed:?}");
    }

    // A detached `HEAD` has no branch to show one for.
    gh(&bin, Some(r#"[{"number":72}]"#));
    git(&root, &["checkout", "-q", "--detach"]);
    assert_eq!(look(), None);
}

#[test]
fn a_program_that_hangs_is_stopped() {
    let guard = Scratch(std::env::temp_dir().join(format!(
        "scramjet-rs-pull-request-hang-{}",
        std::process::id()
    )));
    std::fs::create_dir_all(&guard.0).unwrap();
    let started = Instant::now();
    // What it started is stopped too, so that its output ends.
    assert_eq!(
        run(&guard.0, None, "sh", &["-c", "sleep 30 & sleep 30"]),
        None
    );
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_lookup_counts_only_for_the_branch_it_read() {
    let pull = PullRequest::new(Path::new("/"));
    *pull.found.lock().unwrap() = Some(("main".into(), Some(5)));
    assert_eq!(pull.of("main"), Some(5));
    assert_eq!(pull.of("other"), None);
}
