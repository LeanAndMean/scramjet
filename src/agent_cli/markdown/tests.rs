use super::*;

fn render(pieces: &[&str]) -> String {
    render_in(80, pieces)
}

fn render_in(width: usize, pieces: &[&str]) -> String {
    let mut markdown = Markdown::new(true, "", width);
    let mut out: String = pieces.iter().map(|piece| markdown.push(piece)).collect();
    out += &markdown.finish();
    out.replace(HANG, "")
}

/// The text rendered as a streamed reply's deltas are (`Terminal::stream`): newlines at
/// the end of a delta wait for more text, its line ended meanwhile.
fn streamed(width: usize, pieces: &[&str]) -> String {
    let mut markdown = Markdown::new(true, "", width);
    let (mut out, mut held) = (String::new(), 0);
    for piece in pieces {
        let body = piece.trim_end_matches('\n');
        if !body.is_empty() {
            out += &markdown.push(&("\n".repeat(std::mem::take(&mut held)) + body));
        }
        held += piece.len() - body.len();
        if held > 0 {
            out += &markdown.end_line();
        }
    }
    (out + &markdown.finish()).replace(HANG, "")
}

/// The text rendered however it arrives: whole, and in three pieces split anywhere, pushed
/// as they are and as a stream's deltas.
fn rendered_alike(width: usize, text: &str) -> String {
    let whole = render_in(width, &[text]);
    let chars: Vec<char> = text.chars().collect();
    for a in 0..chars.len() {
        for b in a..chars.len() {
            let pieces: Vec<String> = [&chars[..a], &chars[a..b], &chars[b..]]
                .map(|part| part.iter().collect())
                .into();
            let pieces: Vec<&str> = pieces.iter().map(String::as_str).collect();
            assert_eq!(render_in(width, &pieces), whole, "split at {a} and {b}");
            if !text.ends_with('\n') {
                assert_eq!(
                    streamed(width, &pieces),
                    whole,
                    "streamed, split at {a}, {b}"
                );
            }
        }
    }
    whole
}

#[test]
fn spans_render_the_same_however_the_text_arrives() {
    let text = "Use **bold `x` text** and `a ** b` here.\n## Plan `p`\n- **Note:** done";
    assert_eq!(
        rendered_alike(80, text),
        "Use \x1b[1mbold \x1b[36mx\x1b[0m\x1b[1m text\x1b[0m and \x1b[36ma ** b\x1b[0m here.\n\n\
\x1b[1;33mPlan \x1b[36mp\x1b[0m\x1b[1;33m\x1b[0m\n\n\
\x1b[36m-\x1b[0m \x1b[1mNote:\x1b[0m done"
    );
    let text = "*it **b** \\* x* and ~~gone~~, x**y** [a *b*](u \"t\") <http://h/_x_>.";
    assert_eq!(
        rendered_alike(80, text),
        "\x1b[3mit \x1b[1mb\x1b[0m\x1b[3m * x\x1b[0m and \x1b[9mgone\x1b[0m, x**y** \
\x1b[4;34ma \x1b[3mb\x1b[0m\x1b[4;34m\x1b[0m\x1b[2m (u)\x1b[0m \x1b[4;34mhttp://h/_x_\x1b[0m."
    );
}

#[test]
fn spans_go_on_in_the_paragraphs_next_lines_as_in_scramjet() {
    assert_eq!(
        rendered_alike(80, "Run `cargo\ntest` now."),
        "Run \x1b[36mcargo test\x1b[0m now."
    );
    assert_eq!(
        rendered_alike(80, "A **very\nbold** b."),
        "A \x1b[1mvery\x1b[0m\n\x1b[0m\x1b[1mbold\x1b[0m b."
    );
    assert_eq!(
        rendered_alike(80, "- *a\n  b* c"),
        "\x1b[36m-\x1b[0m \x1b[3ma\x1b[0m\n  \x1b[0m\x1b[3mb\x1b[0m c"
    );
    assert_eq!(
        render(&["> ~~a\n> b~~"]),
        "\x1b[0m\x1b[34m│\x1b[0m\x1b[2;3m \x1b[9ma\x1b[0m\n\x1b[0m\x1b[34m│\x1b[0m\x1b[2;3m \
\x1b[0m\x1b[2;3m\x1b[9mb\x1b[0m\x1b[2;3m\x1b[0m"
    );
    // Spans the paragraph's end, a blank line, another block or a heading leaves unclosed.
    for (text, shown) in [
        ("a **b\nc", "a **b\nc"),
        ("a **b\n\nc**", "a **b\n\nc**"),
        ("a `b\n- c`", "a `b\n- c`"),
        ("## a *b\nc*", "a *b\n\nc*"),
    ] {
        assert_eq!(super::super::text::plain(&rendered_alike(80, text)), shown);
    }
}

#[test]
fn unclosed_markers_stay_as_typed() {
    for text in [
        "f(**kwargs) and 2**10 and a ` tick",
        "** spaced** and **not bold ** and * star *",
        "x**y** and snake_case_name and 3*4*5 and ****four****",
        "#hashtag and ####### seven and [not a link] (x) and [open",
        "a ~one~ and ~~~three~~~ and <notalink> and C:\\Users\\me and ![x]",
        "--- after text, 1.5 and 2) x",
    ] {
        assert_eq!(render(&[text, "\nnext"]), format!("{text}\nnext"));
    }
    assert_eq!(render(&["`a``b`"]), "\x1b[36ma``b\x1b[0m");
}

#[test]
fn text_after_an_open_span_waits_for_it_to_close() {
    let mut markdown = Markdown::new(true, "", 0);
    assert_eq!(markdown.push("see **this"), "see ");
    assert_eq!(markdown.push(" part** now"), "\x1b[1mthis part\x1b[0m now");
    assert_eq!(markdown.push(" `open"), " ");
    // An open span at a paragraph line's end waits for the next line, which may close it.
    assert_eq!(markdown.end_line(), "");
    assert_eq!(markdown.push("\n# T"), "`open\n\n\x1b[1;4;33mT");
    // Whether a marker opens depends on the text before it, already shown.
    assert_eq!(markdown.push("\nx**"), "\x1b[0m\n\nx");
    assert_eq!(markdown.push("y** z"), "**y** z");
}

#[test]
fn code_blocks_show_their_lines_unstyled_inside() {
    // As Scramjet's: lines two columns in from their fence, which is shown as ```; lines lose
    // as many spaces as the fence has before it.
    let text =
        "Run:\n  ```\n  echo **x** `y`\n\n# not a heading\n     deep\n  ```\n### Three\nafter";
    assert_eq!(
        rendered_alike(80, text),
        "Run:\n\n  \x1b[2m```\x1b[0m\n    \x1b[32mecho **x** `y`\x1b[0m\n\n    \
\x1b[32m# not a heading\x1b[0m\n    \x1b[32m   deep\x1b[0m\n  \x1b[2m```\x1b[0m\n\n\
\x1b[1;33m### Three\x1b[0m\n\nafter"
    );
    assert_eq!(
        render(&["~~~~  nonsense\n```\nstill code\n~~~~\n**b**"]),
        "\x1b[2m```nonsense\x1b[0m\n  \x1b[32m```\x1b[0m\n  \x1b[32mstill code\x1b[0m\n\
\x1b[2m```\x1b[0m\n\n\x1b[1mb\x1b[0m"
    );
    assert_eq!(
        render(&["```\n| a |\n|---|\n> q\n```"]),
        "\x1b[2m```\x1b[0m\n  \x1b[32m| a |\x1b[0m\n  \x1b[32m|---|\x1b[0m\n  \
\x1b[32m> q\x1b[0m\n\x1b[2m```\x1b[0m"
    );
}

#[test]
fn a_code_block_left_open_is_closed_at_the_end() {
    let closed = "\x1b[2m```\x1b[0m";
    assert_eq!(
        rendered_alike(80, "```\nx"),
        format!("{closed}\n  \x1b[32mx\x1b[0m\n{closed}")
    );
    assert_eq!(
        render(&["```\nx\n"]),
        format!("{closed}\n  \x1b[32mx\x1b[0m\n{closed}")
    );
    assert_eq!(render(&["  ```"]), format!("  {closed}\n  {closed}"));
    // Ended while its newline waits, as a streamed reply's line does.
    let mut markdown = Markdown::new(true, "", 0);
    markdown.push("```\nx");
    markdown.end_line();
    assert_eq!(markdown.finish(), format!("\n{closed}"));
}

#[test]
fn marked_code_lines_start_their_copy_after_the_indent() {
    let mut markdown = Markdown::new(true, "", 0).marking(true);
    // The text's own marks are not taken as the renderer's.
    let text = format!("a{FROM}b{JOINED}{SPACE}{RULE}\n```\n  x\n\n```");
    assert_eq!(
        markdown.push(&text) + &markdown.finish(),
        format!("ab\n\n\x1b[2m```\x1b[0m\n  {FROM}\x1b[32m  x\x1b[0m\n\n\x1b[2m```\x1b[0m")
    );
    // Lines wrapped from one go under its text, and a copy joins them.
    let mut wrap = Wrap::new(12).marking(true).keeping_gutters();
    let rows = wrap.push(&format!("  {FROM}  a b c d e")) + &wrap.finish();
    assert_eq!(rows, format!("  {FROM}  a b c d\n    {JOINED}{SPACE}e"));
    let lines = selection::lines(&rows);
    assert_eq!(selection::text(&lines, 0, 99), "  a b c d e");
    // Other wraps drop them.
    let mut wrap = Wrap::new(8).marking(true);
    assert_eq!(wrap.push(&format!("  {FROM}a")) + &wrap.finish(), "  a");
}

#[test]
fn code_blocks_that_name_their_language_are_highlighted_line_by_line() {
    use crate::agent_cli::style::{SYNTAX_COMMENT, SYNTAX_KEYWORD, SYNTAX_STRING};
    let text =
        "```python title\ns = \"\"\"a\n\nb\"\"\" # c\n```\n`x` ~~~ *y*\n~~~nonsense\nif\n~~~";
    assert_eq!(
        rendered_alike(80, text),
        format!(
            "\x1b[2m```python title\x1b[0m\n  s = {SYNTAX_STRING}\"\"\"a{RESET}\n\n  \
{SYNTAX_STRING}b\"\"\"{RESET} {SYNTAX_COMMENT}# c{RESET}\n\
\x1b[2m```\x1b[0m\n\n{CODE}x{RESET} ~~~ {EMPHASIS}y{RESET}\n\n\x1b[2m```nonsense\x1b[0m\n  \
{CODE_BLOCK}if{RESET}\n\x1b[2m```\x1b[0m"
        )
    );
    // A line shows once it ends, in the block's style.
    let mut markdown = Markdown::new(true, "\x1b[2m", 0);
    assert_eq!(
        markdown.push("```rs\nlet"),
        "\x1b[2m```rs\x1b[0m\x1b[2m\n  "
    );
    assert_eq!(markdown.reopen(), "\x1b[2m");
    assert_eq!(
        markdown.push(" x\n"),
        format!("{SYNTAX_KEYWORD}let{RESET}\x1b[2m x\n")
    );
}

#[test]
fn indented_code_shows_between_fences_unless_it_goes_on_with_text() {
    let (fence, code) = ("\x1b[2m```\x1b[0m", "\x1b[32m");
    assert_eq!(
        rendered_alike(80, "Run:\n\n    let x;\n\n\n      **y**\n\nafter"),
        format!(
            "Run:\n\n{fence}\n  {code}let x;\x1b[0m\n\n\n  {code}  **y**\x1b[0m\n{fence}\n\nafter"
        )
    );
    assert_eq!(
        rendered_alike(80, "# T\n    c\nnext"),
        format!("\x1b[1;4;33mT\x1b[0m\n\n{fence}\n  {code}c\x1b[0m\n{fence}\n\nnext")
    );
    // In a list, four columns past its item's text; text after it keeps its own two. As
    // marked's, the code takes the blank lines after it while its item or list goes on.
    let bullet = "\x1b[36m-\x1b[0m";
    assert_eq!(
        rendered_alike(80, "- a\n\n        c\n\n    text"),
        format!("{bullet} a\n\n  {fence}\n    {code}  c\x1b[0m\n  {fence}\n    text")
    );
    let block = format!("\n\n  {fence}\n    {code}c\x1b[0m\n  {fence}\n");
    for (text, after) in [
        ("- a\n\n      c\n\n\n  text", "  text".to_owned()),
        ("- a\n\n      c\n\n\n- b", format!("{bullet} b")),
        ("- a\n\n      c\n\n  - b", format!("    {bullet} b")),
        ("- a\n\n      c\n\nAfter.", "\nAfter.".to_owned()),
    ] {
        assert_eq!(
            rendered_alike(80, text),
            format!("{bullet} a{block}{after}"),
            "{text:?}"
        );
    }
    assert_eq!(
        render(&["- a\n  - b\n\n        c\n\n  text"]),
        format!(
            "{bullet} a\n    {bullet} b\n\n      {fence}\n        {code}c\x1b[0m\n      {fence}\n\n  text"
        )
    );
    assert_eq!(render(&["text\n    more"]), "text\n    more");
    assert_eq!(
        render(&["    c\n\n"]),
        format!("{fence}\n  {code}c\x1b[0m\n{fence}\n")
    );
}

#[test]
fn a_backslash_ending_a_line_breaks_it_when_its_text_goes_on() {
    assert_eq!(
        rendered_alike(80, "one\\\ntwo\\\n- a\\\n  b"),
        "one\ntwo\\\n\x1b[36m-\x1b[0m a\n  b"
    );
    let quote = "\x1b[0m\x1b[34m│\x1b[0m\x1b[2;3m ";
    assert_eq!(
        rendered_alike(80, "> q\\\n> r\\\n>\n> s\\"),
        format!(
            "{quote}q\x1b[0m\n{quote}r\x1b[0m\x1b[2;3m\\\x1b[0m\n{quote}\x1b[0m\n{quote}s\x1b[0m\x1b[2;3m\\\x1b[0m"
        )
    );
    assert_eq!(render(&["end\\\n\nnext"]), "end\\\n\nnext");
    assert_eq!(render(&["# H\\\nx"]), "\x1b[1;4;33mH\\\x1b[0m\n\nx");
    assert_eq!(render(&["two\\\\\nx", "\\\\\\\ny"]), "two\\\nx\\\ny");
}

#[test]
fn styles_restore_the_block_style() {
    let mut markdown = Markdown::new(true, "\x1b[2m", 0);
    assert_eq!(
        markdown.push("**Title** `c`\n"),
        "\x1b[1mTitle\x1b[0m\x1b[2m \x1b[36mc\x1b[0m\x1b[2m\n"
    );
    assert_eq!(
        markdown.push("```\nx"),
        "\n\x1b[2m```\x1b[0m\x1b[2m\n  \x1b[32mx"
    );
    assert_eq!(markdown.reopen(), "\x1b[2m\x1b[32m");
    let mut plain = Markdown::new(false, "", 80);
    assert_eq!(plain.push("**a** `b`\n```"), "**a** `b`\n```");
    assert_eq!(plain.finish() + &plain.reopen(), "");
}

#[test]
fn quotes_rules_and_list_bullets_render_as_scramjet_shows_them() {
    let text = "> a *b*\n>> deep\n>\n---\n* one\n  + two\n12. three\n***\n- [x] done";
    let border = "\x1b[0m\x1b[34m│\x1b[0m\x1b[2;3m ";
    let rule = format!("\x1b[2m{}\x1b[0m", "─".repeat(20));
    assert_eq!(
        rendered_alike(20, text),
        format!(
            "{border}a \x1b[3mb\x1b[0m\x1b[2;3m\x1b[0m\n{border}\x1b[0m\n{border}{border}deep\x1b[0m\n\
\n{rule}\n\n\x1b[36m-\x1b[0m one\n    \x1b[36m-\x1b[0m two\n\
\x1b[36m12.\x1b[0m three\n{rule}\n\n\x1b[36m- [x]\x1b[0m done"
        )
    );
    assert!(render(&["___"]).contains(&"─".repeat(80)));
    assert!(render_in(0, &["- - -"]).contains(&"─".repeat(80)));
}

#[test]
fn lists_render_as_scramjet_shows_them() {
    // Each level four columns in, numbered from the first item, a task's box in its marker,
    // an item's other lines under its text, and no blank line between its items.
    let text =
        "1. **a**\n   - b\n     lazy\n1. c\n\n   more c\n\n7. d\n- [ ] e\n  - [X]  f\n\n\nafter";
    let bullet = |marker: &str| format!("\x1b[36m{marker}\x1b[0m ");
    assert_eq!(
        rendered_alike(80, text),
        format!(
            "{}\x1b[1ma\x1b[0m\n    {}b\n      lazy\n{}c\n\n   more c\n{}d\n{}e\n    {}f\n\nafter",
            bullet("1."),
            bullet("-"),
            bullet("2."),
            bullet("3."),
            bullet("- [ ]"),
            bullet("- [x]"),
        )
    );
    // Blocks in an item go under its text, and code lines lose the indent of their fence.
    let text = "- run:\n  ```\n    x\n  ```\n  > q\n  - b\n    ```\n      y\n    ```\n* new";
    let (fence, border) = ("\x1b[2m```\x1b[0m", "\x1b[0m\x1b[34m│\x1b[0m\x1b[2;3m ");
    assert_eq!(
        rendered_alike(80, text),
        format!(
            "{0}run:\n  {fence}\n    \x1b[32m  x\x1b[0m\n  {fence}\n  {border}q\x1b[0m\n    {0}b\n      \
{fence}\n        \x1b[32m  y\x1b[0m\n      {fence}\n{0}new",
            bullet("-")
        )
    );
    // Outside lists, a run of blank lines shows as one, except in a code block.
    assert_eq!(
        rendered_alike(80, "a\n\n  \n\nb\n```\n\n\n```"),
        format!("a\n\nb\n\n{fence}\n\n\n{fence}")
    );
    // The blank line before a later item waits for it.
    let mut markdown = Markdown::new(true, "", 80);
    assert_eq!(markdown.push("- a\n\n"), format!("{}a\n", bullet("-")));
    assert_eq!(markdown.push("- b"), format!("{}b", bullet("-")));
    assert_eq!(markdown.push("\n\n") + &markdown.finish(), "\n\n");
}

#[test]
fn an_items_lines_keep_the_columns_past_its_text_as_in_scramjet() {
    // As marked's: all of them on a lazy line, four fewer from four on, which it takes as
    // indented code going on with the text.
    let text = "- a\n    b\n      c\n- d\n b\n  - e\n         f\n1. g\n       h\n    i\n\n   j";
    let bullet = |marker: &str| format!("\x1b[36m{marker}\x1b[0m ");
    assert_eq!(
        rendered_alike(80, text),
        format!(
            "{0}a\n    b\n  c\n{0}d\n   b\n    {0}e\n       f\n{1}g\n   h\n    i\n\n   j",
            bullet("-"),
            bullet("1."),
        )
    );
}

#[test]
fn a_paragraphs_lines_wrap_back_to_where_it_starts_as_in_scramjet() {
    let text = "para\n    indented line that goes on past the edge\n- item\n      deeper line that \
            goes on past the edge\n  - nested\n       kept line that goes on past the edge\n\n\
            > quote\n>    quoted line that goes on past the edge";
    let shown = |pieces: &[&str]| {
        let mut markdown = Markdown::new(true, "", 30);
        let mut wrap = Wrap::new(30).keeping_gutters();
        let mut out = String::new();
        for piece in pieces {
            out += &wrap.push(&markdown.push(piece));
        }
        out += &wrap.push(&markdown.finish());
        out += &wrap.finish();
        let mut escape = super::super::text::Escape::None;
        out.chars().filter(|&c| !escape.step(c)).collect::<String>()
    };
    let expected = "para\n    indented line that goes on\npast the edge\n- item\n  deeper line that goes on\n  \
            past the edge\n    - nested\n         kept line that goes\n      on past the edge\n\n│ quote\n\
            │    quoted line that goes on\n│ past the edge";
    assert_eq!(shown(&[text]), expected);
    for at in (0..text.len()).filter(|&at| text.is_char_boundary(at)) {
        assert_eq!(
            shown(&[&text[..at], &text[at..]]),
            expected,
            "split at {at}"
        );
    }
    // Text from the model cannot place the mark.
    assert_eq!(
        shown(&[&format!("a\n {HANG}  b c d e f g h i j k l m n o p")]),
        "a\n   b c d e f g h i j k l m n o\np"
    );
}

#[test]
fn blocks_the_text_did_not_separate_show_a_blank_line_between() {
    // As Scramjet's: after anything but a list, unless a paragraph or quote goes on, or a
    // list follows a paragraph; none between the blocks in an item.
    let text = "# T\ntext\n- a\n# U\n```\nx\n```\n---\n> q\nlazy\n# V\n| h |\n|-|\n- b\n  ```\n  y\n  ```\nz\n| not |\nmore";
    let rule = "─".repeat(30);
    assert_eq!(
        plain(&rendered_alike(30, text)),
        format!(
            "T\n\ntext\n- a\nU\n\n```\n  x\n```\n\n{rule}\n\n│ q\n│ lazy\n\nV\n\n┌───┐\n│ h │\n├───┤\n└───┘\n\n- b\n  ```\n    y\n  ```\nz\n| not |\nmore"
        )
    );
    // A line of text goes on in the quotes of the text before it, in their style; a quote's
    // last empty lines are not shown.
    let border = "\x1b[0m\x1b[34m│\x1b[0m\x1b[2;3m ";
    assert_eq!(
        rendered_alike(80, "> > r\n lazy\n>\nnew"),
        format!("{border}{border}r\x1b[0m\n{border}{border} lazy\x1b[0m\n\nnew")
    );
}

#[test]
fn an_item_opening_with_a_quote_shows_its_border_after_the_bullet_as_in_scramjet() {
    // Each checked against Scramjet's renderer: the quote's later and lazy lines under the
    // border, at the item's column.
    let cases = [
        ("- > q", "- │ q"),
        ("- > q\n  > r", "- │ q\n  │ r"),
        ("- > q\nlazy", "- │ q\n  │ lazy"),
        ("- > q\n- next", "- │ q\n- next"),
        ("> - > x\n> y", "│ - │ x\n│   │ y"),
        ("1. > a\n   > b\n2. c", "1. │ a\n   │ b\n2. c"),
        ("- > q\n\n  after", "- │ q\n\n  after"),
        ("- a\n- > q\n  more", "- a\n- │ q\n  │ more"),
        ("- > q\n> r", "- │ q\n  │ r"),
        ("- > q\n\n- b", "- │ q\n- b"),
        ("- >\n  > x", "- │\n  │ x"),
        ("- >\n- b", "-\n- b"),
        ("- [ ] > t", "- [ ] │ t"),
        ("  - > q\n    r", "- │ q\n  │ r"),
        ("- >\n\n- b", "-\n- b"),
        ("- >\n\nb", "-\n\nb"),
        ("- > q\n\nb", "- │ q\n\nb"),
        ("x\n- > q", "x\n- │ q"),
    ];
    for (text, shown) in cases {
        let lines = plain(&rendered_alike(30, text));
        let lines: Vec<&str> = lines.lines().map(str::trim_end).collect();
        assert_eq!(lines.join("\n"), shown, "{text:?}");
    }
}

#[test]
fn a_quote_holds_blocks_of_its_own_as_in_scramjet() {
    // Each checked against Scramjet's renderer: headings, lists, nested quotes, rules, code
    // and tables inside, a blank line between blocks, lazy lines going on in the innermost
    // paragraph or item.
    let cases = [
        ("> # Head\n> text", "│ Head\n│ \n│ text"),
        (
            "> - a\n> - b\n>   more\n> c",
            "│ - a\n│ - b\n│   more\n│   c",
        ),
        ("> > n\n> back\n>\n> out", "│ │ n\n│ │ back\n│ \n│ out"),
        ("> ---\n> x", &format!("│ {}\n│ \n│ x", "─".repeat(28))),
        (
            "> ```\n> code\n> ```\n> after",
            "│ ```\n│   code\n│ ```\n│ \n│ after",
        ),
        ("p\n> 1. a\nlazy\n\n> b", "p\n\n│ 1. a\n│    lazy\n\n│ b"),
        ("- i\n  > q\n  > - x\n- next", "- i\n  │ q\n  │ - x\n- next"),
        (
            "> | a |\n> |---|\n> | 1 |\n>\n\nz",
            "│ ┌───┐\n│ │ a │\n│ ├───┤\n│ │ 1 │\n│ └───┘\n\nz",
        ),
        ("> ```\n> open", "│ ```\n│   open\n│ ```"),
        (
            "> a\n| t |\n|-|\n|1|",
            "│ a\n│ \n│ ┌───┐\n│ │ t │\n│ ├───┤\n│ │ 1 │\n│ └───┘",
        ),
        (">     code\n> x", "│ ```\n│   code\n│ ```\n│ \n│ x"),
    ];
    for (text, shown) in cases {
        assert_eq!(plain(&rendered_alike(30, text)), shown, "{text:?}");
    }
    // Items and the text after a span keep the quote's style.
    let (border, quote) = ("\x1b[0m\x1b[34m│\x1b[0m\x1b[2;3m ", "\x1b[2;3m");
    assert_eq!(
        render(&["> - **a** b"]),
        format!("{border}\x1b[36m-\x1b[0m{quote} \x1b[1ma\x1b[0m{quote} b\x1b[0m")
    );
}

#[test]
fn a_quoted_table_ends_at_a_line_without_its_border_as_in_scramjet() {
    // Each checked against Scramjet's renderer: the table shows whatever line ends the
    // quote, and a lazy line goes on in the quote as a block of its own, never a row.
    let table = "│ ┌───┐\n│ │ t │\n│ ├───┤\n│ │ 1 │\n│ └───┘";
    let cases = [
        ("> | t |\n> |-|\n> | 1 |\n\nafter", format!("{table}\n\nafter")),
        ("> | t |\n> |-|\n> | 1 |\n- item", format!("{table}\n\n- item")),
        ("> | t |\n> |-|\n> | 1 |\n# H", format!("{table}\n\nH")),
        (
            "> | t |\n> |-|\n> | 1 |\n```\nc\n```",
            format!("{table}\n\n```\n  c\n```"),
        ),
        ("> | t |\n> |-|\n> | 1 |\nlazy\nmore", format!("{table}\n│\n│ lazy\n│ more")),
        ("> x\n> | t |\n> |-|\n> | 1 |\nlazy", format!("│ x\n│\n{table}\n│\n│ lazy")),
        ("> | t |\n> |-|\n> | 1 |\n| 2 |\n| 3 |", format!("{table}\n│\n│ | 2 |\n│ | 3 |")),
        (
            "> | t |\n> |-|\n> | 1 |\n| 2 |\n> |-|",
            format!("{table}\n│\n│ ┌───┐\n│ │ 2 │\n│ ├───┤\n│ └───┘"),
        ),
        (
            "> | t |\n> |-|\n> | 1 |\n> lazy\nmore",
            "│ ┌──────┐\n│ │ t    │\n│ ├──────┤\n│ │ 1    │\n│ ├──────┤\n│ │ lazy │\n│ └──────┘\n│\n│ more".into(),
        ),
        ("> > | t |\n> > |-|\nmore", "│ │ ┌───┐\n│ │ │ t │\n│ │ ├───┤\n│ │ └───┘\n│ │\n│ │ more".into()),
        ("- > | t |\n  > |-|\nlazy", "- │ ┌───┐\n  │ │ t │\n  │ ├───┤\n  │ └───┘\n  │\n  │ lazy".into()),
        // A delimiter without its `>` makes no table of a header with one.
        ("> | t |\n|-|\n|1|", "│ | t |\n│ |-|\n│ |1|".into()),
        ("> > | t |\n> |-|", "│ │ | t |\n│ │ |-|".into()),
        ("> | t |\n| u |", "│ | t |\n│ | u |".into()),
        ("> a\n| t |\n> |-|", "│ a\n│\n│ ┌───┐\n│ │ t │\n│ ├───┤\n│ └───┘".into()),
        // A table goes on in lazy lines while all its lines came so.
        (
            "> a\n| t |\n> |-|\n|1|",
            "│ a\n│\n│ ┌───┐\n│ │ t │\n│ ├───┤\n│ └───┘\n│\n│ |1|".into(),
        ),
        (
            "> a\n| t |\n|-|\n> |1|\n|2|",
            "│ a\n│\n│ ┌───┐\n│ │ t │\n│ ├───┤\n│ │ 1 │\n│ └───┘\n│\n│ |2|".into(),
        ),
    ];
    for (text, shown) in cases {
        let lines = plain(&rendered_alike(30, text));
        let lines: Vec<&str> = lines.lines().map(str::trim_end).collect();
        assert_eq!(lines.join("\n"), shown, "{text:?}");
    }
    // The quote's style holds across a cell's own and ends with each line, not after it.
    let (border, quote) = ("\x1b[0m\x1b[34m│\x1b[0m\x1b[2;3m ", "\x1b[2;3m");
    let shown = render(&["> | t |\n> |-|\n\nafter"]);
    let header = format!("{border}│ \x1b[1mt\x1b[0m{quote} │\x1b[0m\n");
    assert!(shown.contains(&header), "{shown:?}");
    assert!(shown.ends_with("└───┘\x1b[0m\n\nafter"), "{shown:?}");
}

#[test]
fn a_quotes_lazy_lines_keep_their_columns_and_after_a_table_open_code_as_in_scramjet() {
    // Each checked against Scramjet's renderer: a lazy line keeps its columns past its
    // item's text; indented by four after a table, it opens code in the quote, which the
    // lazy lines after it go on in; after a paragraph it goes on in it without those four.
    let cases = [
        (
            "> | t |\n> |-|\n> | 1 |\n    code",
            "│ ┌───┐\n│ │ t │\n│ ├───┤\n│ │ 1 │\n│ └───┘\n│\n│ ```\n│   code\n│ ```",
        ),
        (
            "> | t |\n> |-|\n> | 1 |\n    code\n    more\nafter",
            "│ ┌───┐\n│ │ t │\n│ ├───┤\n│ │ 1 │\n│ └───┘\n│\n│ ```\n│   code\n│   more\n│ ```\n│\n│ after",
        ),
        (
            "> | t |\n> |-|\n> | 1 |\n      deep\n    x\n\n    y",
            "│ ┌───┐\n│ │ t │\n│ ├───┤\n│ │ 1 │\n│ └───┘\n│\n│ ```\n│     deep\n│   x\n│ ```\n\n```\n  y\n```",
        ),
        (
            "> | t |\n> |-|\n> | 1 |\n    code\n> back",
            "│ ┌───┐\n│ │ t │\n│ ├───┤\n│ │ 1 │\n│ └───┘\n│\n│ ```\n│   code\n│ ```\n│\n│ back",
        ),
        (
            "> | t |\n> |-|\n> | 1 |\n    code\n- item",
            "│ ┌───┐\n│ │ t │\n│ ├───┤\n│ │ 1 │\n│ └───┘\n│\n│ ```\n│   code\n│ ```\n\n- item",
        ),
        (
            "> | t |\n> |-|\n    code\n  x",
            "│ ┌───┐\n│ │ t │\n│ ├───┤\n│ └───┘\n│\n│ ```\n│   code\n│ ```\n│\n│   x",
        ),
        (
            "> | t |\n> |-|\n    code\n>     more2\nlazy3",
            "│ ┌───┐\n│ │ t │\n│ ├───┤\n│ └───┘\n│\n│ ```\n│   code\n│   more2\n│ ```\n\nlazy3",
        ),
        (
            "> > | t |\n> > |-|\n    code",
            "│ │ ┌───┐\n│ │ │ t │\n│ │ ├───┤\n│ │ └───┘\n│ │\n│ │ ```\n│ │   code\n│ │ ```",
        ),
        (
            "- > | t |\n  > |-|\n    code",
            "- │ ┌───┐\n  │ │ t │\n  │ ├───┤\n  │ └───┘\n  │\n  │   code",
        ),
        (
            "- > | t |\n  > |-|\n      code",
            "- │ ┌───┐\n  │ │ t │\n  │ ├───┤\n  │ └───┘\n  │\n  │ ```\n  │   code\n  │ ```",
        ),
        ("> | t |\n    code", "│ | t |\n│ code"),
        (
            "> | t |\n> |-|\n> | 1 |\nlazy\n    code",
            "│ ┌───┐\n│ │ t │\n│ ├───┤\n│ │ 1 │\n│ └───┘\n│\n│ lazy\n│     code",
        ),
        (
            "> | t |\n> |-|\n> | 1 |\nlazy\n  two",
            "│ ┌───┐\n│ │ t │\n│ ├───┤\n│ │ 1 │\n│ └───┘\n│\n│ lazy\n│   two",
        ),
        ("> text\n    code", "│ text\n│ code"),
        ("> text\n  two", "│ text\n│   two"),
        ("> text\nlazy\n    code", "│ text\n│ lazy\n│     code"),
        ("> text\n    a\n    b\n  c", "│ text\n│ a\n│ b\n│   c"),
        ("> > t\n    code", "│ │ t\n│ │ code"),
        ("> > r\n  lazy", "│ │ r\n│ │   lazy"),
        ("- > q\n   lazy", "- │ q\n  │  lazy"),
        ("> ```\n> c\n- item", "│ ```\n│   c\n│ ```\n\n- item"),
        ("> ```\n> c\n\nafter", "│ ```\n│   c\n│ ```\n\nafter"),
        ("> # H\n    code", "│ H\n│\n│ ```\n│   code\n│ ```"),
        ("> - a\n    b", "│ - a\n│     b"),
        ("> # H\nlazy", "│ H\n│\n│ lazy"),
        ("> ---\nlazy", "│ ────────────────────────────\n│\n│ lazy"),
        ("> ```\n> c\n> ```\nlazy", "│ ```\n│   c\n│ ```\n\nlazy"),
        (
            "> # H\n    code\nmore",
            "│ H\n│\n│ ```\n│   code\n│ ```\n│\n│ more",
        ),
        (
            "> ---\n    code",
            "│ ────────────────────────────\n│\n│ ```\n│   code\n│ ```",
        ),
        ("> # H\n\nlazy", "│ H\n\nlazy"),
        ("> > # H\nlazy", "│ │ H\n│ │\n│ │ lazy"),
        (
            "> | t |\n> |-|\n    code\nplain\nmore",
            "│ ┌───┐\n│ │ t │\n│ ├───┤\n│ └───┘\n│\n│ ```\n│   code\n│ ```\n│\n│ plain\n│ more",
        ),
        (
            "> text\n    a\nplain\n    b",
            "│ text\n│ a\n│ plain\n│     b",
        ),
        ("> x\n      a\n    b", "│ x\n│   a\n│ b"),
    ];
    for (text, shown) in cases {
        let lines = plain(&rendered_alike(30, text));
        let lines: Vec<&str> = lines.lines().map(str::trim_end).collect();
        assert_eq!(lines.join("\n"), shown, "{text:?}");
    }
}

#[test]
fn tables_are_drawn_once_complete_with_their_columns_fitted() {
    let text = "Before\n| Name | Note |\n|:--|--:|\n| **a** | x |\n| b \\| c | `y` |\n\nafter";
    assert_eq!(
        rendered_alike(40, text),
        "Before\n\n\
┌───────┬──────┐\n\
│ \x1b[1mName\x1b[0m  │ \x1b[1mNote\x1b[0m │\n\
├───────┼──────┤\n\
│ \x1b[1ma\x1b[0m     │ x    │\n\
├───────┼──────┤\n\
│ b | c │ \x1b[36my\x1b[0m    │\n\
└───────┴──────┘\n\nafter"
    );
    // Cells wrap when the table is too wide, between words, longest words first.
    let wide = "| key | what it means |\n|---|---|\n| a | one two three four |";
    let lines = render_in(20, &[wide]);
    assert_eq!(
        lines,
        "┌─────┬────────────┐\n\
│ \x1b[1mkey\x1b[0m │ \x1b[1mwhat it\x1b[0m    │\n\
│     │ \x1b[1mmeans\x1b[0m      │\n\
├─────┼────────────┤\n\
│ a   │ one two    │\n\
│     │ three four │\n\
└─────┴────────────┘"
    );
    assert!(lines.lines().all(|line| columns(line) <= 20));
    // Too narrow for its columns: as written.
    assert_eq!(render_in(8, &["|a|b|\n|-|-|"]), "|a|b|\n|-|-|");
}

#[test]
fn a_line_that_does_not_start_a_table_is_text() {
    assert_eq!(
        render(&["| a **b** |\nnext"]),
        "| a \x1b[1mb\x1b[0m |\nnext"
    );
    assert_eq!(
        render(&["| a |\n| b | c |\n|--|--|"]),
        "| a |\n\n┌───┬───┐\n│ \x1b[1mb\x1b[0m │ \x1b[1mc\x1b[0m │\n├───┼───┤\n└───┴───┘"
    );
    // Shown as the line ends, while the reply streams.
    let mut markdown = Markdown::new(true, "", 0);
    assert_eq!(markdown.push("| a |\n|-|\n| 1 |"), "");
    assert_eq!(markdown.end_line(), "");
    assert_eq!(markdown.push("\n"), "");
    assert_eq!(markdown.push("text"), "");
    assert_eq!(
        markdown.push("\n\nafter"),
        "┌──────┐\n│ \x1b[1ma\x1b[0m    │\n├──────┤\n│ 1    │\n├──────┤\n│ text │\n└──────┘\n\nafter"
    );
}

#[test]
fn a_table_goes_on_in_lines_that_start_no_other_block() {
    let text = "| a | b |\n|---|---|\n1 | 2\n   x\n-|y|z\n#h";
    assert_eq!(
        rendered_alike(40, text),
        "┌────┬───┐\n│ \x1b[1ma\x1b[0m  │ \x1b[1mb\x1b[0m │\n├────┼───┤\n│ 1  │ 2 │\n\
├────┼───┤\n│ x  │   │\n├────┼───┤\n│ -  │ y │\n├────┼───┤\n│ #h │   │\n└────┴───┘"
    );
    let table = "┌───┐\n│ \x1b[1ma\x1b[0m │\n├───┤\n│ 1 │\n└───┘\n\n";
    for (after, shown) in [
        ("- i", "\x1b[36m-\x1b[0m i"),
        ("1. i", "\x1b[36m1.\x1b[0m i"),
        ("---", &format!("\x1b[2m{}\x1b[0m", "─".repeat(40))),
        (
            "    c",
            "\x1b[2m```\x1b[0m\n  \x1b[32mc\x1b[0m\n\x1b[2m```\x1b[0m",
        ),
    ] {
        let text = format!("|a|\n|-|\n|1|\n{after}");
        assert_eq!(
            render_in(40, &[&text]),
            format!("{table}{shown}"),
            "{after}"
        );
    }
}

#[test]
fn column_widths_share_what_room_there_is() {
    let row = |cells: &[&str]| {
        cells
            .iter()
            .map(|cell| cell.to_string())
            .collect::<Vec<_>>()
    };
    let header = row(&["ab", "cdefgh"]);
    assert_eq!(column_widths(&header, &[], 20), [2, 6]);
    assert_eq!(column_widths(&header, &[row(&["x", "y z"])], 5), [2, 3]);
    let long = "w".repeat(40);
    assert_eq!(column_widths(&row(&[&long, "a"]), &[], 20), [19, 1]);
    assert_eq!(column_widths(&row(&[&long, "a"]), &[], 40), [39, 1]);
}
