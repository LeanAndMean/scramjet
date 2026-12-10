use super::*;

fn chars(text: &str) -> Vec<char> {
    text.chars().collect()
}

#[test]
fn an_alignment_keeps_what_both_share_in_order() {
    let kept = |a: &str, b: &str| {
        let (a, b) = (chars(a), chars(b));
        let pairs = align(&a, &b, 64).unwrap();
        assert!(pairs.iter().all(|&(x, y)| a[x] == b[y]));
        assert!(pairs.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1));
        pairs.iter().map(|&(x, _)| a[x]).collect::<String>()
    };
    assert_eq!(kept("use bold here", "use **bold** here"), "use bold here");
    assert_eq!(kept("• one", "- one"), " one");
    assert_eq!(kept("abcabba", "cbabac").len(), 4);
    assert_eq!(kept("", "x"), "");
    assert_eq!(kept("same", "same"), "same");
    assert_eq!(align(&chars("aaaa"), &chars("bbbb"), 3), None);
}

/// What selecting `selected` (its first occurrence in `shown`) copies of `source`.
fn copy(source: &str, shown: &str, selected: &str) -> Option<String> {
    let from = shown.find(selected).unwrap();
    copied(source, shown, from, from + selected.len())
}

#[test]
fn a_selection_copies_the_markdown_it_shows() {
    let source = "Use **bold `x` text** and `a` [the docs](https://d/e \"t\") here.";
    let shown = "Use bold x text and a the docs (https://d/e) here.";
    // The markers within, and those around what is held whole.
    assert_eq!(
        copy(source, shown, "Use bold x text and").unwrap(),
        "Use **bold `x` text** and"
    );
    assert_eq!(copy(source, shown, "x").unwrap(), "`x`");
    assert_eq!(copy(source, shown, "bold x").unwrap(), "bold `x`");
    assert_eq!(copy(source, shown, "ol").unwrap(), "ol");
    assert_eq!(
        copy(source, shown, "the docs (https://d/e)").unwrap(),
        "[the docs](https://d/e \"t\")"
    );
    assert_eq!(copy(source, shown, "the docs").unwrap(), "the docs");
}

#[test]
fn a_block_selected_whole_comes_with_its_markers() {
    let source = "## Plan\n\n- **one**\n- two\n\n> quoted\n\n```rust\nlet x = 1;\n```\n\nafter";
    let shown = "## Plan\n\n- one\n- two\n\n│ quoted\n\n```rust\n  let x = 1;\n```\n\nafter";
    assert_eq!(copy(source, shown, "one").unwrap(), "**one**");
    assert_eq!(copy(source, shown, "- one").unwrap(), "- **one**");
    // The bullet shows, so a selection after it leaves it out.
    assert_eq!(copy(source, shown, "one\n- two").unwrap(), "**one**\n- two");
    assert_eq!(
        copy(source, shown, "- one\n- two").unwrap(),
        "- **one**\n- two"
    );
    assert_eq!(copy(source, shown, "quoted").unwrap(), "> quoted");
    assert_eq!(copy(source, shown, "let x").unwrap(), "let x");
    assert_eq!(copy(source, shown, "let x = 1;").unwrap(), "let x = 1;");
    assert_eq!(
        copy(source, shown, "```rust\n  let x = 1;\n```").unwrap(),
        "```rust\nlet x = 1;\n```"
    );
    assert_eq!(copy(source, shown, "Plan").unwrap(), "Plan");
    assert_eq!(copy(source, shown, "## Plan").unwrap(), "## Plan");
}

#[test]
fn a_table_copies_its_pipes_and_a_cell_its_text() {
    let source = "| Name | Size |\n|------|------|\n| a.rs | 12 |\n| b.rs | 7 |\n\nend";
    let shown = "┌──────┬──────┐\n│ Name │ Size │\n├──────┼──────┤\n│ a.rs │ 12   │\n\
                     │ b.rs │ 7    │\n└──────┴──────┘\n\nend";
    let from = 0;
    let to = shown.find("\n\nend").unwrap();
    assert_eq!(
        copied(source, shown, from, to).unwrap(),
        "| Name | Size |\n|------|------|\n| a.rs | 12 |\n| b.rs | 7 |"
    );
    assert_eq!(copy(source, shown, "a.rs").unwrap(), "a.rs");
    assert_eq!(copy(source, shown, "a.rs │ 1").unwrap(), "a.rs | 1");
    assert_eq!(copy(source, shown, "a.rs │ 12").unwrap(), "| a.rs | 12 |");
}

#[test]
fn nothing_of_the_source_selected_copies_nothing_of_it() {
    assert_eq!(copied("text", "┌──┐ text", 0, 3), None);
    assert_eq!(copied("ab", "ab", 1, 1), None);
}
