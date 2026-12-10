use super::*;

#[test]
fn the_first_route_on_that_reads_wins_and_an_empty_clipboard_outranks_an_error() {
    type Route = (bool, Box<dyn FnOnce() -> Result<Option<u8>, String>>);
    let route = |on, read: Result<Option<u8>, &'static str>| -> Route {
        (on, Box::new(move || read.map_err(str::to_owned)))
    };
    let first = |routes: Vec<Route>| first(routes);
    assert_eq!(
        first(vec![route(false, Ok(Some(1))), route(true, Ok(Some(2)))]),
        Ok(2)
    );
    let failed = vec![route(true, Err("no data-control")), route(true, Ok(None))];
    assert_eq!(first(failed), Err(Some(Ok(()))));
    let failed = vec![route(true, Err("one")), route(true, Err("two"))];
    assert_eq!(first(failed), Err(Some(Err("one".to_owned()))));
    assert_eq!(first(vec![route(false, Ok(Some(1)))]), Err(None));
}

struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_clipboard_is_read_with_the_platforms_tools_in_scramjets_order() {
    let names = |variables: &[&str]| -> Vec<&str> {
        let set = |name: &str| variables.contains(&name);
        readers(set)
            .into_iter()
            .map(|(program, _)| program)
            .collect()
    };
    let windows = |variables: &[&str]| windows(|name: &str| variables.contains(&name));
    assert!(windows(&["WSL_INTEROP", "WAYLAND_DISPLAY", "DISPLAY"]));
    assert!(windows(&["WSL_DISTRO_NAME"]));
    assert_eq!(windows(&["WAYLAND_DISPLAY", "DISPLAY"]), cfg!(windows));
    if cfg!(any(target_os = "macos", windows)) {
        return;
    }
    let x11 = |variables: &[&str]| x11(|name: &str| variables.contains(&name));
    assert!(x11(&["DISPLAY"]) && x11(&["WAYLAND_DISPLAY", "DISPLAY"]));
    assert!(!x11(&["WAYLAND_DISPLAY"]) && !x11(&["WSL_INTEROP", "DISPLAY"]));
    let wayland = |variables: &[&str]| wayland(|name: &str| variables.contains(&name));
    assert!(wayland(&["WAYLAND_DISPLAY"]) && wayland(&["WAYLAND_DISPLAY", "DISPLAY"]));
    assert!(!wayland(&["DISPLAY"]) && !wayland(&["WSL_DISTRO_NAME", "WAYLAND_DISPLAY"]));
    assert_eq!(
        names(&["WAYLAND_DISPLAY", "DISPLAY"]),
        ["wl-paste", "xclip", "xsel"]
    );
    assert_eq!(names(&["DISPLAY"]), ["xclip", "xsel"]);
    assert!(names(&[]).is_empty());
}

#[test]
fn the_first_unreadable_paste_names_the_terminals_own_paste_key() {
    let at = |variables: &[(&str, &str)], remote: bool, windows: bool| {
        let var = |name: &str| {
            let value = variables.iter().find(|(set, _)| *set == name);
            value.map_or_else(String::new, |(_, value)| (*value).to_owned())
        };
        paste_key(var, remote, windows)
    };
    let key = |variables: &[(&str, &str)], remote: bool| at(variables, remote, false);
    let windows = [("WT_SESSION", "0b1c"), ("TERM_PROGRAM", "tmux")];
    assert_eq!(
        key(&windows, false),
        "Windows Terminal pastes with Ctrl+Shift+V"
    );
    let native = |variables: &[(&str, &str)]| at(variables, false, true);
    let console = "the Windows console pastes with a right click";
    assert_eq!(native(&[("USERNAME", "someone")]), console);
    assert_eq!(
        native(&[("WT_SESSION", "0b1c")]),
        "Windows Terminal pastes with Ctrl+Shift+V"
    );
    assert_ne!(native(&[("TERM_PROGRAM", "WezTerm")]), console);
    assert_ne!(native(&[("ConEmuPID", "4242")]), console);
    assert_ne!(native(&[("TERM", "xterm-256color")]), console);
    assert_eq!(
        key(&[("LC_TERMINAL", "iTerm2")], true),
        "iTerm2 pastes with Command+V"
    );
    assert_eq!(
        key(&[("TERM_PROGRAM", "Apple_Terminal")], false),
        "Apple's Terminal pastes with Command+V"
    );
    assert_eq!(
        key(&[("XTERM_VERSION", "XTerm(390)")], false),
        "xterm pastes only selected text, with Shift+Insert"
    );
    assert_eq!(
        key(&[], true),
        "most terminals paste with Ctrl+Shift+V, a Mac's with Command+V"
    );
    let local = match cfg!(target_os = "macos") {
        true => "paste with Command+V",
        false => "most terminals paste with Ctrl+Shift+V",
    };
    assert_eq!(key(&[("TERM", "xterm-256color")], false), local);

    let named = AtomicBool::new(false);
    let first = unreadable("Cannot read clipboard text".to_owned(), &named);
    let (why, hint) = first.split_once("; ").unwrap();
    assert_eq!(why, "Cannot read clipboard text");
    assert!(hint.contains(" with "), "{hint}");
    let later = unreadable("Cannot read clipboard text (ended)".to_owned(), &named);
    assert_eq!(later, "Cannot read clipboard text (ended)");
}

#[test]
#[cfg_attr(windows, ignore = "runs `sh` scripts as programs")]
fn a_paste_takes_what_the_tool_writes_when_it_succeeds() {
    let sh = |script: &str| read("sh", &["-c", script]);
    assert_eq!(
        sh("printf 'one\\r\\ntwo \\342\\200\\224'").as_deref(),
        Some("one\r\ntwo \u{2014}")
    );
    assert_eq!(sh("printf partial; exit 1"), None);
    assert_eq!(sh("head -c 10485761 /dev/zero"), None);
    assert_eq!(read("scramjet-rs-no-such-tool", &[]), None);
}

#[test]
#[cfg_attr(windows, ignore = "runs `sh` scripts as programs")]
fn an_image_is_taken_in_the_first_type_read_sends_that_the_tool_lists() {
    let listed = "TARGETS\ntext/plain\nimage/bmp\nimage/gif\nIMAGE/JPEG; q=1\n";
    assert_eq!(preferred(listed), Some(("image/jpeg", "jpg")));
    assert_eq!(
        preferred("image/png\nimage/webp"),
        Some(("image/png", "png"))
    );
    assert_eq!(preferred("text/plain\nimage/bmp\nimage/tiff"), None);
    let png = output("sh", &["-c", "printf '\\211PNG\\r\\n\\000'"], IMAGE_MAX);
    assert_eq!(png.as_deref(), Some(&b"\x89PNG\r\n\0"[..]));
}

#[test]
fn a_pasted_image_is_saved_to_a_new_file_only_the_user_reads() {
    let directory = env::temp_dir().join(format!("scramjet-clipboard-test-{}", process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let _scratch = Scratch(directory.clone());
    let directory = directory.to_string_lossy().into_owned();
    let first = save(
        b"one",
        "png",
        &format!("{directory}{}", std::path::MAIN_SEPARATOR),
    )
    .unwrap();
    let second = save(b"two", "jpg", &directory).unwrap();
    let read = |path: &str| std::fs::read(path).unwrap();
    assert_eq!(
        (read(&first), read(&second)),
        (b"one".to_vec(), b"two".to_vec())
    );
    let named = Path::new(&directory).join("scramjet-clipboard-");
    assert!(first.starts_with(&*named.to_string_lossy()), "{first}");
    assert!(first.ends_with(".png") && second.ends_with(".jpg"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&first).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    std::fs::remove_dir_all(&directory).unwrap();
    assert!(
        save(b"three", "png", &directory)
            .unwrap_err()
            .starts_with("Cannot save the image to ")
    );
}

#[test]
#[cfg_attr(windows, ignore = "runs `sh` scripts as programs")]
fn a_macs_image_is_kept_only_when_the_script_saved_one() {
    let directory = env::temp_dir().join(format!("scramjet-clipboard-mac-{}", process::id()));
    fs::create_dir_all(&directory).unwrap();
    let _scratch = Scratch(directory.clone());
    let directory = directory.to_string_lossy().into_owned();
    let run = |script: &str| saved_by("sh", &["-c", script, "sh"], &directory);
    let path = run("printf '\\211PNG' > \"$1\"; echo saved")
        .unwrap()
        .unwrap();
    assert!(path.ends_with(".png"), "{path}");
    assert_eq!(fs::read(&path).unwrap(), b"\x89PNG");
    fs::remove_file(&path).unwrap();
    assert_eq!(run("echo none"), Ok(None));
    assert_eq!(run("echo saved"), Ok(None));
    assert_eq!(
        run("printf x > \"$1\"; exit 1"),
        Err("Cannot read the clipboard's image (sh failed)".to_owned())
    );
    assert_eq!(fs::read_dir(&directory).unwrap().count(), 0);
}

#[test]
fn osc52_carries_the_text_in_base64_up_to_scramjets_limit() {
    let encoded =
        ["", "f", "fo", "foo", "foob", "fooba", "foobar"].map(|text| base64(text.as_bytes()));
    assert_eq!(
        encoded,
        [
            "", "Zg==", "Zm8=", "Zm9v", "Zm9vYg==", "Zm9vYmE=", "Zm9vYmFy"
        ]
    );
    assert_eq!(base64("界\n".as_bytes()), "55WMCg==");
    assert_eq!(osc52("hi").as_deref(), Some("\x1b]52;c;aGk=\x07"));
    assert!(osc52(&"a".repeat(75_000)).is_some());
    assert!(osc52(&"a".repeat(75_003)).is_none());
}

#[test]
fn a_remote_copy_goes_through_the_terminal_alone_unless_too_long_for_it() {
    let sequence = Some("\x1b]52;c;aGk=\x07".to_owned());
    let unused = |_: &str| -> bool { panic!("the desktop was tried") };
    assert_eq!(copied("hi", true, true, unused), Ok(sequence.clone()));
    let long = "a".repeat(75_003);
    assert_eq!(copied(&long, true, true, |_| true), Ok(None));
    let failed = Err("Failed to copy to clipboard".to_owned());
    assert_eq!(copied(&long, true, true, |_| false), failed);
    assert_eq!(copied("hi", false, true, |_| true), Ok(None));
    assert_eq!(copied("hi", true, false, |_| true), Ok(None));
    assert_eq!(copied("hi", true, false, |_| false), Ok(sequence));
    assert_eq!(copied("hi", false, false, |_| false), failed);
}
