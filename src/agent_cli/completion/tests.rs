use super::*;
use crate::agent_cli::editor::{Action, Editor};
use crate::agent_cli::keys::Key;
use crate::agent_cli::keys::tests::key;
use std::{path::PathBuf, sync::Arc};

#[test]
fn completion_rows_escape_control_characters() {
    let loaded = [("z\x1b[2J".to_owned(), "clears\x1b]0;title\x07".to_owned())];
    let list = Completion::slash("/z", &loaded).unwrap();
    assert_eq!(
        plain(list.rows(60, 5)),
        ["→ /z\\u{1b}[2J  clears\\u{1b}]0;title\\u{7}"]
    );
}

fn plain(rows: Vec<String>) -> Vec<String> {
    rows.iter()
        .map(|row| {
            row.replace(crate::agent_cli::style::COMPLETION_SELECTED.get(), "")
                .replace(crate::agent_cli::style::MUTED.get(), "")
                .replace(crate::agent_cli::style::RESET, "")
        })
        .collect()
}

fn labels(list: &Completion) -> Vec<&str> {
    list.items.iter().map(|item| item.label.as_str()).collect()
}

#[test]
fn slash_commands_filter_and_complete_with_a_trailing_space() {
    let list = Completion::slash("/", &[]).unwrap();
    assert_eq!(
        labels(&list),
        [
            "/settings",
            "/model",
            "/scoped-models",
            "/effort",
            "/theme",
            "/export",
            "/import",
            "/copy",
            "/rename",
            "/status",
            "/usage",
            "/context",
            "/hooks",
            "/system-prompt",
            "/release-notes",
            "/hotkeys",
            "/keybindings",
            "/fork",
            "/branch",
            "/tree",
            "/login",
            "/logout",
            "/clear",
            "/compact",
            "/goal",
            "/loop",
            "/resume",
            "/reload",
            "/autopilot",
            "/mcp",
            "/sandbox",
            "/add-dir",
            "/exit",
        ]
    );
    let count = SLASH_COMMANDS.len();
    let rows = plain(list.rows(60, 5));
    assert_eq!(
        rows[..5],
        [
            "→ /settings       Open settings menu",
            "  /model          Select model (opens selector UI)",
            "  /scoped-models  Enable/disable models for Ctrl+P cycling",
            "  /effort         Set the thinking level, or pick it from …",
            "  /theme          Change the theme, or pick it from a list…",
        ]
    );
    assert_eq!(rows[5], format!("  (1/{count})"));
    // The selected row stays in the middle where it can; a narrow terminal drops descriptions.
    let mut list = list;
    for _ in 0..8 {
        list.select(false);
    }
    let rows = plain(list.rows(24, 5));
    assert_eq!(
        rows[..5],
        ["  /import", "  /copy", "→ /rename", "  /status", "  /usage"]
    );
    assert_eq!(rows[5], format!("  (9/{count})"));
    for _ in 0..count - 8 {
        list.select(false);
    }
    assert_eq!(list.selected, 0);
    list.select(true);
    assert_eq!(list.items[list.selected].label, "/exit");

    let mut buffer = Buffer {
        text: "/resu rest".into(),
        cursor: 5,
        anchor: None,
    };
    let list = Completion::slash(&buffer.text[..buffer.cursor], &[]).unwrap();
    assert_eq!(labels(&list), ["/resume"]);
    list.apply(&mut buffer);
    assert_eq!((buffer.text.as_str(), buffer.cursor), ("/resume  rest", 8));

    assert!(Completion::slash("/zz", &[]).is_none());
    assert!(Completion::slash("/model ", &[]).is_none());
    assert!(Completion::slash("a /model", &[]).is_none());
}

#[test]
fn slash_commands_match_fuzzily_and_rank_best_matches_first() {
    let list = Completion::slash("/mdl", &[]).unwrap();
    assert_eq!(labels(&list), ["/model", "/scoped-models"]);

    let list = Completion::slash("/m", &[]).unwrap();
    assert_eq!(labels(&list)[..2], ["/mcp", "/model"]);
    assert!(labels(&list).contains(&"/compact"));
    assert!(Completion::slash("/zzz", &[]).is_none());
}

#[test]
fn another_name_typed_in_full_lists_its_command_first() {
    let loaded = [("mach12:pr-review-assessment".to_owned(), String::new())];
    let first = |typed| labels(&Completion::slash(typed, &loaded).unwrap())[0].to_owned();
    // `reset`'s letters are in the set's command too, which Enter would otherwise run.
    assert_eq!(first("/reset"), "/clear");
    assert_eq!(first("/new"), "/clear");
    assert_eq!(first("/name"), "/rename");
    assert_eq!(first("/stats"), "/usage");
    assert_eq!(first("/quit"), "/exit");
    // Unlisted names are not in the list until typed in full.
    assert!(Completion::slash("/qui", &loaded).is_none());
    let all = Completion::slash("/", &loaded).unwrap();
    assert!(
        !labels(&all)
            .iter()
            .any(|label| ["/new", "/quit", "/name"].contains(label))
    );
}

#[test]
fn built_in_arguments_complete_as_scramjets() {
    let models = [
        "openai/gpt-6-luna",
        "anthropic/claude-haiku-5-5",
        "openai/gpt-6.1-sol",
    ]
    .map(String::from);
    // The models in the providers' order, then those matching what is typed, best first,
    // each by its id with its provider.
    let list = Completion::argument("/model ", &models, &[]).unwrap();
    assert_eq!(
        labels(&list),
        ["gpt-6-luna", "claude-haiku-5-5", "gpt-6.1-sol"]
    );
    assert_eq!(
        plain(list.rows(60, 5))[..2],
        [
            format!("→ gpt-6-luna{}openai", " ".repeat(22)),
            format!("  claude-haiku-5-5{}anthropic", " ".repeat(16))
        ]
    );
    let list = Completion::argument("/model 6 sol", &models, &[]).unwrap();
    assert_eq!(labels(&list), ["gpt-6.1-sol"]);
    let list = Completion::argument("/model luna openai", &models, &[]).unwrap();
    assert_eq!(labels(&list), ["gpt-6-luna"]);
    // An id two providers offer is two entries, the one typed in full selected.
    let twice = [
        "openai/gpt-6.1-sol",
        "openai/gpt-6-luna",
        "github-copilot/gpt-6-luna",
    ];
    let twice = twice.map(String::from);
    let list = Completion::argument("/model gpt-6-luna", &twice, &[]).unwrap();
    let shown: Vec<_> = (list.items.iter())
        .map(|item| (item.label.as_str(), item.description.as_str()))
        .collect();
    assert_eq!(
        shown,
        [("gpt-6-luna", "openai"), ("gpt-6-luna", "github-copilot")]
    );
    assert_eq!(list.items[list.selected].value, "openai/gpt-6-luna");
    // Equal matches put the shorter id first, as Scramjet's `fuzzyFilter` does.
    let gpt = ["openai/gpt-6.1-sol", "openai/gpt-6-luna"].map(String::from);
    let list = Completion::argument("/model gpt", &gpt, &[]).unwrap();
    assert_eq!(labels(&list), ["gpt-6-luna", "gpt-6.1-sol"]);
    let list = Completion::slash("/se", &[]).unwrap();
    assert_eq!(labels(&list)[0], "/settings");
    let mut buffer = Buffer {
        text: "/model hai".into(),
        cursor: 10,
        anchor: None,
    };
    Completion::argument(&buffer.text, &models, &[])
        .unwrap()
        .apply(&mut buffer);
    assert_eq!(
        (buffer.text.as_str(), buffer.cursor),
        ("/model anthropic/claude-haiku-5-5", 33)
    );
    // `/autopilot`'s words are those that start with what is typed, as typed, and so are
    // `/mcp reconnect`'s servers.
    let servers = ["tavily", "test"].map(String::from);
    let words =
        |before| Completion::argument(before, &[], &servers).map(|list| labels(&list).join(" "));
    assert_eq!(words("/autopilot ").unwrap(), "on off status");
    assert_eq!(words("/autopilot o").unwrap(), "on off");
    assert_eq!(words("/autopilot st").unwrap(), "status");
    assert!(words("/autopilot O").is_none());
    assert!(words("/autopilot on x").is_none());
    assert_eq!(words("/mcp r").unwrap(), "reconnect");
    assert_eq!(
        words("/mcp ").unwrap(),
        "reconnect enable disable login logout"
    );
    assert_eq!(words("/mcp lo").unwrap(), "login logout");
    assert_eq!(words("/mcp login ").unwrap(), "tavily test");
    assert_eq!(words("/mcp reconnect ").unwrap(), "all tavily test");
    assert_eq!(words("/mcp disable t").unwrap(), "tavily test");
    assert_eq!(words("/mcp enable ").unwrap(), "all tavily test");
    assert!(words("/mcp x ").is_none());
    assert_eq!(words("/mcp reconnect  t").unwrap(), "tavily test");
    assert!(words("/mcp reconnect x").is_none());
    assert!(words("/mcp reconnect test x").is_none());
    let mut buffer = Buffer {
        text: "/mcp reconnect ta".into(),
        cursor: 17,
        anchor: None,
    };
    let list = Completion::argument(&buffer.text, &[], &servers).unwrap();
    list.apply(&mut buffer);
    assert_eq!(buffer.text, "/mcp reconnect tavily");
    // Nothing else completes: other commands, a later line, no models.
    assert!(Completion::argument("/name ", &models, &[]).is_none());
    assert!(Completion::argument("/model x\nhai", &models, &[]).is_none());
    assert!(Completion::argument("say /model ", &models, &[]).is_none());
    assert!(Completion::argument("/model ", &[], &[]).is_none());
    assert!(Completion::argument("/model zzz", &models, &[]).is_none());
}

#[test]
fn a_list_shows_as_many_entries_as_it_is_given() {
    let models: Vec<String> = (1..=9).map(|n| format!("model-{n}")).collect();
    let mut editor = Editor::new(
        Vec::new(),
        Arc::default(),
        PathBuf::new(),
        Completions::default(),
        models,
        false,
    );
    let mut draft = editor.draft("/model".into());
    editor.key(&mut draft, Key::Text(" ".into()), false);
    let shown = |most| plain(draft.completion_rows(40, most));
    assert_eq!(shown(3), ["→ model-1", "  model-2", "  model-3", "  (1/9)"]);
    assert_eq!(shown(7).len(), 8);
    assert_eq!(shown(20).len(), 9, "all nine, without a position");
}

#[test]
fn enter_puts_in_an_argument_without_sending_it() {
    let models = vec!["claude-haiku-5-5".to_owned(), "gpt-6-luna".to_owned()];
    let mut editor = Editor::new(
        Vec::new(),
        Arc::default(),
        PathBuf::new(),
        Completions::default(),
        models,
        false,
    );
    let mut draft = editor.draft("/model".into());
    for text in [" ", "luna"] {
        let key = Key::Text(text.into());
        assert_eq!(editor.key(&mut draft, key, false), Action::Edited(true));
    }
    assert_eq!(plain(draft.completion_rows(40, 5)), ["→ gpt-6-luna"]);
    assert_eq!(
        editor.key(&mut draft, key("enter"), false),
        Action::Edited(true)
    );
    assert_eq!(draft.text(), "/model gpt-6-luna");
    assert!(!draft.completing());
    assert_eq!(
        editor.key(&mut draft, key("enter"), false),
        Action::Submit("/model gpt-6-luna".into())
    );
    // One typed in full is sent at once.
    let mut draft = editor.draft("/autopilot o".into());
    assert_eq!(
        editor.key(&mut draft, Key::Text("n".into()), false),
        Action::Edited(true)
    );
    assert_eq!(plain(draft.completion_rows(40, 5)), ["→ on"]);
    assert_eq!(
        editor.key(&mut draft, key("enter"), false),
        Action::Submit("/autopilot on".into())
    );
}

#[test]
fn loaded_commands_are_listed_after_the_built_in_ones() {
    let loaded = [
        (
            "rs:loop".to_owned(),
            "[focus] — Build one increment".to_owned(),
        ),
        ("rs:review".to_owned(), "Review".to_owned()),
    ];
    let list = Completion::slash("/", &loaded).unwrap();
    assert_eq!(
        labels(&list)[SLASH_COMMANDS.len()..],
        ["/rs:loop", "/rs:review"]
    );
    let mut list = Completion::slash("/rs:", &loaded).unwrap();
    assert_eq!(labels(&list), ["/rs:loop", "/rs:review"]);
    list.select(false);
    assert_eq!(
        plain(list.rows(60, 5)),
        [
            "  /rs:loop    [focus] — Build one increment",
            "→ /rs:review  Review",
        ]
    );
    let mut buffer = Buffer {
        text: "/rs:l".into(),
        cursor: 5,
        anchor: None,
    };
    let list = Completion::slash("/rs:l", &loaded).unwrap();
    list.apply(&mut buffer);
    assert_eq!(buffer.text, "/rs:loop ");
    // A name too long for the column is cut before its description.
    let long = [(
        "skill:writing-scramjet-commands".to_owned(),
        "Use when creating commands".to_owned(),
    )];
    let list = Completion::slash("/skill:", &long).unwrap();
    assert_eq!(
        plain(list.rows(80, 5)),
        ["→ /skill:writing-scramjet-comma…  Use when creating commands"]
    );
    assert_eq!(
        plain(list.rows(40, 5)),
        ["→ /skill:writing-scramjet-commands"]
    );
}

#[test]
fn paths_complete_from_the_word_before_the_cursor() {
    let root = std::env::temp_dir().join(format!("sjrs-editor-paths-{}", std::process::id()));
    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _scratch = Scratch(root.clone());
    fs::create_dir_all(root.join("Alpha-dir")).unwrap();
    for file in ["alpine.txt", "also.txt", "beta", "Alpha-dir/inner.rs"] {
        fs::write(root.join(file), "").unwrap();
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.join("Alpha-dir"), root.join("link")).unwrap();

    // Directories first, then by name ignoring case.
    let list = Completion::path("see AL", &root).unwrap();
    assert_eq!(labels(&list), ["Alpha-dir/", "alpine.txt", "also.txt"]);
    assert_eq!(plain(list.rows(40, 5))[0], "→ Alpha-dir/");
    let mut buffer = Buffer {
        text: "see AL".into(),
        cursor: 6,
        anchor: None,
    };
    let mut list = list;
    list.select(false);
    list.apply(&mut buffer);
    assert_eq!(buffer.text, "see alpine.txt");

    let list = |before: &str| {
        Completion::path(before, &root).map(|list| {
            list.items
                .into_iter()
                .map(|item| item.value)
                .collect::<Vec<_>>()
        })
    };
    // As Scramjet completes the cursor's line, a word can start one.
    #[cfg(unix)]
    {
        assert_eq!(list("li").unwrap(), ["link/"]);
        assert_eq!(list("see\nli").unwrap(), ["link/"]);
    }
    assert_eq!(list("x=./Alpha-dir/").unwrap(), ["./Alpha-dir/inner.rs"]);
    assert_eq!(list("'Alpha-dir/I").unwrap(), ["Alpha-dir/inner.rs"]);
    let absolute = format!("{}/b", root.display());
    assert_eq!(list(&absolute).unwrap(), [format!("{absolute}eta")]);
    assert_eq!(list("").unwrap().len(), if cfg!(unix) { 5 } else { 4 });
    assert!(list("nothing").is_none());
    assert!(list("missing/a").is_none());

    // As Scramjet's, a path with a space is quoted, and one is completed inside an open
    // quote where a word starts, the quote after the cursor closing it.
    fs::create_dir(root.join("my dir")).unwrap();
    fs::write(root.join("my dir/a file.txt"), "").unwrap();
    fs::write(root.join("my dir/b.txt"), "").unwrap();
    assert_eq!(list("see m").unwrap(), ["\"my dir/\""]);
    assert_eq!(list("\"my d").unwrap(), ["\"my dir/\""]);
    assert_eq!(list("x \"Alpha").unwrap(), ["\"Alpha-dir/\""]);
    assert_eq!(
        list("x=\"my dir/").unwrap(),
        ["\"my dir/a file.txt\"", "\"my dir/b.txt\""]
    );
    // A quote inside a word opens none; a closed one ends the word.
    assert_eq!(list("a\"Alpha").unwrap(), ["Alpha-dir/"]);
    assert_eq!(list("\"x\" Alpha").unwrap(), ["Alpha-dir/"]);
    // A quote on an earlier line is closed by its end.
    assert_eq!(list("\"a\nAlpha").unwrap(), ["Alpha-dir/"]);
    let tab = |text: &str, cursor: usize| {
        let mut buffer = Buffer {
            text: text.into(),
            cursor,
            anchor: None,
        };
        Completion::path(&text[..cursor], &root)
            .unwrap()
            .apply(&mut buffer);
        (buffer.text, buffer.cursor)
    };
    assert_eq!(tab("see my", 6), ("see \"my dir/\"".into(), 12));
    assert_eq!(
        tab("see \"my dir/b\" x", 13),
        ("see \"my dir/b.txt\" x".into(), 18)
    );
    assert_eq!(
        tab("\"Alpha-dir/", 11),
        ("\"Alpha-dir/inner.rs\"".into(), 20)
    );

    let home = std::env::home_dir().unwrap();
    let name = fs::read_dir(&home)
        .unwrap()
        .filter_map(|entry| entry.unwrap().file_name().into_string().ok())
        .min()
        .unwrap();
    assert!(
        list("~")
            .unwrap()
            .iter()
            .all(|value| value.trim_start_matches('"').starts_with("~/"))
    );
    assert!(list(&format!("~/{name}")).unwrap().iter().any(|value| {
        value
            .trim_start_matches('"')
            .starts_with(&format!("~/{name}"))
    }));
}

#[test]
fn file_references_select_the_best_match_and_are_put_in_as_scramjet_does() {
    let item = |value: &str, label: &str| Suggestion {
        value: value.into(),
        label: label.into(),
        description: value.trim_start_matches(['@', '"']).into(),
    };
    let apply = |text: &str, cursor: usize, start: usize, value: &str, label: &str| {
        let mut buffer = Buffer {
            text: text.into(),
            cursor,
            anchor: None,
        };
        Completion::found(start, vec![item(value, label)], &buffer)
            .unwrap()
            .apply(&mut buffer);
        (buffer.text, buffer.cursor)
    };
    // A file gets a space after it, a directory none.
    assert_eq!(
        apply("see @edi and", 8, 4, "@src/editor.rs", "editor.rs"),
        ("see @src/editor.rs  and".into(), 19)
    );
    assert_eq!(apply("@sr", 3, 0, "@src/", "src/"), ("@src/".into(), 5));
    // A quoted directory leaves the cursor inside its quotes, and a quoted entry closes the
    // quote that follows the cursor.
    assert_eq!(
        apply("@\"my", 4, 0, "@\"my dir/\"", "my dir/"),
        ("@\"my dir/\"".into(), 9)
    );
    assert_eq!(
        apply("@\"my\" x", 4, 0, "@\"my file\"", "my file"),
        ("@\"my file\"  x".into(), 11)
    );
    assert_eq!(
        apply("@my\"", 3, 0, "@\"my file\"", "my file"),
        ("@\"my file\" \"".into(), 11)
    );

    let buffer = Buffer {
        text: "@src/ed".into(),
        cursor: 7,
        anchor: None,
    };
    let items = || {
        vec![
            item("@lib/edit.rs", "edit.rs"),
            item("@src/editor.rs", "editor.rs"),
        ]
    };
    let list = Completion::found(0, items(), &buffer).unwrap();
    assert_eq!(list.selected, 1);
    assert_eq!(
        plain(list.rows(60, 5)),
        [
            "  edit.rs                         lib/edit.rs",
            "→ editor.rs                       src/editor.rs",
        ]
    );
    let buffer = Buffer {
        text: "@xyz".into(),
        cursor: 4,
        anchor: None,
    };
    assert_eq!(Completion::found(0, items(), &buffer).unwrap().selected, 0);
    assert!(Completion::found(0, Vec::new(), &buffer).is_none());
}
