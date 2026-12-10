use super::*;

fn found(original: &str, old: &str) -> Option<String> {
    let (ranges, _) = Finder::new(original).find(old, "", false).ok()?;
    let [(start, end)] = ranges[..] else {
        return None;
    };
    Some(original[start..end].to_owned())
}

#[test]
fn old_text_stands_for_the_file_text_it_matches_with_line_endings_aside() {
    let crlf = "\u{feff}one\r\ntwo\r\nthree";
    assert_eq!(found(crlf, "one\ntwo").as_deref(), Some("one\r\ntwo"));
    assert_eq!(
        found(crlf, "one\r\ntwo\n").as_deref(),
        Some("one\r\ntwo\r\n")
    );
    assert_eq!(found(crlf, "\nthree").as_deref(), Some("\r\nthree"));
    assert_eq!(found(crlf, "one").as_deref(), Some("one"));
    assert_eq!(found(crlf, "\u{feff}one").as_deref(), Some("one"));
    assert_eq!(found("a\rb", "a\nb"), None);
}

#[test]
fn old_text_matches_loosely_only_where_it_matches_nowhere_exactly() {
    let text = "say “hi” – now  \n\tthen\u{a0}go\t\nsay \"hi\" - now\n";
    assert_eq!(
        found(text, "say \"hi\" - now").as_deref(),
        Some("say \"hi\" - now")
    );
    // Trailing whitespace inside the match goes with it; after its last line it stays.
    assert_eq!(
        found(text, "say \"hi\" — now\n\tthen go").as_deref(),
        Some("say “hi” – now  \n\tthen\u{a0}go")
    );
    assert_eq!(
        found(text, "now   \n\tthen go  \n").as_deref(),
        Some("now  \n\tthen\u{a0}go\t\n")
    );
    assert!(matches!(
        Finder::new("“a”\r\n\r\n”a“\n").find("\"a\"", "", false).err(),
        Some(Miss::Many(lines)) if lines == [1, 3]
    ));
    assert!(matches!(
        Finder::new("a \n").find("\t", "", false),
        Err(Miss::Absent)
    ));
    assert!(matches!(
        Finder::new("ab").find("b\n", "", false),
        Err(Miss::Absent)
    ));
}

#[test]
fn all_takes_every_place_old_text_is_exactly_else_loosely() {
    let all = |original: &str, old: &str| {
        let (ranges, _) = Finder::new(original).find(old, "", true).ok()?;
        Some(ranges)
    };
    assert_eq!(all("ab ab\nab", "ab"), Some(vec![(0, 2), (3, 5), (6, 8)]));
    assert_eq!(all("ab", "ab"), Some(vec![(0, 2)]));
    assert_eq!(all("aaa", "aa"), Some(vec![(0, 2)]));
    assert_eq!(all("“a” \n“a”\r\n", "\"a\""), Some(vec![(0, 7), (9, 16)]));
    assert_eq!(all("ab", "c"), None);
}

#[test]
fn what_old_text_copies_of_the_file_beyond_its_text_new_text_does_not_add_again() {
    let replaced = |original: &str, old: &str, new: &str| {
        let (ranges, new) = Finder::new(original).find(old, new, false).ok()?;
        let mut text = original.to_owned();
        text.replace_range(ranges[0].0..ranges[0].1, &new);
        Some(text)
    };
    let bom = "\u{feff}one\r\ntwo\r\n";
    assert_eq!(
        replaced(bom, "\u{feff}one", "\u{feff}uno").as_deref(),
        Some("\u{feff}uno\r\ntwo\r\n")
    );
    let crlf = "x\r\ny\r\nw\r\n";
    assert_eq!(
        replaced(crlf, "x\r\ny\r", "x\r\nz\r").as_deref(),
        Some("x\r\nz\r\nw\r\n")
    );
    assert_eq!(
        replaced(crlf, "y\r", "z").as_deref(),
        Some("x\r\nz\r\nw\r\n")
    );
    // A loose match takes the whitespace ending the old text where the file has it, else
    // matches without it.
    let code = "if “a”:\n    go()\n“b” \n";
    assert_eq!(
        replaced(code, "if \"a\":\n  ", "if \"x\":\n  ").as_deref(),
        Some("if \"x\":\n    go()\n“b” \n")
    );
    assert_eq!(
        replaced(code, "\"b\"\u{a0}\t", "c").as_deref(),
        Some("if “a”:\n    go()\nc \n")
    );
}

#[test]
fn indentation_set_aside_last_writes_new_text_as_given() {
    let replaced = |original: &str, old: &str, new: &str| {
        let (ranges, new) = Finder::new(original).find(old, new, false).ok()?;
        let mut text = original.to_owned();
        text.replace_range(ranges[0].0..ranges[0].1, &new);
        Some(text)
    };
    let code = "fn f() {\n    if a {\n        go();\n    }\n}\n";
    assert_eq!(
        replaced(
            code,
            "if a {\n        go();\n    }",
            "if b {\n        stop();\n    }"
        )
        .as_deref(),
        Some("fn f() {\n    if b {\n        stop();\n    }\n}\n")
    );
    assert_eq!(
        replaced(code, "if a {\n    go();\n}", "if b {\n    stop();\n}").as_deref(),
        Some("fn f() {\n    if b {\n    stop();\n}\n}\n")
    );
    assert_eq!(
        replaced("a:\n  b\n", "    a:\n      b", "    a:\n  c").as_deref(),
        Some("a:\n  c\n")
    );
    // Ending at a line's end, or with the next line's indentation, leaves that line as it is.
    let lines = "    a\r\n    b\r\n    c\r\n";
    assert_eq!(
        replaced(lines, "a\nb\n", "x\n").as_deref(),
        Some("    x\r\n    c\r\n")
    );
    assert_eq!(
        replaced(lines, "a\nb\n  ", "x\n  ").as_deref(),
        Some("    x\r\n    c\r\n")
    );
    assert!(matches!(
        Finder::new("  a\n b\n\n a\nb\n").find("a\n  b", "", false),
        Err(Miss::Many(lines)) if lines == [1, 4]
    ));
}

#[test]
fn new_text_takes_the_first_line_ending_of_the_file() {
    assert_eq!(
        Finder::new("a\r\nb\n").with_endings("x\ny\r\n"),
        "x\r\ny\r\n"
    );
    assert_eq!(Finder::new("a\nb\r\n").with_endings("x\r\ny\n"), "x\ny\n");
    assert_eq!(Finder::new("a").with_endings("x\r\ny"), "x\ny");
}
