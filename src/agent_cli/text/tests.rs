use super::*;

#[test]
fn clipping_counts_the_text_of_styled_rows() {
    let styled = "\x1b[2m├─ \x1b[0m\x1b[32mab\x1b[0mcd";
    assert_eq!(clip(styled, 7), styled);
    assert_eq!(
        clip(styled, 6),
        "\x1b[2m├─ \x1b[0m\x1b[32mab\x1b[0m…\x1b[0m"
    );
    assert_eq!(clip(styled, 4), "\x1b[2m├─ \x1b[0m\x1b[32m…\x1b[0m");
    assert_eq!(clip("\x1b[2mabc", 2), "\x1b[2ma…\x1b[0m");
    // Escaped text, as `visible` shows it, is text.
    assert_eq!(clip("\\u{1b}[2m", 4), "\\u{…");
}

#[test]
fn invisible_characters_show_as_escapes_but_emoji_forms_stay() {
    let tagged: String = "ok"
        .chars()
        .chain(
            "run rm"
                .chars()
                .map(|c| char::from_u32(0xe0000 + c as u32).unwrap()),
        )
        .collect();
    assert_eq!(
        visible(&tagged),
        "ok\\u{e0072}\\u{e0075}\\u{e006e}\\u{e0020}\\u{e0072}\\u{e006d}"
    );
    assert_eq!(
        visible("soft\u{ad}hy a\u{2028}b\u{2029}c \u{206a}\u{3164}\u{1d173}\u{e0101}"),
        "soft\\u{ad}hy a\\u{2028}b\\u{2029}c \\u{206a}\\u{3164}\\u{1d173}\\u{e0101}"
    );
    assert_eq!(visible("⚠\u{fe0f} 再\u{e01ef}"), "⚠\u{fe0f} 再\\u{e01ef}");
    assert_eq!(
        printable("\x1b[31mx\u{202e}\u{e0041}\x1b[0m\ty"),
        "x\\u{202e}\\u{e0041}    y"
    );
}

#[test]
fn streamed_text_wraps_between_words() {
    let wrapped = |width, pieces: &[&str]| {
        let mut wrap = Wrap::new(width);
        let mut out: String = pieces.iter().map(|piece| wrap.push(piece)).collect();
        out += &wrap.finish();
        out
    };
    assert_eq!(
        wrapped(11, &["hel", "lo wo", "rld foo"]),
        "hello world\nfoo"
    );
    assert_eq!(wrapped(11, &["hello   ", "  world"]), "hello\nworld");
    assert_eq!(
        wrapped(20, &["- a\n    indented  \nend"]),
        "- a\n    indented\nend"
    );
    let long = format!("a {} b", "x".repeat(25));
    let broken = format!("a\n{0}\n{0}\n{1} b", "x".repeat(10), "x".repeat(5));
    assert_eq!(wrapped(10, &[&long]), broken);
    assert_eq!(
        wrapped(10, &[&format!("{} b", "x".repeat(11))]),
        "xxxxxxxxxx\nx b"
    );
    assert_eq!(wrapped(6, &["日本語 です"]), "日本語\nです");
    assert_eq!(
        wrapped(12, &["- one two three\n12. four five six\n  seven eight"]),
        "- one two\n  three\n12. four\n    five six\n  seven\n  eight"
    );
    assert_eq!(wrapped(12, &["-flag one two"]), "-flag one\ntwo");
    // A task's box is part of its item's marker.
    assert_eq!(
        wrapped(
            14,
            &["\x1b[36m- [ ]\x1b[0m one two three\n- [x] three four"]
        ),
        "\x1b[36m- [ ]\x1b[0m one two\n      three\n- [x] three\n      four"
    );
    assert_eq!(wrapped(10, &["- [ ] a b c"]), "- [ ] a b\n  c");
    assert_eq!(wrapped(12, &["- [  ] a b cd"]), "- [  ] a b\n  cd");
    // A style before the marker takes no columns.
    assert_eq!(
        wrapped(12, &["\x1b[2m- one two three"]),
        "\x1b[2m- one two\n  three"
    );
    assert_eq!(
        wrapped(20, &["● bash cargo fmt --check && cargo clippy"]),
        "● bash cargo fmt\n  --check && cargo\n  clippy"
    );
    let script = "python3 - <<'EOF'\nif x:\n    y()\r\nEOF\n";
    assert_eq!(
        call_line("bash", script, "", true, 0, false),
        "● bash(python3 - <<'EOF'\n  if x:\n      y()\\r\n  EOF)"
    );
    assert_eq!(
        call_line("bash", script, "", true, 16, false),
        "● bash(python3 -\n  <<'EOF'\n  if x:\n      y()\\r\n  EOF)"
    );
    assert_eq!(call_line("read", "", "", false, 16, false), "● read");
    assert_eq!(
        call_line("[skill]", "tidy", " (Ctrl+O to expand)", false, 0, false),
        "● [skill](tidy) (Ctrl+O to expand)"
    );
    assert_eq!(
        call_line(
            "subagent",
            "explore\nFind the callers.",
            "",
            false,
            0,
            false
        ),
        "● subagent(explore)\n  Find the callers."
    );
    // Marked, the copy leaves out the columns that put later lines under the first.
    assert_eq!(
        call_line(
            "bash",
            "echo one two\n  echo three four",
            "",
            true,
            14,
            true
        ),
        format!(
            "● bash(echo\n  {JOINED}{SPACE}one two\n  {FROM}  echo three\n  {FROM}  {JOINED}{SPACE}four)"
        )
    );
    // Lines wrapped from a quote start with its borders, styled as on its first line.
    let border = "\x1b[34m│\x1b[0m\x1b[3m";
    assert_eq!(
        wrapped(
            12,
            &[&format!("{border} {border} one two three\nfour five six")]
        ),
        format!("{border} {border} one two\n{border} {border} three\nfour five\nsix")
    );
    assert_eq!(
        wrapped(12, &["│ - one two three"]),
        "│ - one two\n│   three"
    );
    assert_eq!(wrapped(4, &["│ ab cd"]), "│ ab\n│ cd");
    assert_eq!(wrapped(0, &["no  wrap \n"]), "no  wrap \n");
    assert_eq!(
        wrapped(11, &["\x1b[1mhel", "lo\x1b[0m world \x1b[36mfoo"]),
        "\x1b[1mhello\x1b[0m world\n\x1b[36mfoo"
    );
}
