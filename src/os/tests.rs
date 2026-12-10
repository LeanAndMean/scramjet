use super::*;

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
#[cfg(unix)]
fn a_session_commands_program_is_looked_for_on_the_path_it_will_run_with() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch(std::env::temp_dir().join(format!("os-found-{}", std::process::id())));
    std::fs::create_dir_all(&scratch.0).unwrap();
    let program = scratch.0.join("tool");
    std::fs::write(&program, "#!/bin/sh\n").unwrap();
    let with_path = |name: &str| {
        let mut command = Command::new(name);
        command.env("PATH", &scratch.0);
        found(&command)
    };
    assert!(!with_path("tool"), "not executable");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(with_path("tool"));
    assert!(!with_path("sh"), "the command's PATH, not this process's");
    assert!(found(&Command::new("sh")));
    assert!(
        found(&Command::new("./not-here")),
        "a path is left to start"
    );
    assert!(!found(&Command::new("scramjet-no-such-program")));
}

#[test]
fn a_locked_directory_is_locked_against_other_handles() {
    let directory = std::env::temp_dir().join(format!("scramjet-rs-lock-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let _scratch = Scratch(directory.clone());
    let held = lock_directory(&directory).unwrap().unwrap();
    #[cfg(not(windows))]
    let other = || std::fs::File::open(&directory).unwrap();
    #[cfg(windows)]
    let other = || {
        OpenOptions::new()
            .write(true)
            .open(directory.join(".lock"))
            .unwrap()
    };
    let (first, second) = (other(), other());
    let refused = matches!(first.try_lock(), Err(std::fs::TryLockError::WouldBlock));
    drop(held);
    let taken = second.try_lock().is_ok();
    drop((first, second));
    assert!(refused && taken);
}

#[test]
fn windows_finds_git_bash_or_another_bash_but_never_wsls() {
    let root = std::env::temp_dir().join(format!("scramjet-bash-{}", std::process::id()));
    let _scratch = Scratch(root.clone());
    let file = |parts: &[&str]| {
        let path = parts
            .iter()
            .fold(root.clone(), |path, part| path.join(part));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "").unwrap();
        path
    };
    let at = |parts: &[&str]| {
        parts
            .iter()
            .fold(root.clone(), |path, part| path.join(part))
    };
    let wsl = file(&["Windows", "System32", "bash.exe"]);
    file(&["Users", "a", "WindowsApps", "bash.exe"]);
    let msys = file(&["msys64", "usr", "bin", "bash.exe"]);
    let path = [
        at(&["Windows", "System32"]),
        at(&["Users", "a", "WindowsApps"]),
        at(&["msys64", "usr", "bin"]),
        at(&["Tools", "Git", "cmd"]),
    ];
    let windows = at(&["WINDOWS"]);
    let found = |programs: &[PathBuf]| windows_bash(programs, &path, Some(&windows));
    assert_eq!(found(&[]), Some(msys.clone()));
    file(&["Tools", "Git", "cmd", "git.exe"]);
    assert_eq!(found(&[]), Some(msys));
    let beside_git = file(&["Tools", "Git", "bin", "bash.exe"]);
    assert_eq!(found(&[]), Some(beside_git));
    let installed = file(&["Program Files", "Git", "bin", "bash.exe"]);
    assert_eq!(found(&[at(&["Program Files"])]), Some(installed));
    let only_wsl = [wsl.parent().unwrap().to_owned()];
    assert_eq!(windows_bash(&[], &only_wsl, Some(&windows)), None);
}

#[test]
fn windows_prefers_powershell_7_to_windows_powershell() {
    let root = std::env::temp_dir().join(format!("scramjet-rs-pwsh-{}", std::process::id()));
    let _scratch = Scratch(root.clone());
    let at = |parts: &[&str]| (parts.iter()).fold(root.clone(), |path, part| path.join(part));
    let file = |parts: &[&str]| {
        let path = at(parts);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "").unwrap();
        path
    };
    let (programs, profile, windows) = (at(&["Program Files"]), at(&["Users", "a"]), at(&["W"]));
    let path = [at(&["bin"])];
    let found = || windows_powershell(&path, Some(&programs), Some(&profile), Some(&windows));
    assert_eq!(found(), None);
    let system = file(&[
        "W",
        "System32",
        "WindowsPowerShell",
        "v1.0",
        "powershell.exe",
    ]);
    assert_eq!(found(), Some(system.clone()));
    let tool = file(&["Users", "a", ".dotnet", "tools", "pwsh.exe"]);
    assert_eq!(found(), Some(tool));
    let installed = file(&["Program Files", "PowerShell", "7", "pwsh.exe"]);
    assert_eq!(found(), Some(installed.clone()));
    let on_path = file(&["bin", "pwsh.exe"]);
    assert_eq!(found(), Some(on_path.clone()));
    assert!(is_pwsh(&on_path) && is_pwsh(Path::new("PWSH.EXE")));
    assert!(!is_pwsh(&system));
}

#[test]
#[cfg(windows)]
fn killing_a_group_ends_what_it_started_whose_parent_has_ended() {
    let pings = |left: &[(u32, String)]| {
        left.iter()
            .filter(|(_, program)| program.eq_ignore_ascii_case("ping.exe"))
            .count()
    };
    let mut command = Command::new("cmd");
    command.args([
        "/c",
        "cmd /c start /b ping -n 30 127.0.0.1 >nul & ping -n 30 127.0.0.1 >nul",
    ]);
    let mut child = own_group(&mut command).spawn().unwrap();
    hold_group(&child);
    let id = child.id();
    let started = std::time::Instant::now();
    while pings(&group_left(id).unwrap()) < 2 {
        assert!(started.elapsed().as_secs() < 10, "{:?}", group_left(id));
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    kill_group(id);
    child.wait().unwrap();
    let started = std::time::Instant::now();
    while !group_left(id).unwrap().is_empty() {
        assert!(started.elapsed().as_secs() < 10, "{:?}", group_left(id));
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    release_group(id);
    assert_eq!(group_left(id), None);
}

#[test]
fn windows_programs_are_found_with_their_extension_in_path_order() {
    let root = std::env::temp_dir().join(format!("scramjet-rs-program-{}", std::process::id()));
    let _scratch = Scratch(root.clone());
    let (node, tools) = (root.join("node"), root.join("tools"));
    std::fs::create_dir_all(&node).unwrap();
    std::fs::create_dir_all(&tools).unwrap();
    let extensions = [".com", ".exe", ".bat", ".cmd"];
    let path = [node.clone(), tools.clone()];
    let found = |name: &str| windows_program(name, &path, &extensions);
    assert_eq!(found("npx"), None);
    std::fs::write(tools.join("npx.exe"), "").unwrap();
    std::fs::write(node.join("npx.cmd"), "").unwrap();
    assert_eq!(found("npx"), Some(node.join("npx.cmd")));
    std::fs::write(node.join("npx.bat"), "").unwrap();
    assert_eq!(found("npx"), Some(node.join("npx.bat")));
    assert_eq!(found("npx.exe"), Some(tools.join("npx.exe")));
    std::fs::create_dir(node.join("uvx.cmd")).unwrap();
    assert_eq!(found("uvx"), None);
    assert_eq!(program("a/b", None), PathBuf::from("a/b"));
}

#[test]
fn a_tilde_names_the_home_directory_only_before_a_separator() {
    assert_eq!(after_tilde("~"), Some(""));
    assert_eq!(after_tilde("~/a/b"), Some("a/b"));
    assert_eq!(after_tilde("~//a"), Some("a"));
    assert_eq!(after_tilde("~user/a"), None);
    assert_eq!(after_tilde("a/~/b"), None);
    assert_eq!(after_tilde("~\\a").is_some(), cfg!(windows));
}

#[test]
fn verbatim_paths_are_plain_only_where_that_names_the_same_file() {
    assert_eq!(
        plain_form(r"\\?\C:\Users\a\repo").as_deref(),
        Some(r"C:\Users\a\repo")
    );
    assert_eq!(plain_form(r"\\?\C:\").as_deref(), Some(r"C:\"));
    let share = plain_form(r"\\?\UNC\server\share\x");
    assert_eq!(share.as_deref(), Some(r"\\server\share\x"));
    assert_eq!(plain_form(r"C:\Users"), None);
    assert_eq!(plain_form(r"\\?\Volume{1234}\x"), None);
    assert_eq!(plain_form(r"\\?\C:\a\NUL"), None);
    assert_eq!(plain_form(r"\\?\C:\a\com1.txt"), None);
    assert_eq!(plain_form(r"\\?\C:\a\trailing."), None);
    assert_eq!(plain_form(r"\\?\C:\a\space "), None);
    assert_eq!(plain_form(r"\\?\C:\a\..\b"), None);
    assert!(plain_form(r"\\?\C:\a\console").is_some());
    let long = format!(r"\\?\C:\{}", "a\\".repeat(130));
    assert_eq!(plain_form(&long), None);
}

#[test]
fn paths_in_the_home_directory_are_shown_with_a_tilde() {
    let home = std::env::home_dir().unwrap();
    assert_eq!(tilde(&home), "~");
    let shown = Path::new("~").join("repos").join("x");
    assert_eq!(
        tilde(&home.join("repos").join("x")),
        shown.display().to_string()
    );
    assert_eq!(tilde(Path::new("/elsewhere/x")), "/elsewhere/x");
    let beside = format!("{}x", home.display());
    assert_eq!(tilde(Path::new(&beside)), beside);
}
