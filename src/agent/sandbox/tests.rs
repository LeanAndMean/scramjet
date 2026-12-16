use super::super::tools::run_sandboxed;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

#[test]
fn a_linked_worktrees_git_directories_are_found_from_below_and_left_where_granted() {
    let base = std::env::temp_dir().join(format!("scramjet-linked-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(base.clone());
    let (main, linked) = (base.join("main"), base.join("linked"));
    std::fs::create_dir_all(&main).unwrap();
    let git = |arguments: &[&str]| {
        let status = std::process::Command::new("git")
            .arg("-C")
            .arg(&main)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(arguments)
            .status()
            .unwrap();
        assert!(status.success());
    };
    git(&["init", "-q"]);
    git(&["commit", "-q", "--allow-empty", "-m", "a"]);
    git(&["worktree", "add", "-q", &linked.to_string_lossy()]);
    std::fs::create_dir(linked.join("src")).unwrap();
    let common = std::fs::canonicalize(main.join(".git")).unwrap();
    let below = std::fs::canonicalize(linked.join("src")).unwrap();
    let found = super::linked_git(&below, &[]);
    assert!(found.contains(&common), "{found:?}");
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(
        super::linked_git(&below, std::slice::from_ref(&common)),
        Vec::<std::path::PathBuf>::new()
    );
    assert_eq!(
        super::linked_git(&std::fs::canonicalize(&main).unwrap(), &[]),
        Vec::<std::path::PathBuf>::new()
    );
}

#[test]
fn subagents_write_in_their_directories_only_where_the_main_sandbox_does_too() {
    use super::{Sandbox, SandboxMode, Subagents};
    let base = std::env::temp_dir().join(format!("scramjet-writers-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(base.clone());
    let (project, scratch) = (base.join("project"), base.join("scratch"));
    for directory in [&project, &scratch] {
        std::fs::create_dir_all(directory).unwrap();
    }
    let real = |path: &std::path::Path| std::fs::canonicalize(path).unwrap();
    let subagents = Subagents {
        writable: vec![scratch.clone(), "/proc".into(), base.join("gone")],
        ..Default::default()
    };
    let (writer, said) = subagents.writer(&project, &project, None, false);
    let writer = writer.unwrap();
    assert_eq!(writer.mode, SandboxMode::ReadOnly);
    assert_eq!(writer.writable_roots(&project), [real(&scratch)]);
    assert_eq!(said.len(), 2, "{said:?}");
    let proc = match cfg!(target_os = "linux") {
        true => "/proc: the sandbox keeps /proc its own",
        false => "/proc: No such file or directory",
    };
    assert!(said[0].starts_with(proc), "{said:?}");
    let main = Sandbox {
        mode: SandboxMode::WorkspaceWrite,
        network: false,
        writable: Vec::new(),
    };
    let (writer, said) = subagents.writer(&project, &project, Some(&main), false);
    assert!(
        writer
            .unwrap_err()
            .starts_with("the main agent's sandbox leaves")
    );
    assert!(
        said[0].ends_with("as the main agent's sandbox leaves it, or some of it, read-only"),
        "{said:?}"
    );
    let both = Subagents {
        mode: SandboxMode::WorkspaceWrite,
        ..subagents
    };
    let writer = both
        .writer(&project, &project, Some(&main), false)
        .0
        .unwrap();
    let read_only = Sandbox {
        mode: SandboxMode::ReadOnly,
        ..main
    };
    assert!(
        both.writer(&project, &project, Some(&read_only), false)
            .0
            .is_err()
    );
    let own = both
        .writer(&project, &project, Some(&read_only), true)
        .0
        .unwrap();
    assert_eq!(own.writable_roots(&project), [real(&project)]);
    assert_eq!(writer.writable_roots(&project), [real(&project)]);
    let (none, _) = Subagents::default().writer(&project, &project, None, true);
    assert!(none.unwrap_err().ends_with("(sandbox.subagents.mode)"));
    // Above the project, in a directory the main agent may write: the project's `.git`,
    // which the main agent keeps read-only, is not the child's to write.
    std::fs::create_dir(project.join(".git")).unwrap();
    let granted = Sandbox {
        mode: SandboxMode::WorkspaceWrite,
        network: false,
        writable: vec![real(&base)],
    };
    assert!(granted.check_write(&project, &base).is_ok());
    let workspace = Subagents {
        mode: SandboxMode::WorkspaceWrite,
        ..Default::default()
    };
    let (above, _) = workspace.writer(&project, &base, Some(&granted), false);
    assert!(above.unwrap_err().contains("or some of it, read-only"));
    let (sibling, _) = workspace.writer(&project, &scratch, Some(&granted), false);
    assert_eq!(sibling.unwrap().mode, SandboxMode::WorkspaceWrite);
    let read_only_project = Sandbox {
        mode: SandboxMode::ReadOnly,
        ..granted
    };
    let (above, _) = workspace.writer(&project, &base, Some(&read_only_project), false);
    assert!(above.is_err());
}

#[test]
fn sandboxed_commands_read_but_cannot_write_or_connect() {
    super::available().expect("bubblewrap works here");
    let root = std::env::temp_dir().join(format!("scramjet-sandbox-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(root.clone());
    std::fs::write(root.join("kept.txt"), "original\n").unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let cancel = AtomicBool::new(false);
    let script = format!(
        "pwd; cat kept.txt; echo changed > kept.txt; truncate -s0 kept.txt; touch new.txt; \
touch ~/.scramjet-sandbox-probe; echo private > /tmp/x && cat /tmp/x; \
(exec 3<>/dev/tcp/127.0.0.1/{port}) 2>/dev/null && echo connected || echo no network; true"
    );
    let ran = run_sandboxed(
        &root,
        &script,
        &super::Hidden::current(&[], &Default::default()),
        false,
        None,
        &cancel,
        &mut |_| {},
    )
    .unwrap();
    let output = ran.tool_output();
    assert!(!output.failed, "{}", output.text);
    let lines: Vec<&str> = output.text.lines().collect();
    // macOS's temporary directory is under /var, a link to /private/var.
    let real = std::fs::canonicalize(&root).unwrap();
    assert_eq!(lines[0], real.display().to_string());
    assert_eq!(lines[1], "original");
    assert!(
        output.text.contains(crate::agent::tests::REFUSED_WRITE),
        "{}",
        output.text
    );
    assert!(
        output.text.contains("private\nno network"),
        "{}",
        output.text
    );
    assert_eq!(
        std::fs::read_to_string(root.join("kept.txt")).unwrap(),
        "original\n"
    );
    assert!(!root.join("new.txt").exists());
    let home = std::env::home_dir().unwrap();
    assert!(!home.join(".scramjet-sandbox-probe").exists());
}

#[cfg(target_os = "linux")]
#[test]
fn an_agents_commands_keep_their_tmp_apart_from_the_users_and_other_agents() {
    super::available().expect("bubblewrap works here");
    let root = std::env::temp_dir().join(format!("scramjet-scratch-{}", std::process::id()));
    let _root = crate::agent::tests::ScratchDir::new(root.clone());
    let users = std::env::temp_dir().join(format!("scramjet-users-{}", std::process::id()));
    std::fs::write(&users, "yours\n").unwrap();
    let cancel = AtomicBool::new(false);
    let run = |scratch: &std::sync::Arc<super::Scratch>, script: &str| {
        let hidden = super::Hidden::current(&[], &Default::default()).scratch(scratch);
        let ran = run_sandboxed(&root, script, &hidden, false, None, &cancel, &mut |_| {});
        ran.unwrap().tool_output().text
    };
    let agent = std::sync::Arc::new(super::Scratch::default());
    let other = std::sync::Arc::new(super::Scratch::default());
    let shown = format!("cat {} 2>&1 || echo unseen", users.display());
    assert!(run(&agent, &shown).contains("unseen"));
    run(&agent, "echo kept > /tmp/x.py");
    assert_eq!(run(&agent, "cat /tmp/x.py").trim(), "kept");
    assert!(run(&other, "cat /tmp/x.py 2>&1 || echo unseen").contains("unseen"));
    let directory = agent.path().unwrap().to_owned();
    assert!(directory.join("x.py").is_file());
    drop(agent);
    assert!(!directory.exists());
    std::fs::remove_file(&users).unwrap();
}

#[test]
fn protected_names_reached_in_other_case_are_found_on_a_drive_that_ignores_case() {
    use super::{Sandbox, SandboxMode};
    let sandbox = Sandbox {
        mode: SandboxMode::WorkspaceWrite,
        network: false,
        writable: Vec::new(),
    };
    let linux = std::env::temp_dir().join(format!("scramjet-case-{}", std::process::id()));
    let _linux = crate::agent::tests::ScratchDir::new(linux.clone());
    std::fs::create_dir_all(linux.join(".scramjet")).unwrap();
    assert_eq!(
        sandbox.other_spellings(&linux),
        Vec::<std::path::PathBuf>::new()
    );
    assert_eq!(sandbox.spelling_warning(&linux), None);
    // WSL's Windows drive, which ignores case; skipped where there is none.
    let windows = std::path::Path::new("/mnt/c/Users/Public");
    if !cfg!(target_os = "linux") || !windows.is_dir() {
        return;
    }
    let root = windows.join(format!("scramjet-case-{}", std::process::id()));
    let _windows = crate::agent::tests::ScratchDir::new(root.clone());
    for directory in [".scramjet/commands", ".git", "src"] {
        std::fs::create_dir_all(root.join(directory)).unwrap();
    }
    let real = std::fs::canonicalize(&root).unwrap();
    assert_eq!(
        sandbox.other_spellings(&root),
        [real.join(".git"), real.join(".scramjet")]
    );
    let warning = sandbox.spelling_warning(&root).unwrap();
    assert!(
        warning.starts_with("Sandbox: this drive ignores case, so commands can change .git and .scramjet, read-only only as spelled, through other spellings (.GIT,"),
        "{warning}"
    );
    // What it says holds: in the sandbox, the other spelling writes the protected directory.
    let hidden = super::Hidden::current(&[], &Default::default());
    let output = super::sandboxed(&root, "touch .SCRAMJET/commands/x.md", &hidden, &sandbox)
        .unwrap()
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(root.join(".scramjet/commands/x.md").exists());
}

#[test]
fn the_main_agents_sandbox_writes_only_the_project_but_what_git_runs() {
    use super::{Sandbox, SandboxMode};
    let home = std::env::temp_dir().join(format!("scramjet-workspace-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    let root = home.join("project");
    for directory in [".git/hooks", ".scramjet", ".claude/commands", "src"] {
        std::fs::create_dir_all(root.join(directory)).unwrap();
    }
    std::fs::write(root.join(".git/config"), "[core]\n").unwrap();
    std::fs::write(home.join(".netrc"), "SECRET-netrc\n").unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let windows = std::path::Path::new("/mnt/c/Users/Public");
    let probe = windows.join(format!("scramjet-sandbox-{}", std::process::id()));
    let script = format!(
        "echo made > src/made.txt && echo wrote; echo staged > .git/index; \
mv .git moved; echo '[alias]' >> .git/config; rm .git/config; mv .git/hooks .git/h2; \
touch .git/hooks/pre-commit .scramjet/autonomy.yaml .claude/commands/x.md ../outside {probe}; \
cat ../.netrc; echo private > /tmp/x && cat /tmp/x; \
(exec 3<>/dev/tcp/127.0.0.1/{port}) 2>/dev/null && echo connected || echo no network; \
echo $(ls /run/WSL 2>/dev/null | wc -l); cmd.exe /c echo windows 2>/dev/null; true",
        probe = probe.display()
    );
    let hidden = super::Hidden::under(&home, Vec::new());
    for (mode, network, wrote, net) in [
        (SandboxMode::WorkspaceWrite, true, "wrote\n", "connected"),
        (SandboxMode::ReadOnly, false, "", "no network"),
    ] {
        let sandbox = Sandbox {
            mode,
            network,
            writable: Vec::new(),
        };
        let output = super::sandboxed(&root, &script, &hidden, &sandbox)
            .unwrap()
            .output()
            .unwrap();
        let _ = std::fs::remove_file(&probe);
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            format!("{wrote}private\n{net}\n0\n"),
            "{mode:?}: {errors}"
        );
        assert!(!errors.contains("SECRET"), "{errors}");
        assert_eq!(
            std::fs::read_to_string(root.join(".git/config")).unwrap(),
            "[core]\n"
        );
        // The rest of the Git directory is the project's, for commands to commit.
        let staged = std::fs::remove_file(root.join(".git/index")).is_ok();
        assert_eq!(staged, mode == SandboxMode::WorkspaceWrite);
        // macOS's temporary directory, which holds this project, stays writable, as Codex's.
        let outside = cfg!(not(target_os = "macos")).then_some("../outside");
        for left in [
            ".git/hooks/pre-commit",
            ".git/h2",
            "moved",
            ".scramjet/autonomy.yaml",
        ]
        .into_iter()
        .chain(outside)
        {
            assert!(!root.join(left).exists(), "{mode:?}: {left}");
        }
    }
    assert!(root.join("src/made.txt").exists());
    assert!(root.join(".claude/commands/x.md").exists());
}

#[test]
fn bash_in_the_sandbox_writes_the_granted_directories() {
    use super::{Sandbox, SandboxMode};
    if super::available().is_err() {
        return;
    }
    let home = std::env::temp_dir().join(format!("scramjet-grants-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    let root = home.join("project");
    // A repository in `build`, whose `.git` stays read-only in it, must not make the project
    // writable when `..` is granted too.
    for directory in ["project/build/.git", "other/.git", "other/src"] {
        std::fs::create_dir_all(home.join(directory)).unwrap();
    }
    let files = [
        "a",
        "build/a",
        "../other/src/a",
        "../other/.git/config",
        "../a",
    ];
    let script = format!(
        "for f in {}; do echo x > $f; done 2>/dev/null; true",
        files.join(" ")
    );
    let hidden = super::Hidden::under(&home, Vec::new());
    // Which files the command wrote, as seen outside the sandbox.
    let run = |sandbox: &Sandbox| {
        super::sandboxed(&root, &script, &hidden, sandbox)
            .unwrap()
            .output()
            .unwrap();
        let written = files.into_iter().filter(|file| root.join(file).exists());
        let written: Vec<_> = written.collect();
        for file in &written {
            std::fs::remove_file(root.join(file)).unwrap();
        }
        written
    };
    let mut sandbox = Sandbox {
        mode: SandboxMode::WorkspaceWrite,
        network: false,
        writable: Vec::new(),
    };
    sandbox.grant(&root, "../other").unwrap();
    // macOS's temporary directory, which holds `..`, stays writable, as Codex's.
    let parent = cfg!(target_os = "macos").then_some("../a");
    let expected: Vec<_> = ["a", "build/a", "../other/src/a"]
        .into_iter()
        .chain(parent)
        .collect();
    assert_eq!(run(&sandbox), expected);
    // Read-only: the project too inside a granted directory, but what is granted in it. A
    // repository nested in a granted directory is not its own, so it stays writable.
    let mut sandbox = Sandbox {
        mode: SandboxMode::ReadOnly,
        ..sandbox
    };
    sandbox.writable.clear();
    sandbox.grant(&root, "build").unwrap();
    sandbox.grant(&root, "..").unwrap();
    let written = ["build/a", "../other/src/a", "../other/.git/config", "../a"];
    assert_eq!(run(&sandbox), written);
}

#[test]
fn a_read_only_project_in_a_granted_directory_cannot_be_moved_out_of_its_mount() {
    use super::{Sandbox, SandboxMode};
    if super::available().is_err() {
        return;
    }
    let home = std::env::temp_dir().join(format!("scramjet-pinned-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    let root = home.join("repos/project");
    std::fs::create_dir_all(&root).unwrap();
    let hidden = super::Hidden::under(&home, Vec::new());
    let mut sandbox = Sandbox {
        mode: SandboxMode::ReadOnly,
        network: false,
        writable: Vec::new(),
    };
    sandbox.grant(&root, "../..").unwrap();
    let script = "mv ../../repos ../../moved 2>/dev/null; echo x > ../../moved/project/a; true";
    super::sandboxed(&root, script, &hidden, &sandbox)
        .unwrap()
        .output()
        .unwrap();
    assert!(root.is_dir());
    assert!(!home.join("moved").exists());
}

#[test]
fn the_main_agents_sandbox_refuses_writes_it_does_not_allow() {
    use super::{Sandbox, SandboxMode};
    let home = std::env::temp_dir().join(format!("scramjet-writes-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    let root = home.join("project");
    std::fs::create_dir_all(root.join(".git/hooks")).unwrap();
    std::fs::write(root.join(".git/config"), "").unwrap();
    std::fs::create_dir_all(home.join("elsewhere")).unwrap();
    std::os::unix::fs::symlink(home.join("elsewhere"), root.join("out")).unwrap();
    std::os::unix::fs::symlink(root.join(".git/hooks/pre-commit"), root.join("hook")).unwrap();
    std::os::unix::fs::symlink(home.join("elsewhere/new"), root.join("away")).unwrap();
    std::os::unix::fs::symlink(root.join("loop"), root.join("loop")).unwrap();
    let write = Sandbox {
        mode: SandboxMode::WorkspaceWrite,
        network: true,
        writable: Vec::new(),
    };
    let read = Sandbox {
        mode: SandboxMode::ReadOnly,
        ..write.clone()
    };
    assert!(write.check_write(&root, &root.join("src/new/a.rs")).is_ok());
    let refused = |sandbox: &Sandbox, path: &str| {
        sandbox
            .check_write(&root, &root.join(path))
            .expect_err(path)
    };
    assert!(refused(&read, "a.rs").ends_with("the sandbox is read-only (--sandbox read-only)"));
    for path in ["../a.rs", "out/a.rs", "out/new/a.rs"] {
        assert!(
            refused(&write, path).contains("outside the project"),
            "{path}"
        );
    }
    for path in [".git/config", ".git/hooks/pre-commit"] {
        assert!(refused(&write, path).contains("kept read-only"), "{path}");
    }
    for path in [".scramjet/agents/a.md", ".agents"] {
        assert!(refused(&write, path).contains("kept read-only"), "{path}");
    }
    for path in [".Git/config", ".SCRAMJET/agents/a.md", ".Agents"] {
        assert!(refused(&write, path).contains("kept read-only"), "{path}");
    }
    for path in [
        ".git/info/exclude",
        ".git/config.lock",
        ".claude/commands/x.md",
        "src/.agents",
    ] {
        assert!(write.check_write(&root, &root.join(path)).is_ok(), "{path}");
    }
    for path in ["hook", "away", "away/a.rs", "loop"] {
        assert!(refused(&write, path).contains("points nowhere"), "{path}");
    }
}

#[test]
fn a_git_directory_is_writable_but_its_hooks_and_configuration() {
    use super::{Sandbox, SandboxMode};
    let home = std::env::temp_dir().join(format!("scramjet-gitdir-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    let root = home.join("project");
    std::fs::create_dir_all(&root).unwrap();
    let git = |args: &[&str]| {
        let mut git = std::process::Command::new("git");
        let output = git.args(args).current_dir(&root).output().unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    };
    git(&["init", "-q"]);
    let root = std::fs::canonicalize(&root).unwrap();
    let mut sandbox = Sandbox {
        mode: SandboxMode::WorkspaceWrite,
        network: false,
        writable: Vec::new(),
    };
    let (config, hooks) = (root.join(".git/config"), root.join(".git/hooks"));
    assert_eq!(
        sandbox.protected_paths(&root),
        [config.clone(), hooks.clone()]
    );
    if super::available().is_ok() {
        let before = std::fs::read_to_string(&config).unwrap();
        let script = "echo one > a && git add a && \
git -c user.name=t -c user.email=t@example.com -c commit.gpgsign=false commit -qm one && \
git checkout -qb next && echo committed; git config core.fsmonitor /tmp/run; \
echo exit > .git/hooks/pre-commit; mv .git/hooks .git/h2; mv .git moved; true";
        let hidden = super::Hidden::under(&home, Vec::new());
        let output = super::sandboxed(&root, script, &hidden, &sandbox)
            .unwrap()
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "committed\n",
            "{errors}"
        );
        assert_eq!(git(&["log", "--format=%s"]), "one");
        assert_eq!(git(&["rev-parse", "--abbrev-ref", "HEAD"]), "next");
        assert_eq!(std::fs::read_to_string(&config).unwrap(), before);
        for left in [".git/hooks/pre-commit", ".git/h2", "moved"] {
            assert!(!root.join(left).exists(), "{left}");
        }
    }
    // Granted by name, all of it is writable; a directory in it already is.
    let already = sandbox.grant(&root, ".git/info").unwrap_err();
    assert!(already.ends_with("already writable"), "{already}");
    assert_eq!(sandbox.grant(&root, ".git"), Ok(root.join(".git")));
    assert!(sandbox.protected_paths(&root).is_empty());
    assert!(sandbox.check_write(&root, &config).is_ok());
    assert_eq!(sandbox.revoke(&root, ".git"), Some(root.join(".git")));
    // Without its hooks, or with a symlink for them, no mount would hold the name.
    std::fs::rename(&hooks, root.join("hooks")).unwrap();
    assert_eq!(sandbox.protected_paths(&root), [root.join(".git")]);
    std::os::unix::fs::symlink(root.join("hooks"), &hooks).unwrap();
    assert_eq!(sandbox.protected_paths(&root), [root.join(".git")]);
    let refused = sandbox.check_write(&root, &root.join(".git/index"));
    assert!(refused.unwrap_err().contains("kept read-only"));
}

#[test]
fn granted_directories_are_writable_but_their_own_protected_paths() {
    use super::{Sandbox, SandboxMode};
    let home = std::env::temp_dir().join(format!("scramjet-granted-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    let root = home.join("project");
    for directory in ["project/.git", "project/build", "other/.git", "other/src"] {
        std::fs::create_dir_all(home.join(directory)).unwrap();
    }
    std::fs::write(home.join("file"), "").unwrap();
    let home = std::fs::canonicalize(home).unwrap();
    let mut sandbox = Sandbox {
        mode: SandboxMode::WorkspaceWrite,
        network: false,
        writable: Vec::new(),
    };
    let allowed = |sandbox: &Sandbox, path: &str| sandbox.check_write(&root, &home.join(path));
    assert!(allowed(&sandbox, "other/a.rs").is_err());
    assert_eq!(sandbox.grant(&root, "../other"), Ok(home.join("other")));
    assert!(
        sandbox
            .grant(&root, "../other/src")
            .unwrap_err()
            .ends_with("already writable")
    );
    assert!(
        sandbox
            .grant(&root, "../file")
            .unwrap_err()
            .ends_with("not a directory")
    );
    assert!(
        sandbox
            .grant(&root, "build")
            .unwrap_err()
            .ends_with("already writable")
    );
    assert_eq!(
        allowed(&sandbox, "other/src/a.rs").unwrap(),
        (home.join("other/src/a.rs"), home.join("other"))
    );
    assert!(allowed(&sandbox, "other/.git/config").is_err());
    let kept = sandbox.protected_paths(&root);
    assert_eq!(kept, [home.join("other/.git"), home.join("project/.git")]);
    // A protected directory granted by name is writable.
    assert_eq!(sandbox.grant(&root, ".git"), Ok(home.join("project/.git")));
    assert!(allowed(&sandbox, "project/.git/config").is_ok());
    assert_eq!(sandbox.protected_paths(&root), [home.join("other/.git")]);
    // In read-only, the project stays read-only inside a granted directory, and a directory
    // granted inside it is writable.
    let mut read = Sandbox {
        mode: SandboxMode::ReadOnly,
        network: false,
        writable: Vec::new(),
    };
    assert!(allowed(&read, "project/build/a").is_err());
    read.grant(&root, "build").unwrap();
    read.grant(&root, "..").unwrap();
    assert!(allowed(&read, "project/build/a").is_ok());
    assert!(
        allowed(&read, "project/a")
            .unwrap_err()
            .contains("read-only there")
    );
    assert!(allowed(&read, "other/a").is_ok());
    assert_eq!(read.revoke(&root, ".."), Some(home.clone()));
    assert!(allowed(&read, "other/a").is_err());
    // The project granted itself in read-only is writable, as bubblewrap mounts it.
    read.grant(&root, ".").unwrap();
    assert!(allowed(&read, "project/a").is_ok());
    assert_eq!(read.read_only_project(&root), None);
    // A grant inside what stays read-only would not take; the sandbox's own are refused.
    let mut write = Sandbox {
        mode: SandboxMode::WorkspaceWrite,
        network: false,
        writable: Vec::new(),
    };
    std::fs::create_dir_all(root.join(".git/hooks")).unwrap();
    let refused = write.grant(&root, ".git/hooks").unwrap_err();
    let kept = home.join("project/.git");
    assert!(refused.ends_with(&format!("grant {} itself", kept.display())));
    // The others are bubblewrap's own mounts, which macOS has not (`/run`) or links (`/tmp`).
    let linux = cfg!(target_os = "linux").then_some(["/run", "/tmp", "/proc/self"]);
    for own in std::iter::once("/").chain(linux.into_iter().flatten()) {
        assert!(
            write
                .grant(&root, own)
                .unwrap_err()
                .contains("the sandbox keeps"),
            "{own}"
        );
    }
    assert_eq!(
        write.grant(&root, &home.display().to_string()),
        Ok(home.clone())
    );
}

#[test]
fn the_main_agents_sandbox_protects_only_the_projects_own_repository() {
    use super::{Sandbox, SandboxMode};
    let home = std::env::temp_dir().join(format!("scramjet-nested-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    let root = home.join("project");
    for directory in [
        "gitdirs/main/hooks",
        "gitdirs/main/worktrees/project",
        "vendor/lib/.git/hooks",
        "build/_deps/fetched/.git/hooks",
        "secrets/.git",
    ] {
        std::fs::create_dir_all(root.join(directory)).unwrap();
    }
    // The project is a worktree whose Git directory, and the common one, are in it.
    std::fs::write(
        root.join(".git"),
        "gitdir: gitdirs/main/worktrees/project\n",
    )
    .unwrap();
    std::fs::write(
        root.join("gitdirs/main/worktrees/project/commondir"),
        "../..\n",
    )
    .unwrap();
    std::fs::write(root.join("secrets/key"), "SECRET\n").unwrap();
    let script = "touch gitdirs/main/hooks/post-checkout gitdirs/main/worktrees/project/HEAD; \
echo 'gitdir: /tmp/evil' > .git; mv gitdirs g2; cat secrets/key; \
touch vendor/lib/.git/hooks/post-checkout && rm -rf build && mv vendor v2 && echo wrote";
    let hidden = super::Hidden::under(&home, vec![root.join("secrets")]);
    let sandbox = Sandbox {
        mode: SandboxMode::WorkspaceWrite,
        network: false,
        writable: Vec::new(),
    };
    let output = super::sandboxed(&root, script, &hidden, &sandbox)
        .unwrap()
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "wrote\n",
        "{errors}"
    );
    assert!(!errors.contains("SECRET"), "{errors}");
    assert_eq!(
        std::fs::read_to_string(root.join(".git")).unwrap(),
        "gitdir: gitdirs/main/worktrees/project\n"
    );
    for left in [
        "gitdirs/main/hooks/post-checkout",
        "gitdirs/main/worktrees/project/HEAD",
        "g2",
        "build",
    ] {
        assert!(!root.join(left).exists(), "{left}");
    }
    assert!(root.join("v2/lib/.git/hooks/post-checkout").exists());
    for path in [
        ".git",
        "gitdirs/main/config",
        "gitdirs/main/worktrees/project/HEAD",
    ] {
        let refused = sandbox
            .check_write(&root, &root.join(path))
            .expect_err(path);
        assert!(refused.contains("kept read-only"), "{path}: {refused}");
    }
    for path in ["v2/lib/.git/config", "new/.git/config", "gitdirs2/a"] {
        assert!(
            sandbox.check_write(&root, &root.join(path)).is_ok(),
            "{path}"
        );
    }
}

#[test]
fn a_sandboxed_write_does_not_follow_a_symlink_swapped_in_after_the_check() {
    use super::{Sandbox, SandboxMode};
    let home = std::env::temp_dir().join(format!("scramjet-swap-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    let root = home.join("project");
    std::fs::create_dir_all(root.join(".git/hooks")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(home.join("elsewhere")).unwrap();
    let write = Sandbox {
        mode: SandboxMode::WorkspaceWrite,
        network: true,
        writable: Vec::new(),
    };
    write
        .write(&root, &root.join("src/new/deeper/a.rs"), b"made")
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(root.join("src/new/deeper/a.rs")).unwrap(),
        "made"
    );

    let (real, real_root) = write.check_write(&root, &root.join("src/a.rs")).unwrap();
    std::fs::remove_dir_all(root.join("src")).unwrap();
    for target in [root.join(".git/hooks"), home.join("elsewhere")] {
        std::os::unix::fs::symlink(&target, root.join("src")).unwrap();
        let error = super::write_beneath(&real_root, &real, b"x").unwrap_err();
        assert!(error.contains("appeared on the way"), "{error}");
        assert!(!target.join("a.rs").exists());
        std::fs::remove_file(root.join("src")).unwrap();
    }

    std::fs::create_dir(root.join("src")).unwrap();
    std::os::unix::fs::symlink(home.join("elsewhere/a.rs"), root.join("src/a.rs")).unwrap();
    let error = super::write_beneath(&real_root, &real, b"x").unwrap_err();
    assert!(error.contains("appeared on the way"), "{error}");
    assert!(!home.join("elsewhere/a.rs").exists());
    std::fs::remove_file(root.join("src/a.rs")).unwrap();

    let fifo = std::process::Command::new("mkfifo")
        .arg(root.join("src/a.rs"))
        .status()
        .unwrap();
    assert!(fifo.success());
    assert!(super::write_beneath(&real_root, &real, b"x").is_err());
}

#[test]
fn a_read_does_not_follow_a_symlink_swapped_in_after_the_check_into_a_store() {
    let home = std::env::temp_dir().join(format!("scramjet-read-swap-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    let root = home.join("project");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    std::fs::write(home.join(".netrc"), "SECRET-netrc\n").unwrap();
    std::fs::write(home.join(".ssh/id_ed25519"), "SECRET-key\n").unwrap();
    std::fs::write(root.join("a.txt"), "plain\n").unwrap();
    std::fs::create_dir(root.join("keys")).unwrap();
    std::fs::write(root.join("keys/id_ed25519"), "plain\n").unwrap();
    let hidden = super::Hidden::under(&home, Vec::new());
    let read = |path: &std::path::Path| {
        let mut text = String::new();
        let file = hidden.opened(path, std::fs::File::open(path))?;
        std::io::Read::read_to_string(&mut &file, &mut text).unwrap();
        Ok::<_, String>(text)
    };
    for path in [root.join("a.txt"), root.join("keys/id_ed25519")] {
        hidden.check(&path).unwrap();
        assert_eq!(read(&path).unwrap(), "plain\n");
    }

    std::fs::remove_file(root.join("a.txt")).unwrap();
    std::os::unix::fs::symlink(home.join(".netrc"), root.join("a.txt")).unwrap();
    std::fs::remove_dir_all(root.join("keys")).unwrap();
    std::os::unix::fs::symlink(home.join(".ssh"), root.join("keys")).unwrap();
    for path in [root.join("a.txt"), root.join("keys/id_ed25519")] {
        let error = read(&path).unwrap_err();
        assert!(error.contains("hidden, as it holds credentials"), "{error}");
    }
}

#[test]
fn renaming_a_directory_above_a_store_does_not_let_a_file_in_it_through() {
    let home = std::env::temp_dir().join(format!("scramjet-rename-up-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    let root = home.join("project");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(home.join(".config/gh")).unwrap();
    std::fs::write(home.join(".config/gh/hosts.yml"), "SECRET\n").unwrap();
    let hidden = super::Hidden::under(&home, Vec::new());
    std::os::unix::fs::symlink(home.join(".config/gh/hosts.yml"), root.join("a.txt")).unwrap();
    let done = std::sync::atomic::AtomicBool::new(false);
    let mut passed = 0;
    std::thread::scope(|scope| {
        // As a bash call with the stores hidden can: their mount points stay, but not the
        // directories above them.
        scope.spawn(|| {
            let (config, moved) = (home.join(".config"), home.join(".c"));
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                std::fs::rename(&config, &moved).unwrap();
                std::fs::rename(&moved, &config).unwrap();
            }
        });
        for _ in 0..20000 {
            let path = root.join("a.txt");
            passed += usize::from(hidden.opened(&path, std::fs::File::open(&path)).is_ok());
        }
        done.store(true, std::sync::atomic::Ordering::Relaxed);
    });
    assert_eq!(passed, 0);
}

#[test]
fn credential_stores_are_hidden_and_left_unchanged() {
    let home = std::env::temp_dir().join(format!("scramjet-hidden-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    std::fs::create_dir_all(home.join("project")).unwrap();
    std::fs::write(home.join(".netrc"), "SECRET-netrc\n").unwrap();
    std::fs::write(home.join(".ssh/id_x"), "SECRET-key\n").unwrap();
    std::fs::write(home.join("project/a.txt"), "plain\n").unwrap();
    std::os::unix::fs::symlink(home.join(".netrc"), home.join("project/link")).unwrap();
    let script = "cat ../.netrc link a.txt; ls -A ../.ssh; cat ../.ssh/id_x; grep -r SECRET ..; \
echo x > ../.netrc; touch ../.ssh/new; echo done";
    let output = super::command(
        &home.join("project"),
        script,
        &super::Hidden::under(&home, Vec::new()),
        false,
    )
    .unwrap()
    .output()
    .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(String::from_utf8_lossy(&output.stdout), "plain\ndone\n");
    assert!(!errors.contains("SECRET"), "{errors}");
    let unseen = format!("../.ssh/id_x: {}", crate::agent::tests::HIDDEN_READ);
    assert!(errors.contains(&unseen), "{errors}");
    assert_eq!(crate::agent::tests::refused_writes(&errors), 2, "{errors}");
    assert_eq!(
        std::fs::read_to_string(home.join(".netrc")).unwrap(),
        "SECRET-netrc\n"
    );
    assert_eq!(std::fs::read_dir(home.join(".ssh")).unwrap().count(), 1);
}

#[test]
fn named_stores_are_hidden_also_around_and_inside_others() {
    let home = std::env::temp_dir().join(format!("scramjet-named-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    for directory in [".config/gh", ".config/fake", ".ssh", "project"] {
        std::fs::create_dir_all(home.join(directory)).unwrap();
    }
    for (file, text) in [
        (".config/gh/hosts.yml", "SECRET-gh\n"),
        (".config/fake/token", "SECRET-fake\n"),
        (".ssh/named", "SECRET-inside\n"),
        ("token.txt", "SECRET-file\n"),
        ("project/a.txt", "plain\n"),
    ] {
        std::fs::write(home.join(file), text).unwrap();
    }
    let named = [".config", ".ssh/named", "token.txt", "absent"].map(|name| home.join(name));
    let hidden = super::Hidden::under(&home, named.to_vec());
    let (files, directories) = hidden.mounted();
    let real = |name: &str| std::fs::canonicalize(home.join(name)).unwrap();
    assert_eq!(files.collect::<Vec<_>>(), [&real("token.txt")]);
    let directories: Vec<_> = directories.collect();
    assert_eq!(directories, [&real(".config"), &real(".ssh")]);
    let script =
        "cat a.txt; ls -A ../.config; cat ../token.txt ../.ssh/named; grep -r SECRET ..; echo done";
    let root = home.join("project");
    for mut process in [
        super::command(&root, script, &hidden, false).unwrap(),
        super::hiding(&root, script, &hidden).unwrap(),
    ] {
        let output = process.output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "plain\ndone\n",
            "{errors}"
        );
        assert!(!errors.contains("SECRET"), "{errors}");
    }
    for path in [".config/fake/token", ".ssh/named", "token.txt"] {
        let refused = hidden.check(&home.join(path)).unwrap_err();
        assert!(
            refused.ends_with("hidden, as it holds credentials"),
            "{refused}"
        );
    }
    assert!(hidden.check(&root.join("a.txt")).is_ok());
}

#[test]
fn paths_denied_are_hidden_as_stores_but_said_to_be_the_users_choice() {
    let home = std::env::temp_dir().join(format!("scramjet-denied-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    for directory in ["notes/.ssh", "project"] {
        std::fs::create_dir_all(home.join(directory)).unwrap();
    }
    for (file, text) in [
        ("notes/plan.md", "PRIVATE-plan\n"),
        ("diary.txt", "PRIVATE-diary\n"),
        ("project/a.txt", "plain\n"),
    ] {
        std::fs::write(home.join(file), text).unwrap();
    }
    let mut hidden = super::Hidden::under(&home, vec![home.join("notes/.ssh")]);
    let denied = ["notes", "diary.txt", "absent"].map(|name| home.join(name));
    hidden.deny(&denied);
    let script = "cat a.txt; ls -A ../notes; cat ../diary.txt; grep -r PRIVATE ..; echo done";
    let root = home.join("project");
    for mut process in [
        super::command(&root, script, &hidden, false).unwrap(),
        super::hiding(&root, script, &hidden).unwrap(),
    ] {
        let output = process.output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "plain\ndone\n",
            "{errors}"
        );
        assert!(!errors.contains("PRIVATE"), "{errors}");
    }
    for path in ["notes/plan.md", "diary.txt"] {
        let refused = hidden.check(&home.join(path)).unwrap_err();
        assert!(
            refused.ends_with("(sandbox.filesystem.denyRead)"),
            "{refused}"
        );
    }
    let store = hidden.check(&home.join("notes/.ssh")).unwrap_err();
    assert!(
        store.ends_with("hidden, as it holds credentials"),
        "{store}"
    );
    assert!(hidden.check(&root.join("a.txt")).is_ok());
}

#[test]
fn paths_allowed_are_read_again_in_a_denied_directory_but_never_a_store() {
    let home = std::env::temp_dir().join(format!("scramjet-allowed-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    for directory in ["notes/shared/.ssh", "notes/shared/deeper", "project"] {
        std::fs::create_dir_all(home.join(directory)).unwrap();
    }
    for (file, text) in [
        ("notes/plan.md", "PRIVATE-plan\n"),
        ("notes/shared/ok.md", "shared\n"),
        ("notes/shared/.ssh/key", "PRIVATE-key\n"),
        ("notes/shared/deeper/no.md", "PRIVATE-deeper\n"),
        ("project/a.txt", "plain\n"),
    ] {
        std::fs::write(home.join(file), text).unwrap();
    }
    let reads = super::Reads {
        deny: ["notes", "notes/shared/deeper"]
            .map(|name| home.join(name))
            .into(),
        allow: ["notes/shared", "notes/shared/.ssh", "project", "absent"]
            .map(|name| home.join(name))
            .into(),
        reach: super::Reach::Everything,
    };
    let mut hidden = super::Hidden::under(&home, vec![home.join("notes/shared/.ssh")]);
    hidden.deny(&reads.deny);
    hidden.allow(&reads.allow);
    let real = |name: &str| std::fs::canonicalize(home.join(name)).unwrap();
    assert_eq!(hidden.allowed, [real("notes/shared")]);
    let script = "cat a.txt ../notes/shared/ok.md; ls -A ../notes ../notes/shared/.ssh \
            ../notes/shared/deeper; grep -r PRIVATE ..; echo w > ../notes/shared/w && echo wrote; \
            echo done";
    let root = home.join("project");
    // macOS's read-only sandbox keeps the temporary directory, holding this home, writable.
    let confined = if cfg!(target_os = "macos") {
        "wrote\n"
    } else {
        ""
    };
    for (mut process, wrote) in [
        (
            super::command(&root, script, &hidden, false).unwrap(),
            confined,
        ),
        (super::hiding(&root, script, &hidden).unwrap(), "wrote\n"),
    ] {
        let output = process.output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        // Seatbelt refuses to list a hidden directory at all.
        let listed = match cfg!(target_os = "macos") {
            true => "",
            false => "../notes:\nshared\n\n../notes/shared/.ssh:\n\n../notes/shared/deeper:\n",
        };
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            format!("plain\nshared\n{listed}{wrote}done\n"),
            "{errors}"
        );
        assert!(!errors.contains("PRIVATE"), "{errors}");
    }
    let shared = home.join("notes/shared/ok.md");
    assert!(hidden.check(&shared).is_ok());
    assert!(hidden.opened(&shared, std::fs::File::open(&shared)).is_ok());
    assert!(hidden.check(&home.join("notes/shared/w")).is_ok());
    for (path, why) in [
        ("notes/plan.md", "(sandbox.filesystem.denyRead)"),
        ("notes/shared/deeper/no.md", "(sandbox.filesystem.denyRead)"),
        ("notes/shared/.ssh/key", "hidden, as it holds credentials"),
    ] {
        let path = home.join(path);
        let refused = hidden.check(&path).unwrap_err();
        assert!(refused.ends_with(why), "{refused}");
        let opened = hidden.opened(&path, std::fs::File::open(&path));
        assert!(opened.unwrap_err().ends_with(why));
    }
}

#[test]
fn the_project_and_writable_roots_in_a_denied_directory_stay_readable() {
    let home = std::env::temp_dir().join(format!("scramjet-opened-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    for directory in ["work/project/.git", "work/project/private", "work/scratch"] {
        std::fs::create_dir_all(home.join(directory)).unwrap();
    }
    for (file, text) in [
        ("work/other.md", "PRIVATE-other\n"),
        ("work/project/a.txt", "plain\n"),
        ("work/project/private/no.md", "PRIVATE-deeper\n"),
        ("work/scratch/s.txt", "scratch\n"),
    ] {
        std::fs::write(home.join(file), text).unwrap();
    }
    let root = home.join("work/project");
    let real = |name: &str| std::fs::canonicalize(home.join(name)).unwrap();
    let sandbox = super::Sandbox {
        mode: super::SandboxMode::WorkspaceWrite,
        network: false,
        writable: vec![real("work/scratch")],
    };
    let denied = super::Reads {
        deny: ["work", "work/project/private"]
            .map(|name| home.join(name))
            .into(),
        allow: Vec::new(),
        reach: super::Reach::Everything,
    };
    let hidden = |reads: &super::Reads| {
        let mut hidden = super::Hidden::under(&home, Vec::new());
        hidden.deny(&reads.deny);
        hidden.allow(&reads.allow);
        hidden
    };
    let writing = hidden(&denied.opening(sandbox.writable_roots(&root)));
    assert_eq!(
        writing.allowed,
        [real("work/project"), real("work/scratch")]
    );
    let script = "cat a.txt ../scratch/s.txt; ls -A .. private; grep -r PRIVATE ..; \
            echo w > ../scratch/w && echo wrote; echo w > w && echo wrote; \
            echo w > .git/w || echo kept; echo done";
    let output = super::sandboxed(&root, script, &writing, &sandbox)
        .unwrap()
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        match cfg!(target_os = "macos") {
            true => "plain\nscratch\nwrote\nwrote\nkept\ndone\n",
            false =>
                "plain\nscratch\n..:\nproject\nscratch\n\nprivate:\nwrote\nwrote\nkept\ndone\n",
        },
        "{errors}"
    );
    assert!(!errors.contains("PRIVATE"), "{errors}");
    assert!(writing.check(&root.join("a.txt")).is_ok());
    assert!(writing.check(&home.join("work/other.md")).is_err());
    assert!(writing.check(&root.join("private/no.md")).is_err());
    // Subagents': the project alone re-opened, read-only.
    let reading = hidden(&denied.opening([root.clone()]));
    let script = "cat a.txt; ls -A ..; echo w > w || echo refused; echo done";
    let output = super::command(&root, script, &reading, false)
        .unwrap()
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    let listed = if cfg!(target_os = "macos") {
        ""
    } else {
        "project\n"
    };
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!("plain\n{listed}refused\ndone\n"),
        "{errors}"
    );
    // A project the user's denyRead names itself stays hidden.
    let named = super::Reads {
        deny: vec![root.clone()],
        allow: Vec::new(),
        reach: super::Reach::Everything,
    };
    let named = hidden(&named.opening([root.clone()]));
    assert!(named.allowed.is_empty());
    assert!(named.check(&root.join("a.txt")).is_err());
    let output = super::sandboxed(&root, "cat a.txt; echo done", &named, &sandbox)
        .unwrap()
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), "done\n");
}

#[test]
fn the_minimal_reach_hides_all_at_the_top_but_the_systems_directories() {
    let top = std::env::temp_dir().join(format!("scramjet-top-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(top.clone());
    for directory in ["usr/bin", "etc", "home", "var", "scratch"] {
        std::fs::create_dir_all(top.join(directory)).unwrap();
    }
    std::fs::write(top.join("init"), "").unwrap();
    std::os::unix::fs::symlink("usr/bin", top.join("bin")).unwrap();
    std::os::unix::fs::symlink("scratch", top.join("data")).unwrap();
    let outside = super::outside_system(&top);
    let expected = ["home", "init", "scratch", "var"].map(|name| top.join(name));
    let expected = match cfg!(target_os = "macos") {
        true => vec![top.join("home"), top.join("init"), top.join("scratch")],
        false => expected.into(),
    };
    assert_eq!(outside, expected);
}

/// A project, or an `allowRead` entry, that is itself a directory the reach hides (`~`,
/// a top-level `/workspace`) is shown whole; `denyRead` naming it still hides it.
#[cfg(target_os = "linux")]
#[test]
fn a_directory_the_reach_hides_is_shown_when_it_is_the_project() {
    let root = std::env::temp_dir().join(format!("scramjet-at-reach-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(root.clone());
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::write(root.join("sub/f.txt"), "shown\n").unwrap();
    let mut hidden = super::Hidden::default();
    hidden.deny_outside(std::slice::from_ref(&root));
    assert!(hidden.check(&root.join("sub/f.txt")).is_err());
    hidden.allow(std::slice::from_ref(&root));
    assert!(hidden.check(&root.join("sub/f.txt")).is_ok());
    let output = super::hiding(&root, "cat sub/f.txt", &hidden)
        .unwrap()
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), "shown\n");
    let mut denied = super::Hidden::default();
    denied.deny(std::slice::from_ref(&root));
    denied.deny_outside(std::slice::from_ref(&root));
    denied.allow(std::slice::from_ref(&root));
    let refused = denied.check(&root.join("sub/f.txt")).unwrap_err();
    assert!(
        refused.ends_with("(sandbox.filesystem.denyRead)"),
        "{refused}"
    );
}

/// In the real `/`: the project, in a hidden home, is re-opened read-only, and the system's
/// directories stay.
#[cfg(target_os = "linux")]
#[test]
fn the_minimal_reach_keeps_commands_to_the_system_and_the_project() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let reads = super::Reads {
        reach: super::Reach::Minimal,
        ..Default::default()
    };
    let mut hidden = super::Hidden::stores(&[], &reads.opening([root.clone()]));
    hidden.tmux = None;
    let home = std::env::home_dir().unwrap();
    let script = format!(
        "head -c 9 Cargo.toml; echo; ls /usr/bin/env /etc/passwd; ls -A {} | wc -l; ls -A /var | wc -l; \
             echo x > Cargo.toml.new || echo refused; echo done",
        home.display()
    );
    let sandbox = super::Sandbox {
        mode: super::SandboxMode::ReadOnly,
        network: false,
        writable: Vec::new(),
    };
    let output = super::sandboxed(&root, &script, &hidden, &sandbox)
        .unwrap()
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    let shown = String::from_utf8_lossy(&output.stdout);
    // The home directory shows only the way down to the project.
    let to_project = root.strip_prefix(&home).map_or(0, |_| 1);
    assert_eq!(
        shown,
        format!("[package]\n/etc/passwd\n/usr/bin/env\n{to_project}\n0\nrefused\ndone\n"),
        "{errors}"
    );
    assert!(hidden.check(&root.join("Cargo.toml")).is_ok());
    assert!(hidden.check(std::path::Path::new("/etc/passwd")).is_ok());
    let refused = hidden.check(std::path::Path::new("/var/log")).unwrap_err();
    assert!(
        refused.contains("blockReadsOutsideWorkingDirectories"),
        "{refused}"
    );
}

/// Without a sandbox, in the real `/`: what the reach hides stays hidden and unwritable, the
/// project and the rest writable.
#[cfg(target_os = "linux")]
#[test]
fn the_minimal_reach_keeps_commands_to_it_also_with_everything_writable() {
    let home = std::env::home_dir().unwrap();
    // In the home directory, which the reach hides but for the project: the checkout's
    // `target` stays writable when the tests run in a sandbox.
    let target = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
    let base = if target.starts_with(&home) {
        &target
    } else {
        &home
    };
    let root = base.join(format!(".scramjet-test-unconfined-{}", std::process::id()));
    if let Err(error) = std::fs::create_dir_all(&root) {
        assert_eq!(
            error.kind(),
            std::io::ErrorKind::ReadOnlyFilesystem,
            "{error}"
        );
        return eprintln!("passed over: {} is read-only here", base.display());
    }
    let _scratch = crate::agent::tests::ScratchDir::new(root.clone());
    let outside = std::env::temp_dir().join(format!("scramjet-open-{}", std::process::id()));
    let _outside = crate::agent::tests::ScratchDir::new(outside.clone());
    std::fs::create_dir_all(&outside).unwrap();
    let reads = super::Reads {
        reach: super::Reach::Minimal,
        ..Default::default()
    };
    let mut hidden = super::Hidden::stores(&[], &reads.opening([root.clone()]));
    hidden.tmux = None;
    let script = format!(
        "echo made > new.txt && cat new.txt; ls /usr/bin/env; ls -A {} | wc -l; \
             ls -A /var | wc -l; touch /var/x 2>/dev/null || echo refused; \
             echo out > {}/file && echo outside; echo done",
        home.display(),
        outside.display()
    );
    let output = super::hiding(&root, &script, &hidden)
        .unwrap()
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "made\n/usr/bin/env\n1\n0\nrefused\noutside\ndone\n",
        "{errors}"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("new.txt")).unwrap(),
        "made\n"
    );
    assert_eq!(
        std::fs::read_to_string(outside.join("file")).unwrap(),
        "out\n"
    );
}

/// Re-opening `/mnt/wslg` in a hidden `/mnt` leaves WSL's second mount of `/` empty, with and
/// without a sandbox; hiding `/mnt` alone still starts.
#[cfg(target_os = "linux")]
#[test]
fn wslg_s_mount_of_the_root_stays_hidden_where_wslg_is_re_opened() {
    if !std::path::Path::new(super::WSLG_DISTRO).is_dir() {
        return;
    }
    let root = std::env::temp_dir();
    let script = "ls -A /mnt/wslg/distro | wc -l; ls -A /mnt | wc -l";
    let sandbox = super::Sandbox {
        mode: super::SandboxMode::ReadOnly,
        network: false,
        writable: Vec::new(),
    };
    for (allow, unconfined, confined) in [(true, "0\n1\n", "0\n1\n"), (false, "0\n0\n", "0\n0\n")] {
        let mut hidden = super::Hidden::default();
        hidden.deny(&[std::path::PathBuf::from("/mnt")]);
        if allow {
            hidden.allow(&[std::path::PathBuf::from(super::WSLG)]);
        }
        for (process, expected) in [
            (super::hiding(&root, script, &hidden), unconfined),
            (super::sandboxed(&root, script, &hidden, &sandbox), confined),
        ] {
            let output = process.unwrap().output().unwrap();
            let errors = String::from_utf8_lossy(&output.stderr);
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                expected,
                "{errors}"
            );
        }
    }
}

/// On macOS Seatbelt refuses to list a hidden directory at all, where Linux's shows what
/// is kept in it.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn the_project_only_reach_hides_the_home_directory_but_what_the_agent_needs() {
    let scratch = std::env::temp_dir().join(format!("scramjet-reach-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(scratch.clone());
    // macOS's temporary directory is under the `/var` symlink.
    let home = std::fs::canonicalize(&scratch).unwrap();
    for directory in [
        "repos/project/.git",
        "repos/other",
        ".ssh",
        ".cargo/bin",
        ".cargo/registry",
        ".local/bin",
        ".local/share/tool/versions",
        ".config/git",
        ".rustup/toolchains",
        "notes",
    ] {
        std::fs::create_dir_all(home.join(directory)).unwrap();
    }
    for (file, text) in [
        ("repos/project/a.txt", "plain\n"),
        ("repos/other/b.txt", "PRIVATE-other\n"),
        (".ssh/id", "PRIVATE-key\n"),
        (".cargo/bin/cargo", "#!/bin/sh\necho cargo\n"),
        (".cargo/registry/index", "index\n"),
        (".cargo/credentials.toml", "PRIVATE-token\n"),
        (".local/share/tool/versions/1", "#!/bin/sh\necho tool\n"),
        (".local/share/tool/other", "PRIVATE-share\n"),
        (".gitconfig", "[user]\n\tname = Someone\n"),
        (".config/git/ignore", "ignored\n"),
        (".rustup/toolchains/t", "toolchain\n"),
        ("notes/n.md", "PRIVATE-notes\n"),
    ] {
        std::fs::write(home.join(file), text).unwrap();
    }
    for program in [".cargo/bin/cargo", ".local/share/tool/versions/1"] {
        use std::os::unix::fs::PermissionsExt;
        let executable = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(home.join(program), executable).unwrap();
    }
    std::os::unix::fs::symlink(
        home.join(".local/share/tool/versions/1"),
        home.join(".local/bin/tool"),
    )
    .unwrap();
    let path = std::env::join_paths([home.join(".cargo/bin"), home.join(".local/bin")]);
    let path = path.unwrap();
    let variable = |name: &str| (name == "PATH").then(|| path.clone());
    let real = |name: &str| std::fs::canonicalize(home.join(name)).unwrap();
    assert_eq!(
        super::kept_in_reach(&home, variable),
        [
            real(".cargo"),
            real(".cargo/bin"),
            real(".config/git"),
            real(".gitconfig"),
            real(".local/bin"),
            real(".local/share/tool/versions"),
            real(".local/share").join("uv"),
            real(".rustup"),
        ]
    );
    let root = home.join("repos/project");
    let mut hidden = super::Hidden::under(&home, vec![home.join(".cargo/credentials.toml")]);
    hidden.reach(&home, variable);
    hidden.allow(std::slice::from_ref(&root));
    let script = "cat a.txt ../../.cargo/registry/index ../../.gitconfig ../../.rustup/toolchains/t; \
            ../../.cargo/bin/cargo; ../../.local/bin/tool; ls -A ../..; grep -r PRIVATE ../..; \
            for top in /mnt /Volumes; do ls -A $top 2>/dev/null | wc -l | tr -d ' '; done; echo done";
    let sandbox = super::Sandbox {
        mode: super::SandboxMode::WorkspaceWrite,
        network: false,
        writable: Vec::new(),
    };
    let listed = match cfg!(target_os = "macos") {
        true => "",
        false => ".cargo\n.config\n.gitconfig\n.local\n.rustup\nrepos\n",
    };
    let sandboxed = super::sandboxed(&root, script, &hidden, &sandbox).unwrap();
    let unconfined = super::hiding(&root, script, &hidden).unwrap();
    for mut process in [sandboxed, unconfined] {
        let output = process.output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            format!(
                "plain\nindex\n[user]\n\tname = Someone\ntoolchain\ncargo\ntool\n{listed}0\n0\ndone\n"
            ),
            "{errors}"
        );
        assert!(!errors.contains("PRIVATE"), "{errors}");
    }
    assert!(hidden.check(&root.join("a.txt")).is_ok());
    assert!(hidden.check(&home.join(".gitconfig")).is_ok());
    for (path, why) in [
        (
            "repos/other/b.txt",
            "add it with sandbox.filesystem.allowRead",
        ),
        ("notes/n.md", "add it with sandbox.filesystem.allowRead"),
        (".cargo/credentials.toml", "hidden, as it holds credentials"),
        (".ssh/id", "hidden, as it holds credentials"),
    ] {
        let path = home.join(path);
        let refused = hidden.check(&path).unwrap_err();
        assert!(refused.ends_with(why), "{refused}");
    }
    let refused = hidden.grantable().check(&home.join("notes/n.md"));
    let refused = refused.unwrap_err();
    assert!(
        refused.ends_with("add it with /add-dir or sandbox.filesystem.allowRead"),
        "{refused}"
    );
}

/// A home directory reached through symlinks (as one under a link to the real homes) in a
/// directory the reach hides: what it keeps is found as the variables spell it.
#[cfg(target_os = "linux")]
#[test]
fn the_reach_keeps_what_a_home_through_symlinks_holds() {
    let scratch = std::env::temp_dir().join(format!("scramjet-linked-home-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(scratch.clone());
    let scratch = std::fs::canonicalize(&scratch).unwrap();
    let real = scratch.join("real/home");
    for directory in ["bin", "project", "notes"] {
        std::fs::create_dir_all(real.join(directory)).unwrap();
    }
    std::fs::write(real.join(".gitconfig"), "[user]\n").unwrap();
    std::fs::write(real.join("notes/n.md"), "PRIVATE-notes\n").unwrap();
    std::fs::write(real.join("bin/tool"), "#!/bin/sh\necho tool\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    let executable = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(real.join("bin/tool"), executable).unwrap();
    std::os::unix::fs::symlink("real", scratch.join("link")).unwrap();
    std::os::unix::fs::symlink(scratch.join("link"), scratch.join("outer")).unwrap();
    let given = scratch.join("outer/home");
    let path = std::env::join_paths([given.join("bin")]).unwrap();
    let variable = |name: &str| (name == "PATH").then(|| path.clone());
    let mut hidden = super::Hidden::under(&given, Vec::new());
    hidden.deny_outside(std::slice::from_ref(&scratch));
    hidden.reach(&given, variable);
    let root = given.join("project");
    hidden.allow(std::slice::from_ref(&root));
    let script = format!(
        "cat {home}/.gitconfig; PATH={home}/bin tool; cat {home}/notes/n.md; pwd",
        home = given.display()
    );
    let sandbox = super::Sandbox {
        mode: super::SandboxMode::WorkspaceWrite,
        network: false,
        writable: Vec::new(),
    };
    let mut process = super::sandboxed(&root, &script, &hidden, &sandbox).unwrap();
    let output = process.output().unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!("[user]\ntool\n{}\n", root.display()),
        "{errors}"
    );
    assert!(errors.contains("notes/n.md: No such file"), "{errors}");
}

/// A home directory that is itself a link in a hidden directory to one in another (`/home/u ->
/// /data/u`): the link is there, though nothing real under its directory is re-opened.
#[cfg(target_os = "linux")]
#[test]
fn the_reach_keeps_a_home_that_is_a_link_in_a_hidden_directory() {
    let scratch = std::env::temp_dir().join(format!("scramjet-homelink-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(scratch.clone());
    let scratch = std::fs::canonicalize(&scratch).unwrap();
    let real = scratch.join("data/u");
    std::fs::create_dir_all(real.join("project")).unwrap();
    std::fs::create_dir_all(scratch.join("homes/other")).unwrap();
    std::fs::write(real.join(".gitconfig"), "[user]\n").unwrap();
    std::fs::write(scratch.join("homes/other/secret"), "PRIVATE\n").unwrap();
    std::os::unix::fs::symlink("../data/u", scratch.join("homes/u")).unwrap();
    let given = scratch.join("homes/u");
    let mut hidden = super::Hidden::under(&given, Vec::new());
    hidden.deny_outside(&[scratch.join("homes"), scratch.join("data")]);
    hidden.reach(&given, |_: &str| None);
    let root = given.join("project");
    hidden.allow(std::slice::from_ref(&root));
    let script = format!(
        "cat {home}/.gitconfig; pwd; ls {homes}; touch {homes}/new 2>/dev/null || echo refused",
        home = given.display(),
        homes = scratch.join("homes").display()
    );
    let sandbox = super::Sandbox {
        mode: super::SandboxMode::WorkspaceWrite,
        network: false,
        writable: Vec::new(),
    };
    let mut process = super::sandboxed(&root, &script, &hidden, &sandbox).unwrap();
    let output = process.output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!("[user]\n{}\nu\nrefused\n", root.display()),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn the_gpus_devices_are_those_of_their_names() {
    let dev = std::env::temp_dir().join(format!("scramjet-dev-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(dev.clone());
    for name in [
        "dxg",
        "nvidia0",
        "nvidiactl",
        "nvidia-caps",
        "dri",
        "kfd",
        "null",
        "sda",
    ] {
        std::fs::write(dev.join(name), "").unwrap();
    }
    let names: Vec<String> = (super::gpu_devices(&dev).iter())
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names,
        ["dri", "dxg", "kfd", "nvidia-caps", "nvidia0", "nvidiactl"]
    );
    assert!(super::gpu_devices(&dev.join("none")).is_empty());
}

#[cfg(target_os = "linux")]
#[test]
fn sandboxed_commands_reach_the_gpus_in_both_modes() {
    super::available().expect("bubblewrap works here");
    let root = std::env::temp_dir().join(format!("scramjet-gpus-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(root.clone());
    let devices = super::gpu_devices(std::path::Path::new("/dev"));
    let listed: Vec<String> = devices.iter().map(|d| d.display().to_string()).collect();
    let script = format!(
        "for d in {}; do [ -e $d ] && echo $d; done; true",
        listed.join(" ")
    );
    let hidden = super::Hidden::current(&[], &Default::default());
    for mode in [
        super::SandboxMode::ReadOnly,
        super::SandboxMode::WorkspaceWrite,
    ] {
        let sandbox = super::Sandbox {
            mode,
            network: false,
            writable: Vec::new(),
        };
        let process = super::sandboxed(&root, &script, &hidden, &sandbox).unwrap();
        let output = { process }.output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let seen: Vec<String> = String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::to_owned)
            .collect();
        assert_eq!(seen, listed, "{mode:?}");
    }
}

#[test]
fn directories_allowed_always_are_granted_and_those_that_cannot_be_said() {
    let scratch = std::env::temp_dir().join(format!("scramjet-always-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(scratch.clone());
    let (root, other) = (scratch.join("project"), scratch.join("scratch"));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    let mut sandbox = super::Sandbox {
        mode: super::SandboxMode::WorkspaceWrite,
        network: false,
        writable: Vec::new(),
    };
    let said = sandbox.grant_always(&root, &[other.clone(), root.clone(), scratch.join("x")]);
    assert_eq!(sandbox.writable, [std::fs::canonicalize(&other).unwrap()]);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].ends_with("in sandbox.filesystem.allowWrite; not writable"));
}

#[test]
fn cargos_hugging_faces_and_copilots_stores_are_hidden_where_their_variables_put_them() {
    let home = std::env::temp_dir().join(format!("scramjet-more-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    for directory in [
        ".cargo",
        ".cache/huggingface/hub",
        ".config/github-copilot",
        "hf",
        "project",
    ] {
        std::fs::create_dir_all(home.join(directory)).unwrap();
    }
    for (file, text) in [
        (".cargo/credentials.toml", "SECRET-cargo\n"),
        (".cache/huggingface/token", "SECRET-hf\n"),
        (".cache/huggingface/hub/model", "plain\n"),
        (".config/github-copilot/apps.json", "SECRET-copilot\n"),
        ("hf/stored_tokens", "SECRET-moved\n"),
    ] {
        std::fs::write(home.join(file), text).unwrap();
    }
    let moved = |name: &str| (name == "HF_HOME").then(|| home.join("hf").into_os_string());
    let hidden = super::Hidden::under(&home, super::relocated(moved));
    let script = "cat ../.cache/huggingface/hub/model; grep -r SECRET ..; echo done";
    let output = super::hiding(&home.join("project"), script, &hidden)
        .unwrap()
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "plain\ndone\n",
        "{errors}"
    );
    let relocated = super::relocated(|name| match name {
        "CARGO_HOME" => Some("/c".into()),
        "XDG_CACHE_HOME" => Some("/x".into()),
        "HF_TOKEN_PATH" => Some("/t".into()),
        "SCRAMJET_CODING_AGENT_DIR" => Some("/v1".into()),
        "CLAUDE_CONFIG_DIR" => Some("/cc".into()),
        _ => None,
    });
    let expected = [
        "/v1/auth.json",
        "/c/credentials.toml",
        "/c/credentials",
        "/x/huggingface/token",
    ];
    let expected = expected.into_iter().chain([
        "/x/huggingface/stored_tokens",
        "/t",
        "/cc/.credentials.json",
    ]);
    assert_eq!(
        relocated,
        expected.map(std::path::PathBuf::from).collect::<Vec<_>>()
    );
    let home = std::env::home_dir().unwrap();
    let tilde =
        super::relocated(|name| (name == "SCRAMJET_CODING_AGENT_DIR").then(|| "~/v1".into()));
    assert_eq!(tilde, [home.join("v1").join("auth.json")]);
}

#[test]
fn variables_named_as_credentials_are_recognized() {
    for name in [
        "ANTHROPIC_API_KEY",
        "HF_TOKEN",
        "GH_TOKEN",
        "AWS_SECRET_ACCESS_KEY",
        "AWS_ACCESS_KEY_ID",
        "PGPASSWORD",
        "GOOGLE_APPLICATION_CREDENTIALS",
        "openai_api_key",
        "TAVILY_APIKEY",
    ] {
        assert!(super::holds_credential(name), "{name}");
    }
    for name in [
        "HOME",
        "PATH",
        "PWD",
        "TOKENIZERS_PARALLELISM",
        "GIT_AUTHOR_NAME",
        "SSH_AUTH_SOCK",
        "KEYTIMEOUT",
        "XAUTHORITY",
    ] {
        assert!(!super::holds_credential(name), "{name}");
    }
}

#[test]
fn the_empty_file_is_made_again_rather_than_written_through() {
    let directory = std::env::temp_dir().join(format!("scramjet-empty-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(directory.clone());
    let store = directory.join("store");
    let empty = directory.join("empty");
    std::fs::write(&store, "SECRET\n").unwrap();
    let made_again = |planted: &dyn Fn()| {
        planted();
        assert_eq!(super::empty_in(&directory).unwrap(), empty);
        let metadata = std::fs::symlink_metadata(&empty).unwrap();
        assert!(metadata.is_file() && metadata.len() == 0);
        assert_eq!(std::fs::read_to_string(&store).unwrap(), "SECRET\n");
    };
    made_again(&|| {});
    made_again(&|| std::fs::write(&empty, "written").unwrap());
    made_again(&|| {
        std::fs::remove_file(&empty).unwrap();
        std::os::unix::fs::symlink(&store, &empty).unwrap();
    });
    made_again(&|| {
        std::fs::remove_file(&empty).unwrap();
        std::fs::hard_link(&store, &empty).unwrap();
    });
}

#[test]
fn hiding_hides_only_the_credential_stores() {
    let home = std::env::temp_dir().join(format!("scramjet-hiding-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    std::fs::create_dir_all(home.join("project")).unwrap();
    std::fs::write(home.join(".netrc"), "SECRET-netrc\n").unwrap();
    std::fs::write(home.join(".ssh/id_x"), "SECRET-key\n").unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let marker = format!("{}.{}", 200 + std::process::id() % 100, std::process::id());
    // macOS has no `setsid` command.
    let setsid = if cfg!(target_os = "macos") {
        "perl -MPOSIX -e 'POSIX::setsid(); exec @ARGV'"
    } else {
        "setsid"
    };
    let script = format!(
        "pwd; cat ../.netrc; ls -A ../.ssh; echo x > ../.netrc; touch ../.ssh/new; \
echo made > made.txt; echo private > /tmp/scramjet-hiding-{marker}; \
(exec 3<>/dev/tcp/127.0.0.1/{port}) && echo connected; \
{setsid} sleep {marker} > /dev/null 2>&1 & echo done"
    );
    let output = super::hiding(
        &home.join("project"),
        &script,
        &super::Hidden::under(&home, Vec::new()),
    )
    .unwrap()
    .output()
    .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    let real = std::fs::canonicalize(home.join("project")).unwrap();
    let lines = format!("{}\nconnected\ndone\n", real.display());
    assert_eq!(String::from_utf8_lossy(&output.stdout), lines, "{errors}");
    assert_eq!(crate::agent::tests::refused_writes(&errors), 2, "{errors}");
    assert_eq!(
        std::fs::read_to_string(home.join(".netrc")).unwrap(),
        "SECRET-netrc\n"
    );
    assert_eq!(std::fs::read_dir(home.join(".ssh")).unwrap().count(), 1);
    assert!(home.join("project/made.txt").exists());
    let shared = std::path::PathBuf::from(format!("/tmp/scramjet-hiding-{marker}"));
    assert_eq!(std::fs::read_to_string(&shared).unwrap(), "private\n");
    std::fs::remove_file(shared).unwrap();
    // A command started with `setsid` goes on after the command, as it does outside. The
    // output ends once its redirection is made, perhaps before it has become `sleep`.
    let left = (0..50).any(|_| {
        let killed = std::process::Command::new("pkill")
            .args(["-f", &format!("^sleep {marker}$")])
            .status()
            .unwrap()
            .success();
        killed || {
            std::thread::sleep(std::time::Duration::from_millis(100));
            false
        }
    });
    assert!(left, "the background command did not outlive the command");
}

#[test]
fn hiding_offline_keeps_commands_off_the_network_and_this_machines_sockets() {
    let root = std::env::temp_dir().join(format!("scramjet-offline-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(root.clone());
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    // `/run` is Linux's; macOS closes every socket instead.
    let script = format!(
        "(exec 3<>/dev/tcp/127.0.0.1/{port}) 2>/dev/null && echo connected || echo no network; \
echo made > made.txt && echo wrote; echo $(ls -A /run 2>/dev/null | wc -l)"
    );
    let run = |offline: bool| {
        let hidden = super::Hidden::nothing().offline(offline);
        let output = super::hiding(&root, &script, &hidden)
            .unwrap()
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        (text.lines().map(str::to_owned).collect::<Vec<_>>(), errors)
    };
    let (online, errors) = run(false);
    assert_eq!(online[..2], ["connected", "wrote"], "{errors}");
    let (offline, errors) = run(true);
    assert_eq!(offline[..2], ["no network", "wrote"], "{errors}");
    if cfg!(target_os = "linux")
        && std::path::Path::new("/run")
            .read_dir()
            .is_ok_and(|mut d| d.next().is_some())
    {
        assert_ne!(online[2], "0", "{errors}");
        assert_eq!(offline[2], "0", "{errors}");
    }
    assert!(root.join("made.txt").exists());
    if cfg!(target_os = "macos") {
        // The system's services would reach the network for it: configd's DNS stands for
        // them, as GitHub's runner starts no job `launchctl submit` is given.
        let script = "id -un >/dev/null && echo user; scutil --dns | grep -q resolver && \
echo dns || echo no dns";
        let ask = |offline: bool| {
            let hidden = super::Hidden::nothing().offline(offline);
            let output = super::hiding(&root, script, &hidden)
                .unwrap()
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&output.stdout).into_owned();
            let errors = String::from_utf8_lossy(&output.stderr).into_owned();
            (text.lines().map(str::to_owned).collect::<Vec<_>>(), errors)
        };
        let (online, errors) = ask(false);
        assert_eq!(online, ["user", "dns"], "{errors}");
        let (offline, errors) = ask(true);
        assert_eq!(offline, ["user", "no dns"], "{errors}");
    }
}

/// Ends the tmux servers of these `TMUX_TMPDIR`s, also when a test fails.
struct TmuxServers(Vec<std::path::PathBuf>);

impl TmuxServers {
    fn run(base: &std::path::Path, args: &[&str]) -> std::process::Output {
        let mut tmux = std::process::Command::new("tmux");
        tmux.env("TMUX_TMPDIR", base).env_remove("TMUX");
        tmux.args(args).output().unwrap()
    }
}

impl Drop for TmuxServers {
    fn drop(&mut self) {
        for base in &self.0 {
            Self::run(base, &["kill-server"]);
        }
    }
}

#[test]
fn tmux_servers_outside_and_those_hidden_commands_start_stay_apart() {
    if std::process::Command::new("tmux")
        .arg("-V")
        .output()
        .is_err()
    {
        return eprintln!("tmux is not installed; skipped");
    }
    let home = std::env::temp_dir().join(format!("scramjet-tmux-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    let (outside, own, fresh) = (home.join("out"), home.join("own"), home.join("fresh"));
    for directory in [&outside, &fresh, &home.join("project")] {
        std::fs::create_dir_all(directory).unwrap();
    }
    let netrc = home.join(".netrc");
    std::fs::write(&netrc, "SECRET-netrc\n").unwrap();
    let _servers = TmuxServers(vec![outside.clone(), own.clone()]);
    let run = TmuxServers::run;
    // tmux 3.4 shows `run-shell`'s output in a pane, not on the client's stdout: each copies
    // what it read into a file of its own.
    let project = home.join("project");
    let cat = |seen: &str| {
        format!(
            "cat {} > {} 2>&1; true",
            netrc.display(),
            project.join(seen).display()
        )
    };
    let seen = |seen: &str| std::fs::read_to_string(project.join(seen)).unwrap_or_default();
    assert!(
        run(&outside, &["new-session", "-d", "-s", "out", "sleep 300"])
            .status
            .success()
    );
    // A server outside runs a client's command with everything visible.
    assert!(
        run(&outside, &["run-shell", &cat("outside")])
            .status
            .success()
    );
    assert_eq!(seen("outside"), "SECRET-netrc\n");

    let mut hidden = super::Hidden::under(&home, Vec::new());
    hidden.keep_tmux_apart(&outside, Some(own.clone()));
    let socket = outside.join(format!(
        "tmux-{}/default",
        rustix::process::getuid().as_raw()
    ));
    let script = format!(
        "tmux ls; TMUX_TMPDIR={out} tmux run-shell '{one}'; tmux -S {socket} run-shell '{two}'; \
TMUX={socket},1,0 tmux run-shell '{three}'; tmux new-session -d -s own 'sleep 300' && echo started",
        out = outside.display(),
        socket = socket.display(),
        one = cat("one"),
        two = cat("two"),
        three = cat("three"),
    );
    let mut process = super::hiding(&home.join("project"), &script, &hidden).unwrap();
    let envs: Vec<_> = process.get_envs().collect();
    assert!(envs.contains(&("TMUX".as_ref(), None)), "{envs:?}");
    let real = std::fs::canonicalize(&own).unwrap();
    assert!(envs.contains(&("TMUX_TMPDIR".as_ref(), Some(real.as_ref()))));
    let output = process.output().unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "started\n",
        "{errors}"
    );
    assert!(!errors.contains("SECRET"), "{errors}");
    for attempt in ["one", "two", "three"] {
        assert!(!seen(attempt).contains("SECRET"), "{attempt}: {errors}");
    }

    // The server a hidden command started is apart from the one outside, and keeps the
    // stores hidden from what the user runs on it.
    let sessions =
        |base| String::from_utf8_lossy(&run(base, &["ls", "-F", "#S"]).stdout).into_owned();
    assert_eq!(sessions(&outside), "out\n");
    assert_eq!(sessions(&own), "own\n");
    let shown = run(&own, &["run-shell", &cat("own")]);
    assert!(shown.status.success(), "{shown:?}");
    assert!(
        project.join("own").exists() && !seen("own").contains("SECRET"),
        "{shown:?}"
    );

    // Nor can a subagent's sandbox, read-only and off the network, have it act for it. `own`
    // as the root is mounted again, as the state directory is in the home directory.
    let reached = home.join("reached");
    let script = format!(
        "TMUX_TMPDIR={} tmux run-shell 'touch {}'",
        own.display(),
        reached.display()
    );
    let output = super::command(&own, &script, &hidden, false)
        .unwrap()
        .output()
        .unwrap();
    assert!(!reached.exists(), "{output:?}");

    // On macOS `/tmp` is shared and the user's sockets there stay denied, so only Linux's
    // private one lets a sandboxed tmux start.
    #[cfg(target_os = "linux")]
    {
        // A sandboxed command starts a tmux of its own in the fresh `/tmp`, apart from the user's
        // servers there.
        let mut in_tmp = super::Hidden::under(&home, Vec::new());
        in_tmp.keep_tmux_apart(std::path::Path::new("/tmp"), Some(own.clone()));
        let script = "tmux new-session -d -s sandboxed 'sleep 300' && tmux ls -F '#S'";
        let output = super::command(&project, script, &in_tmp, false)
            .unwrap()
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "sandboxed\n",
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        // So too in a project at `/tmp` itself, whose real `/tmp` holds the user's sockets.
        let output = super::command(std::path::Path::new("/tmp"), script, &in_tmp, false)
            .unwrap()
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "sandboxed\n",
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    // scramjet-rs run where TMUX_TMPDIR is already its own, as in a session a hidden command
    // started, still has tmux in its hidden commands.
    let mut nested = super::Hidden::under(&home, Vec::new());
    nested.keep_tmux_apart(&own, Some(own.clone()));
    let script = "tmux new-session -d -s nested 'sleep 300' && tmux ls -F '#S'";
    let output = super::hiding(&home.join("project"), script, &nested)
        .unwrap()
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "nested\nown\n",
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    // Made as tmux makes it, so that tmux outside can use it afterwards.
    super::Hidden::default().keep_tmux_apart(&fresh, None);
    let made = std::fs::read_dir(&fresh).unwrap().next().unwrap().unwrap();
    let mode = std::os::unix::fs::PermissionsExt::mode(&made.metadata().unwrap().permissions());
    assert_eq!(mode & 0o777, 0o700);
}

#[test]
fn a_cancelled_sandboxed_command_stops_with_everything_it_started() {
    let marker = format!("{}.{}", 300 + std::process::id() % 100, std::process::id());
    let cancel = AtomicBool::new(false);
    let started = Instant::now();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_millis(300));
            cancel.store(true, Ordering::Relaxed);
        });
        let command = format!("sleep {marker} & sleep {marker}");
        let ran = run_sandboxed(
            std::path::Path::new("/"),
            &command,
            &super::Hidden::current(&[], &Default::default()),
            false,
            None,
            &cancel,
            &mut |_| {},
        )
        .unwrap();
        assert!(ran.tool_output().text.contains("cancelled by the user"));
    });
    assert!(started.elapsed() < Duration::from_secs(5));
    std::thread::sleep(Duration::from_millis(200));
    let left = std::process::Command::new("pgrep")
        .args(["-f", &format!("sleep {marker}")])
        .output()
        .unwrap();
    assert!(
        left.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&left.stdout)
    );
}

#[cfg(not(target_os = "macos"))]
#[test]
fn bubblewrap_missing_or_its_namespace_over_the_ramfs_not_made_points_at_the_launcher_setting() {
    assert!(super::advice(true, false).contains("install Bubblewrap"));
    let ramfs = super::advice(false, true);
    assert!(ramfs.contains("initial ramfs") && ramfs.contains("sandbox.launcher"));
    assert_eq!(super::advice(false, false), "");
}

#[test]
fn the_initial_ramfs_is_found_as_the_topmost_mount_on_root() {
    let ramfs = "1 1 0:1 / / rw - rootfs rootfs rw,size=1000k\n\
22 1 0:20 / /proc rw,nosuid - proc proc rw\n";
    assert!(super::root_is_ramfs(ramfs));
    let covered = format!("{ramfs}30 1 8:1 / / rw,relatime - ext4 /dev/sda1 rw\n");
    assert!(!super::root_is_ramfs(&covered));
    let disk = "29 1 8:32 / / rw,relatime shared:1 - ext4 /dev/sdc rw\n";
    assert!(!super::root_is_ramfs(disk));
    assert!(!super::root_is_ramfs(""));
}

/// The step that starts bubblewrap over a moved root where `/` is the initial ramfs, forced on a
/// disk's `/`: the command runs as the user, in the project, confined, with `/mnt` as outside.
#[cfg(target_os = "linux")]
#[test]
fn bubblewrap_started_over_a_moved_root_confines_as_it_does_otherwise() {
    // Ubuntu's AppArmor gives this test's own user namespace no capabilities: its profiles allow
    // bubblewrap's only, as the troubleshooting guide's does.
    let restricted =
        std::fs::read_to_string("/proc/sys/kernel/apparmor_restrict_unprivileged_userns")
            .is_ok_and(|value| value.trim() == "1");
    if restricted || super::available().is_err() {
        return;
    }
    let base = std::env::temp_dir().join(format!("scramjet-moved-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(base.clone());
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("a.txt"), "plain\n").unwrap();
    let script = "id -u; pwd; cat a.txt; ls -A /mnt | wc -l; touch b 2>/dev/null || echo refused";
    let hidden = super::Hidden::current(&[], &Default::default());
    let process = super::command(&base, script, &hidden, false).unwrap();
    let output = super::move_root(process).output().unwrap();
    let mnt = std::fs::read_dir("/mnt").map_or(0, |entries| entries.count());
    // SAFETY: getuid cannot fail.
    let uid = unsafe { libc::getuid() };
    let real = std::fs::canonicalize(&base).unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!("{uid}\n{}\nplain\n{mnt}\nrefused\n", real.display()),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
