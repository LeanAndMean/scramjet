use super::*;

struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn every_action_is_defined_once_in_order_with_keys_that_are_keys() {
    let keymap = Keymap::defaults();
    for (at, definition) in DEFINITIONS.iter().enumerate() {
        assert_eq!(definition.binding as usize, at, "{}", definition.id);
        let none = definition.binding == B::Suspend;
        assert_eq!(keymap.0[at].is_empty(), none, "{}", definition.id);
    }
    let mut ids: Vec<_> = DEFINITIONS.iter().map(|definition| definition.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), DEFINITIONS.len());
}

#[test]
fn names_keys_as_scramjets_file_and_shows_them_as_hotkeys_does() {
    let cases = [
        ("ctrl+shift+p", "Ctrl+Shift+P"),
        ("shift+ctrl+P", "Ctrl+Shift+P"),
        ("alt+enter", "Alt+Enter"),
        ("pageUp", "Page Up"),
        ("shift+l", "Shift+L"),
        ("ctrl+-", "Ctrl+-"),
        ("ctrl+^", "Ctrl+^"),
        ("ctrl+alt+]", "Ctrl+Alt+]"),
        ("ctrl++", "Ctrl++"),
        ("esc", "Escape"),
        ("space", "Space"),
        ("f12", "F12"),
        ("f", "F"),
        ("!", "!"),
    ];
    for (name, display) in cases {
        let press = parse(name).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(shown(press), display, "{name}");
    }
    for name in ["", "ctrl+", "hyper+a", "f13", "ab", "ctrl+é"] {
        assert_eq!(parse(name), None, "{name}");
    }
}

#[test]
fn keys_are_named_as_the_file_names_them_and_read_back_the_same() {
    let keymap = Keymap::defaults();
    for press in keymap.0.iter().flatten() {
        let name = name(*press).unwrap_or_else(|| panic!("{press:?}"));
        assert_eq!(parse(&name), Some(*press), "{name}");
    }
    let cases = [
        (Press::new(Code::Char('p'), CTRL | SHIFT), "ctrl+shift+p"),
        (Press::new(Code::PageUp, 0), "pageUp"),
        (Press::new(Code::Char(' '), ALT), "alt+space"),
        (Press::new(Code::Char('+'), CTRL), "ctrl++"),
        (Press::new(Code::F(12), SHIFT), "shift+f12"),
        (Press::new(Code::Char(']'), CTRL | ALT), "ctrl+alt+]"),
    ];
    for (press, expected) in cases {
        assert_eq!(name(press).as_deref(), Some(expected));
        assert_eq!(parse(expected), Some(press), "{expected}");
    }
    assert_eq!(name(Press::new(Code::Char('é'), 0)), None);
}

#[test]
fn a_key_conflicts_with_the_actions_that_act_where_it_would() {
    let ctrl = |c| Press::new(Code::Char(c), CTRL);
    // The defaults, which tests meanwhile keep.
    let cases: [(Binding, Press, &[&str]); 7] = [
        (B::FollowUp, ctrl('k'), &["Delete to end of line (Editing)"]),
        // The editor's and the lists' keys do not meet; those of each list and all lists do.
        (B::CursorDown, ctrl('r'), &[]),
        (
            B::SelectDown,
            ctrl('r'),
            &[
                "Rename the session (In /resume)",
                "Reset this project's sandbox to the defaults (In /sandbox)",
            ],
        ),
        (B::SessionRename, ctrl('l'), &[]),
        (
            B::SessionRename,
            ctrl('o'),
            &["Toggle tool output expansion (Other)"],
        ),
        (
            B::FollowUp,
            Press::new(Code::Char('q'), SHIFT),
            &["typing it in the prompt"],
        ),
        (B::SelectUp, Press::new(Code::Char('k'), 0), &[]),
    ];
    for (binding, press, expected) in cases {
        assert_eq!(conflicts(binding, press), expected, "{binding:?} {press:?}");
    }
}

#[test]
fn saving_sets_one_actions_keys_and_keeps_the_rest_of_the_file() {
    let directory =
        std::env::temp_dir().join(format!("scramjet-rs-keys-save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    let _scratch = Scratch(directory.clone());
    let settings = directory.join("settings.json");
    let read = || -> Value {
        serde_json::from_str(&std::fs::read_to_string(path(&settings)).unwrap()).unwrap()
    };
    let ctrl = |c| Press::new(Code::Char(c), CTRL);
    let saved = [
        save(&settings, B::FollowUp, &[ctrl('q')]),
        save(
            &settings,
            B::ModelSelect,
            &[ctrl('l'), Press::new(Code::F(5), 0)],
        ),
        save(&settings, B::ThinkingToggle, &[]),
    ];
    let text = std::fs::read_to_string(path(&settings)).unwrap();
    // Another program's entry stays, as does a key the user wrote wrong.
    std::fs::write(
        path(&settings),
        text.replacen('{', "{\"app.nothing\": 1, \"app.exit\": \"hyper+x\",", 1),
    )
    .unwrap();
    // The defaults take the entry out.
    let restored = save(&settings, B::FollowUp, &defaults_of(B::FollowUp));
    let file = read();
    std::fs::write(path(&settings), "{\"app.exit\": ").unwrap();
    let broken = save(&settings, B::Exit, &[ctrl('x')]);
    let left = std::fs::read_to_string(path(&settings)).unwrap();
    assert!(saved.iter().all(Result::is_ok), "{saved:?}");
    assert_eq!(restored, Ok(()));
    assert_eq!(
        file,
        serde_json::json!({
            "app.nothing": 1,
            "app.exit": "hyper+x",
            "app.model.select": ["ctrl+l", "f5"],
            "app.thinking.toggle": [],
        })
    );
    assert!(text.ends_with("}\n") && text.contains("\n  \"app.message.followUp\": \"ctrl+q\""));
    // A file that cannot be read stays as it is.
    assert!(
        broken
            .unwrap_err()
            .contains("keybindings.json: EOF while parsing")
    );
    assert_eq!(left, "{\"app.exit\": ");
}

#[test]
fn hints_name_each_actions_first_key_and_keys_alike_together() {
    let keymap = Keymap::defaults();
    let hinted = |keymap: &Keymap, bindings: &[Binding]| keymap.hinted(bindings, &[], true);
    let filters = [
        B::TreeFilterDefault,
        B::TreeFilterNoTools,
        B::TreeFilterUserOnly,
    ];
    let cases: [(&[Binding], &str); 7] = [
        (&[B::SelectUp, B::SelectDown], "↑↓"),
        (&[B::TreeFoldOrUp, B::TreeUnfoldOrDown], "Ctrl+←→"),
        (&filters, "Ctrl+D/T/U"),
        (
            &[B::TreeFilterCycleForward, B::TreeFilterCycleBackward],
            "Tab/Shift+Tab",
        ),
        (&[B::SelectConfirm, B::SelectCancel], "Enter/Esc"),
        (&[B::PageDown], "PgDn"),
        (&[B::Dequeue], "Alt+Up"),
    ];
    for (bindings, hint) in cases {
        assert_eq!(hinted(&keymap, bindings).as_deref(), Some(hint));
    }
    // The user's keys, and actions left without any.
    let (keymap, _) = Keymap::read(
        r#"{"tui.select.up": ["ctrl+k", "up"], "tui.select.down": [],
                "app.message.dequeue": "ctrl+q", "app.tree.filter.noTools": []}"#,
    );
    assert_eq!(
        hinted(&keymap, &[B::SelectUp, B::SelectDown]).as_deref(),
        Some("Ctrl+K")
    );
    assert_eq!(hinted(&keymap, &[B::SelectDown]), None);
    assert_eq!(hinted(&keymap, &[B::Dequeue]).as_deref(), Some("Ctrl+Q"));
    assert_eq!(hinted(&keymap, &filters).as_deref(), Some("Ctrl+D/U"));
}

#[test]
fn hints_name_the_keys_that_reach_scramjet_in_each_terminal() {
    let keepers = |variables: &[(&str, &str)], mac: bool| {
        let var = |name: &str| {
            let found = variables.iter().find(|(n, _)| *n == name);
            found.map_or(String::new(), |(_, value)| (*value).to_owned())
        };
        keepers_in(var, mac)
    };
    let keymap = Keymap::defaults();
    let hinted = |bindings: &[Binding], keepers: &[Keeper], reported: bool| {
        keymap.hinted(bindings, keepers, reported)
    };
    // Every action's first key reaches every terminal measured, without reporting too, but
    // for the keys that serve only with it.
    for keepers in [
        &keepers(&[], false),
        &keepers(&[("XTERM_VERSION", "XTerm(390)")], false),
    ] {
        let cases: [(&[Binding], &str); 7] = [
            (&[B::FollowUp], "Ctrl+S"),
            (&[B::NewLine], "Ctrl+J"),
            (&[B::ModelCycleBackward], ""),
            (
                &[B::TreeFilterCycleForward, B::TreeFilterCycleBackward],
                "Tab/Shift+Tab",
            ),
            (&[B::SelectPageAbove, B::SelectPageBelow], "Alt+PgUp/PgDn"),
            (&[B::Undo], "Ctrl+Z"),
            (&[B::PasteImage], "Ctrl+V"),
        ];
        for (bindings, hint) in cases {
            let shown = hinted(bindings, keepers, false).unwrap_or_default();
            assert_eq!(shown, hint, "{bindings:?}");
        }
    }
    assert_eq!(
        hinted(&[B::NewLine], &[], true).as_deref(),
        Some("Shift+Enter")
    );
    assert_eq!(
        hinted(&[B::ModelCycleBackward], &[], true).as_deref(),
        Some("Ctrl+Shift+P")
    );
    let windows = keepers(&[("WT_SESSION", "5f1c")], false);
    assert_eq!(
        hinted(&[B::PasteImage], &windows, true).as_deref(),
        Some("Alt+V")
    );
    assert_eq!(
        hinted(&[B::FollowUp], &windows, true).as_deref(),
        Some("Ctrl+S")
    );
    assert_eq!(
        kept_by(keymap.of(B::PasteImage).iter().copied(), &windows, true),
        [("Windows Terminal", vec!["Ctrl+V".to_owned()])]
    );
    assert_eq!(
        kept_by(keymap.of(B::NewLine).iter().copied(), &[], false),
        [(NOT_REPORTED, vec!["Shift+Enter".to_owned()])]
    );
    // Ctrl+_ and Ctrl+Z serve everywhere; Ctrl+Shift+- and Ctrl+/ arrive as Ctrl+_ without
    // reporting, and Ctrl+- not at all.
    assert_eq!(
        kept_by(keymap.of(B::Undo).iter().copied(), &[], false),
        [(
            NOT_REPORTED,
            ["Ctrl+Shift+-", "Ctrl+-", "Ctrl+/"]
                .map(str::to_owned)
                .to_vec()
        )]
    );
    assert_eq!(
        kept_by(keymap.of(B::Undo).iter().copied(), &windows, true),
        [("Windows Terminal", vec!["Ctrl+-".to_owned()])]
    );
    assert_eq!(
        hinted(&[B::Undo], &windows, true).as_deref(),
        Some("Ctrl+Z")
    );
    let vte = keepers(&[("VTE_VERSION", "7600")], false);
    let words = [B::SelectWordLeft, B::SelectWordRight];
    assert_eq!(hinted(&words, &[], false).as_deref(), Some("Ctrl+Shift+←→"));
    assert_eq!(hinted(&words, &vte, false).as_deref(), Some("Shift+Alt+←→"));
    let apple = keepers(&[("TERM_PROGRAM", "Apple_Terminal")], true);
    assert_eq!(
        hinted(&[B::SelectPageAbove, B::SelectPageBelow], &apple, false).as_deref(),
        Some("Shift+PgUp/PgDn")
    );
    let cases: [(Binding, Option<&str>); 4] = [
        (B::PasteImage, Some("Ctrl+V")),
        (B::SelectLineUp, None),
        (B::CursorWordLeft, Some("Alt+Left")),
        (B::TreeFoldOrUp, Some("Alt+Left")),
    ];
    for (binding, hint) in cases {
        assert_eq!(
            hinted(&[binding], &apple, false).as_deref(),
            hint,
            "{binding:?}"
        );
    }
    // Another terminal started from GNOME Terminal sets its own TERM_PROGRAM.
    let inner = keepers(
        &[("VTE_VERSION", "7600"), ("TERM_PROGRAM", "vscode")],
        false,
    );
    assert!(inner.is_empty());
    assert_eq!(
        keepers(&[("VTE_VERSION", "7600"), ("TERM_PROGRAM", "tmux")], false).len(),
        1
    );
}

#[test]
fn ctrl_underscore_means_a_ctrl_minus_from_the_file() {
    let (keymap, _) = Keymap::read(r#"{"tui.editor.undo": "ctrl+-"}"#);
    let underscore = Press::new(Code::Char('_'), CTRL);
    assert!(keymap.has(B::Undo, underscore));
    assert!(keymap.has(B::Undo, Press::new(Code::Char('-'), CTRL)));
    assert!(Keymap::defaults().has(B::Undo, underscore));
    let (keymap, _) = Keymap::read(r#"{"tui.editor.undo": "ctrl+z"}"#);
    assert!(!keymap.has(B::Undo, underscore));
}

#[test]
fn the_users_file_replaces_an_actions_keys_and_says_what_it_ignores() {
    let (keymap, warnings) = Keymap::read(
        r#"{
                "app.message.followUp": ["ctrl+q", "ctrl+q"],
                "app.tools.expand": "f2",
                "app.thinking.toggle": [],
                "app.nothing": "ctrl+a",
                "app.model.select": ["ctrl+l", "hyper+l"],
                "app.exit": 4
            }"#,
    );
    let ctrl = |c| Press::new(Code::Char(c), CTRL);
    assert_eq!(keymap.0[B::FollowUp as usize], [ctrl('q')]);
    // The key given is taken from the quote's defaults, as it acts at the prompt too, and
    // stays an action's elsewhere.
    assert!(keymap.0[B::Quote as usize].is_empty());
    assert_eq!(Keymap::defaults().0[B::Quote as usize], [ctrl('q')]);
    let (elsewhere, _) = Keymap::read(r#"{"app.session.rename": "ctrl+o", "tui.select.up": "k"}"#);
    assert_eq!(elsewhere.0[B::ToolsExpand as usize], [ctrl('o')]);
    assert_eq!(elsewhere.0[B::SessionDelete as usize], [ctrl('d')]);
    assert_eq!(
        keymap.0[B::ToolsExpand as usize],
        [Press::new(Code::F(2), 0)]
    );
    assert!(keymap.0[B::ThinkingToggle as usize].is_empty());
    assert_eq!(keymap.0[B::ModelSelect as usize], [ctrl('l')]);
    assert_eq!(keymap.0[B::Exit as usize], [ctrl('d')]);
    assert_eq!(
        warnings,
        [
            "app.exit must be a key or a list of keys; ignored",
            r#"app.model.select: "hyper+l" is no key; ignored"#,
            "app.nothing is no action; ignored",
        ]
    );
    let (keymap, warnings) = Keymap::read("[1]");
    assert_eq!((keymap, warnings.len()), (Keymap::defaults(), 1));
}

#[test]
fn the_file_beside_the_settings_is_read_and_missing_means_the_defaults() {
    let directory = std::env::temp_dir().join(format!("scramjet-rs-keymap-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let _scratch = Scratch(directory.clone());
    let settings = directory.join("settings.json");
    assert_eq!(path(&settings), directory.join(FILE));
    assert!(load(Some(&settings)).is_empty());
    std::fs::write(path(&settings), "{\"tui.select.up\": \"bogus\"}").unwrap();
    let problems = load(Some(&settings));
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0]
            .text
            .ends_with(r#"keybindings.json: tui.select.up: "bogus" is no key; ignored"#)
    );
    // What it read is the keymap in use, the defaults here, as tests running meanwhile expect.
    assert_eq!(*CURRENT.read().unwrap(), Keymap::defaults());
}

/// `tests/compatibility`'s keybindings files, as earlier versions wrote them, each action
/// taking the keys they give (the compatibility promise).
#[test]
fn earlier_versions_files_are_read_as_they_were() {
    let fixtures = std::path::PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or(env!("CARGO_MANIFEST_DIR").into()),
    )
    .join("tests/compatibility");
    for version in std::fs::read_dir(&fixtures).unwrap() {
        let path = version.unwrap().path().join("config/scramjet").join(FILE);
        let text = std::fs::read_to_string(&path).unwrap();
        let (keymap, warnings) = Keymap::read(&text);
        assert!(warnings.is_empty(), "{}: {warnings:?}", path.display());
        let Ok(Value::Object(file)) = serde_json::from_str(&text) else {
            panic!("{}", path.display())
        };
        for (id, keys) in file {
            let at = (DEFINITIONS.iter()).position(|definition| definition.id == id);
            let names: Vec<&str> = match &keys {
                Value::String(name) => vec![name],
                keys => (keys.as_array().unwrap().iter())
                    .map(|name| name.as_str().unwrap())
                    .collect(),
            };
            let presses: Vec<Press> = names.iter().map(|name| parse(name).unwrap()).collect();
            assert_eq!(keymap.0[at.unwrap()], presses, "{id}");
        }
        // Ctrl+Q, which these files give to the follow-up, stays its alone.
        let ctrl_q = Press::new(Code::Char('q'), CTRL);
        let holders = (keymap.0.iter())
            .filter(|keys| keys.contains(&ctrl_q))
            .count();
        assert_eq!(holders, 1, "{}", path.display());
    }
}

#[test]
fn hotkeys_note_where_option_with_a_letter_types_a_character() {
    let typist = |program: &str| {
        option_typist_in(|name| match name {
            "TERM_PROGRAM" => program.to_owned(),
            _ => String::new(),
        })
    };
    let keymap = Keymap::defaults();
    let all = || keymap.0.iter().flatten().copied();
    assert_eq!(typist("WezTerm"), None);
    assert_eq!(option_note(typist("tmux"), all()), None);
    let apple = option_note(typist("Apple_Terminal"), all()).expect("a note");
    assert!(
        apple.starts_with("Apple's Terminal types a character"),
        "{apple}"
    );
    assert!(apple.contains("\"Use Option as Meta key\""), "{apple}");
    for key in ["Alt+C", "Alt+O", "Alt+V", "Alt+B"] {
        assert!(apple.contains(key), "{key} in {apple}");
    }
    // Alt with other keys than letters arrives, Alt+Enter so reported.
    assert!(
        !apple.contains("Alt+Enter") && !apple.contains("Alt+Up"),
        "{apple}"
    );
    let iterm = option_note(typist("iTerm.app"), keymap.of(B::CopyOther).iter().copied());
    assert_eq!(
        iterm.as_deref(),
        Some(
            "iTerm2 types a character for Option with a letter unless the profile's Left Option \
             key is Esc+ (Settings → Profiles → Keys): Alt+C arrives only then."
        )
    );
    assert_eq!(
        option_note(typist("iTerm.app"), keymap.of(B::Copy).iter().copied()),
        None
    );
}
