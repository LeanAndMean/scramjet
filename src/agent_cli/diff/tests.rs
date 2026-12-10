use super::*;

fn plain(diff: &str, width: usize) -> Vec<String> {
    rows(diff, width, false, false, ROWS, "")
}

#[test]
fn changed_lines_wrap_under_their_text_and_context_is_cut() {
    let diff = " 1 unchanged context that is long\n\
                    -2 - **Sessions:** saved as lines\n\
                    +2 - **Sessions:** saved as JSON lines\n";
    assert_eq!(
        plain(diff, 24),
        [
            " 1 unchanged context th…",
            "-2 - **Sessions:** saved",
            "     as lines",
            "+2 - **Sessions:** saved",
            "     as JSON lines",
        ]
    );
    assert_eq!(
        plain("+12 \n+13     indented code\n", 18),
        ["+12 ", "+13     indented", "        code"]
    );
    // Marked, a copy joins the rows a line wrapped to.
    let marked = rows(diff, 24, false, true, ROWS, "");
    let lines = super::super::selection::lines(&marked.join("\n"));
    assert_eq!(
        super::super::selection::text(&lines, 0, usize::MAX),
        " 1 unchanged context th…\n-2 - **Sessions:** saved as lines\n\
             +2 - **Sessions:** saved as JSON lines"
    );
}

#[test]
fn rows_beyond_the_limit_are_counted_and_a_huge_line_is_cut() {
    let diff: String = (1..=50).map(|n| format!("+{n:>2} line {n}\n")).collect();
    let shown = plain(&diff, 80);
    assert_eq!(shown.len(), ROWS + 1);
    assert_eq!(shown[ROWS - 1], "+40 line 40");
    assert_eq!(shown[ROWS], "… (10 more lines, 50 total)");

    let huge = format!("-1 {}\n+1 x\n", "word ".repeat(400));
    let shown = plain(&huge, 23);
    assert_eq!(shown.len(), ROWS + 1);
    assert_eq!(shown[ROWS - 1], "   …");
    assert_eq!(shown[ROWS], "… (1 more lines, 2 total)");
}

#[test]
fn a_one_line_change_highlights_the_words_that_differ() {
    let (old, new) = highlighted("    let total = a + b;", "    let sum = a + b + c;");
    assert_eq!(old, "    let \x1b[7mtotal\x1b[27m = a + b;");
    assert_eq!(
        new,
        "    let \x1b[7msum\x1b[27m = a + b\x1b[7m + c\x1b[27m;"
    );
    let (old, new) = highlighted("  one two three", "    four five three");
    assert_eq!(old, "  \x1b[7mone two\x1b[27m three");
    assert_eq!(new, "    \x1b[7mfour five\x1b[27m three");

    // A highlight broken across rows continues after the next row's indentation.
    let colored = rows(
        "-1 aaaa bbbb cccc dd\n+1 aaaa xxxx yyyy dd\n",
        16,
        true,
        false,
        ROWS,
        "",
    );
    assert_eq!(
        colored,
        [
            "\x1b[31m-1 aaaa \x1b[7mbbbb\x1b[0m",
            "\x1b[31m   \x1b[7mcccc\x1b[27m dd\x1b[0m",
            "\x1b[32m+1 aaaa \x1b[7mxxxx\x1b[0m",
            "\x1b[32m   \x1b[7myyyy\x1b[27m dd\x1b[0m",
        ]
    );
    // Lines of a larger change are shown without highlights.
    let block = rows("-1 a\n-2 b\n+1 c\n", 20, true, false, ROWS, "");
    assert_eq!(
        block,
        [
            "\x1b[31m-1 a\x1b[0m",
            "\x1b[31m-2 b\x1b[0m",
            "\x1b[32m+1 c\x1b[0m"
        ]
    );
}
