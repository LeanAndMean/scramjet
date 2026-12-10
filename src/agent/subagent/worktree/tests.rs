use super::*;

fn commit(root: &Path) {
    let commit = [
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@t",
        "commit",
        "-qm",
        "a",
    ];
    git(root, &commit).unwrap();
}

fn repository(root: &Path) {
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/a.txt"), "a\n").unwrap();
    git(root, &["init", "-q"]).unwrap();
    git(root, &["add", "."]).unwrap();
    commit(root);
}

#[test]
fn a_later_start_finishes_the_worktrees_of_a_run_that_ended_first() {
    let scratch =
        std::env::temp_dir().join(format!("scramjet-worktree-sweep-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(scratch.clone());
    let base = std::fs::canonicalize(&scratch).unwrap();
    let (project, state) = (base.join("project"), base.join("state"));
    repository(&project);
    let branch = |name: &str| git(&project, &["branch", "--list", name]).unwrap();
    // Another test's process forked before it execs holds a dropped record's lock a moment.
    let swept = || {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let held = std::fs::read_dir(directory(&state, &project)).unwrap();
            let held =
                (held.flatten()).any(|entry| entry.path().extension() == Some("lock".as_ref()));
            let said = sweep(&state, &project);
            if !said.is_empty() || !held || std::time::Instant::now() > end {
                return said;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };

    // A finished worktree leaves no record; a live one's is locked, so it is passed over.
    let (finished, _) = Worktree::add(&project, &project, &state).unwrap();
    assert!(record_path(&finished.path).exists());
    assert_eq!(finished.finish(None), None);
    assert!(!record_path(&finished.path).exists());
    let (unchanged, _) = Worktree::add(&project, &project, &state).unwrap();
    assert_eq!(sweep(&state, &project), Vec::<String>::new());
    assert!(unchanged.path.exists());

    // Its process gone (the lock with it), an unchanged one goes with its branch and record.
    let (path, name) = (unchanged.path.clone(), unchanged.branch.clone());
    drop(unchanged);
    let said = swept();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with("Removed the unchanged worktree "),
        "{}",
        said[0]
    );
    assert!(!path.exists() && !record_path(&path).exists());
    assert!(branch(&name).is_empty());

    // A changed one stays, said once.
    let (changed, cwd) = Worktree::add(&project, &project, &state).unwrap();
    std::fs::write(cwd.join("new.txt"), "new\n").unwrap();
    let (path, name) = (changed.path.clone(), changed.branch.clone());
    drop(changed);
    let said = swept();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with(
            "A subagent's run ended before its worktree was finished. Worktree kept with \
                 uncommitted changes: "
        ),
        "{}",
        said[0]
    );
    assert!(path.join("new.txt").exists() && !branch(&name).is_empty());
    assert_eq!(sweep(&state, &project), Vec::<String>::new());

    // Removed before its process ended, its branch as made and its record go too.
    let (removed, _) = Worktree::add(&project, &project, &state).unwrap();
    let shown = removed.path.to_string_lossy().into_owned();
    git(&project, &["worktree", "remove", "--force", &shown]).unwrap();
    let (path, name) = (removed.path.clone(), removed.branch.clone());
    drop(removed);
    assert_eq!(swept(), Vec::<String>::new());
    assert!(branch(&name).is_empty() && !record_path(&path).exists());

    // Deleted by hand, its entry goes but not that of the user's own worktree deleted so.
    let theirs = base.join("theirs");
    let shown = theirs.to_string_lossy().into_owned();
    git(&project, &["worktree", "add", "-q", "-b", "theirs", &shown]).unwrap();
    std::fs::remove_dir_all(&theirs).unwrap();
    let (deleted, _) = Worktree::add(&project, &project, &state).unwrap();
    std::fs::remove_dir_all(&deleted.path).unwrap();
    let (path, name) = (deleted.path.clone(), deleted.branch.clone());
    drop(deleted);
    assert_eq!(swept(), Vec::<String>::new());
    assert!(branch(&name).is_empty() && !record_path(&path).exists());
    let listed = git(&project, &["worktree", "list", "--porcelain"]).unwrap();
    assert!(listed.contains(&shown), "{listed}");

    // A record that cannot be read is left alone.
    let unreadable = directory(&state, &project).join("agent-0.lock");
    std::fs::write(&unreadable, "").unwrap();
    assert_eq!(sweep(&state, &project), Vec::<String>::new());
    assert!(unreadable.exists());
}

#[test]
fn an_unchanged_worktree_goes_and_a_changed_one_stays_with_its_branch() {
    let scratch = std::env::temp_dir().join(format!("scramjet-worktree-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(scratch.clone());
    // macOS's temporary directory is under the `/var` symlink.
    let base = std::fs::canonicalize(&scratch).unwrap();
    let (project, state) = (base.join("project"), base.join("state"));
    repository(&project);
    let (unchanged, cwd) = Worktree::add(&project, &project.join("src"), &state).unwrap();
    assert_eq!(cwd, unchanged.path.join("src"));
    assert!(cwd.join("a.txt").exists());
    assert!(unchanged.path.starts_with(state.join("worktrees")));
    assert_eq!(unchanged.finish(None), None);
    assert!(!unchanged.path.exists());
    let branches = git(&project, &["branch", "--list", &unchanged.branch]).unwrap();
    assert!(branches.is_empty(), "{branches}");

    // Files git ignores alone leave it unchanged, and the note names what went with it.
    std::fs::write(project.join(".gitignore"), "out/\n.env\n").unwrap();
    git(&project, &["add", ".gitignore"]).unwrap();
    commit(&project);
    let (ignoring, cwd) = Worktree::add(&project, &project, &state).unwrap();
    std::fs::create_dir_all(cwd.join("out/notes")).unwrap();
    std::fs::write(cwd.join("out/notes/a.md"), "a\n").unwrap();
    std::fs::write(cwd.join(".env"), "A=1\n").unwrap();
    let note = ignoring.finish(None).unwrap();
    assert!(
        note.ends_with("was removed with the files git ignores in it: .env, out/"),
        "{note}"
    );
    assert!(!ignoring.path.exists());

    let (changed, cwd) = Worktree::add(&project, &project, &state).unwrap();
    std::fs::write(cwd.join("new.txt"), "new\n").unwrap();
    let note = changed.finish(None).unwrap();
    assert!(
        note.starts_with("Worktree kept with uncommitted changes: "),
        "{note}"
    );
    assert!(note.contains(&changed.branch), "{note}");
    assert!(!note.contains("Your sandbox"), "{note}");
    // A main agent in workspace-write can write the project's .git but not the worktree;
    // granted it, it can remove the worktree itself. In read-only it can write neither.
    let mut sandbox = Sandbox {
        mode: crate::agent::sandbox::SandboxMode::WorkspaceWrite,
        network: false,
        writable: Vec::new(),
    };
    let note = changed.finish(Some((&sandbox, &project))).unwrap();
    let read_only = format!(
        "\nYour sandbox keeps {} read-only, so that command fails in it: ask the user to \
make it writable",
        changed.path.display()
    );
    assert!(note.contains(&read_only), "{note}");
    sandbox.writable = vec![changed.path.clone()];
    let note = changed.finish(Some((&sandbox, &project))).unwrap();
    assert!(!note.contains("Your sandbox"), "{note}");
    sandbox.mode = crate::agent::sandbox::SandboxMode::ReadOnly;
    let note = changed.finish(Some((&sandbox, &project))).unwrap();
    let git_dir = crate::os::canonicalize(&project.join(".git")).unwrap();
    let read_only = format!(
        "\nYour sandbox keeps {} read-only, so that command fails in it: ask the user to \
make it writable",
        git_dir.display()
    );
    assert!(note.contains(&read_only), "{note}");
    assert!(changed.path.join("new.txt").exists());
    assert!(!project.join("new.txt").exists());

    // A directory HEAD lacks is made; one a symlink in HEAD leads out of is refused.
    std::fs::create_dir_all(project.join("untracked")).unwrap();
    let (made, cwd) = Worktree::add(&project, &project.join("untracked"), &state).unwrap();
    assert_eq!(cwd, made.path.join("untracked"));
    assert!(cwd.is_dir());
    assert_eq!(made.finish(None), None);
    std::fs::remove_dir(project.join("untracked")).unwrap();
    std::os::unix::fs::symlink(&base, project.join("out")).unwrap();
    git(&project, &["add", "out"]).unwrap();
    commit(&project);
    std::fs::remove_file(project.join("out")).unwrap();
    std::fs::create_dir(project.join("out")).unwrap();
    let error = Worktree::add(&project, &project.join("out"), &state)
        .err()
        .unwrap();
    assert!(
        error.ends_with("is not a directory in the worktree"),
        "{error}"
    );
    // A chain's later step in another repository is not run in this one's worktree.
    let other = base.join("other");
    repository(&other);
    let (shared, _) = Worktree::add(&project, &project, &state).unwrap();
    let error = shared.inside(&other.join("src")).unwrap_err();
    assert!(
        error.ends_with("the repository of the chain's worktree"),
        "{error}"
    );
    assert_eq!(shared.finish(None), None);

    // Files in a submodule's directory, which git status does not see, keep the worktree.
    let module = base.join("module");
    repository(&module);
    let url = module.to_string_lossy();
    let add = [
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "add",
        "-q",
        &url,
        "m",
    ];
    git(&project, &add).unwrap();
    commit(&project);
    let (untouched, _) = Worktree::add(&project, &project, &state).unwrap();
    assert_eq!(untouched.finish(None), None);
    let (written, cwd) = Worktree::add(&project, &project, &state).unwrap();
    std::fs::write(cwd.join("m/new.txt"), "new\n").unwrap();
    let note = written.finish(None).unwrap();
    assert!(
        note.starts_with("Worktree kept with uncommitted changes"),
        "{note}"
    );
    assert!(cwd.join("m/new.txt").exists());

    let outside = base.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    let error = Worktree::add(&outside, &outside, &state).err().unwrap();
    assert!(
        error.starts_with("isolation \"worktree\" needs a git repository"),
        "{error}"
    );
}
