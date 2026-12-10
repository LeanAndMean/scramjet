use super::*;
use std::{fs, path::PathBuf, time::Duration};

fn mention(start: usize, query: &str, quoted: bool) -> Option<Mention> {
    Some(Mention {
        start,
        query: query.into(),
        quoted,
    })
}

#[test]
fn a_mention_is_the_at_word_before_the_cursor() {
    assert_eq!(Mention::find("see @src/ag"), mention(4, "src/ag", false));
    assert_eq!(Mention::find("@"), mention(0, "", false));
    assert_eq!(Mention::find("one\n@two"), mention(4, "two", false));
    assert_eq!(Mention::find("see @\"my fi"), mention(4, "my fi", true));
    assert_eq!(Mention::find("x=@a"), mention(2, "a", false));
    // A quote that no `@` opens ends the word as other delimiters do.
    assert_eq!(Mention::find("say \"@foo"), mention(5, "foo", false));
    assert_eq!(Mention::find("a@b"), None);
    assert_eq!(Mention::find("@a b"), None);
    assert_eq!(Mention::find("\"x\" @y"), mention(4, "y", false));
    assert_eq!(Mention::find("é\"@x"), mention(3, "x", false));

    // Typed, only after a space, a tab or at a line's start.
    assert_eq!(Mention::typed("see @a"), mention(4, "a", false));
    assert_eq!(Mention::typed("x\n@a"), mention(2, "a", false));
    assert_eq!(Mention::typed("x=@a"), None);
    assert_eq!(Mention::typed("say \"@foo"), None);
}

#[test]
fn paths_become_patterns_of_escaped_parts() {
    assert_eq!(pattern("a.b"), "a.b");
    assert_eq!(pattern("sr/a.b"), "sr[\\\\/]a\\.b");
    assert_eq!(pattern("/x//y/"), "x[\\\\/]y[\\\\/]");
    assert_eq!(pattern("/"), "/");
}

#[test]
fn entries_rank_by_name_then_path_with_directories_first() {
    let output = "tests/agent_editor_pty.py\nsrc/agent_cli/editor.rs\nsrc/edit/\nedit\n\
                      .git/edit\nsub/.git/edit\nother.txt\nnotes/my edit.md\n";
    let found = offered(output, "edit", None, false);
    let shown: Vec<_> = found
        .iter()
        .map(|item| {
            (
                item.value.as_str(),
                item.label.as_str(),
                item.description.as_str(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("@src/edit/", "edit/", "src/edit"),
            ("@edit", "edit", "edit"),
            (
                "@src/agent_cli/editor.rs",
                "editor.rs",
                "src/agent_cli/editor.rs"
            ),
            (
                "@tests/agent_editor_pty.py",
                "agent_editor_pty.py",
                "tests/agent_editor_pty.py"
            ),
            ("@\"notes/my edit.md\"", "my edit.md", "notes/my edit.md"),
        ]
    );
    // Under a directory the query named, and quoted when the mention opened a quote.
    let found = offered("b.rs\nsub/\n", "", Some("~/a/"), true);
    let values: Vec<_> = found.iter().map(|item| item.value.as_str()).collect();
    assert_eq!(values, ["@\"~/a/b.rs\"", "@\"~/a/sub/\""]);
    // Windows' separators, shown as `/`, and `.git` left out there too.
    let found = offered("src\\a.rs\nsrc\\sub\\\n.git\\HEAD\n", "", None, false);
    let values: Vec<_> = found.iter().map(|item| item.value.as_str()).collect();
    assert_eq!(values, ["@src/a.rs", "@src/sub/"]);
    assert_eq!(found[1].label, "sub/");
    let many: String = (0..30).map(|n| format!("f{n}\n")).collect();
    assert_eq!(offered(&many, "", None, false).len(), 20);
}

#[test]
fn a_walk_finds_the_entries_of_the_project_or_a_named_directory() {
    let root = std::env::temp_dir().join(format!("sjrs-file-search-{}", std::process::id()));
    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _scratch = Scratch(root.clone());
    fs::create_dir_all(root.join("src/deep")).unwrap();
    fs::create_dir_all(root.join(".git")).unwrap();
    for file in [
        "src/deep/notes.md",
        "notes.txt",
        ".hidden-notes",
        ".git/notes",
    ] {
        fs::write(root.join(file), "").unwrap();
    }
    let found = |query: &str| {
        let mut search = Search::start(&root, Mention::find(&format!("@{query}")).unwrap());
        loop {
            if let Some(found) = search.poll() {
                let mut values: Vec<_> = found.into_iter().map(|item| item.value).collect();
                values.sort();
                return values;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    assert_eq!(
        found("notes"),
        ["@.hidden-notes", "@notes.txt", "@src/deep/notes.md"]
    );
    assert_eq!(found("src/de"), ["@src/deep/"]);
    // A directory that does not exist is part of the pattern, matched on the whole path.
    assert_eq!(found("rc/deep"), ["@src/deep/", "@src/deep/notes.md"]);
    assert_eq!(found("missing/deep"), Vec::<String>::new());
    assert_eq!(found("nothing-matches"), Vec::<String>::new());
    assert_eq!(found("a("), Vec::<String>::new());
}
