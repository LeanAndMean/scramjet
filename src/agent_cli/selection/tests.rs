use super::*;

#[test]
fn a_selection_shows_over_what_a_copy_holds_alone() {
    let card = lines(&format!("│ {FROM}ab{UNTIL}   │\n╰─────╯{RULE}"));
    assert_eq!(card[0].copied(0, usize::MAX), Some((2, 4)));
    assert_eq!(card[0].copied(3, 9), Some((3, 4)));
    assert_eq!(card[1].copied(0, usize::MAX), None);
    assert_eq!(row("plain").copied(1, 3), Some((1, 3)));
}

#[test]
fn presses_fall_on_the_start_of_a_cell() {
    let line = "\x1b[1m界a\x1b[0mb";
    assert_eq!(
        [0, 1, 2, 3, 4, 9].map(|column| snap(line, column)),
        [0, 0, 2, 3, 4, 4]
    );
}

#[test]
fn the_selection_shows_reversed_and_the_styles_come_back_after_it() {
    let line = "plain \x1b[1mbold \x1b[33mcolor\x1b[0m end";
    assert_eq!(
        highlight(line, 3, 13),
        "pla\x1b[0m\x1b[7min bold co\x1b[0m\x1b[1m\x1b[33mlor\x1b[0m end"
    );
    assert_eq!(
        highlight(line, 17, usize::MAX),
        "plain \x1b[1mbold \x1b[33mcolor\x1b[0m \x1b[0m\x1b[7mend\x1b[0m"
    );
    assert_eq!(highlight(line, 0, 0), line);
    assert_eq!(highlight("", 0, usize::MAX), "");
}

#[test]
fn a_double_click_takes_the_run_of_cells_of_its_kind() {
    // Columns: `snake_case` 0-9, `:` 10, ` ` 11, `src` 12-14, `/` 15, `a` 16, `.` 17,
    // `rs` 18-19, two spaces 20-21, `界界` 22-25, ` ` 26, `end` 27-29.
    let line = "\x1b[1msnake_case\x1b[0m: src/a.rs  界界 end";
    let at = |column| word(line, column);
    assert_eq!(at(0), Some((0, 10)));
    assert_eq!(at(9), Some((0, 10)));
    assert_eq!(at(10), Some((10, 11)));
    assert_eq!(at(14), Some((12, 15)));
    assert_eq!(at(15), Some((15, 16)));
    assert_eq!(at(19), Some((18, 20)));
    assert_eq!(at(21), Some((20, 22)));
    assert_eq!(at(23), Some((22, 26)));
    assert_eq!(at(28), Some((27, 30)));
    assert_eq!(at(30), None);
    assert_eq!(width(line), 30);
    assert_eq!(word("", 0), None);
}

#[test]
fn keys_move_a_selections_end_by_a_cell_or_a_word() {
    let line = "\x1b[1mab\x1b[0m 漢字, x";
    // Wide characters take two columns, which a step crosses at once.
    assert_eq!(step(line, 3, true), 5);
    assert_eq!(step(line, 5, false), 3);
    assert_eq!(step(line, 0, false), 0);
    assert_eq!(step(line, 10, true), 10);
    assert_eq!(word_step(line, 0, true), 2);
    assert_eq!(word_step(line, 2, true), 7);
    assert_eq!(word_step(line, 7, true), 8);
    assert_eq!(word_step(line, 10, false), 9);
    assert_eq!(word_step(line, 9, false), 7);
    assert_eq!(word_step(line, 7, false), 3);
    assert_eq!(word_step(line, 0, false), 0);
}

#[test]
fn the_text_copied_is_the_cells_selected_a_line_each() {
    let lines = lines("\x1b[2m> first line  \x1b[0m\n\n  indented 界 wide");
    assert_eq!(text(&lines, 2, 13), "first line\n\n  indented 界");
    assert_eq!(text(&lines[2..], 11, 12), "界");
    assert_eq!(text(&lines[..1], 2, 7), "first");
}

#[test]
fn a_copy_leaves_out_gutters_and_joins_wrapped_lines() {
    // A wrapped paragraph, a word broken at the edge and a hanging indent.
    let reply = lines(&format!(
        "run \x1b[1mcargo\x1b[0m\n{JOINED}{SPACE}test --all\nsrc/a\n{JOINED}b.rs\n- item\n  {JOINED}{SPACE}{SPACE}more"
    ));
    assert_eq!(reply[1].shown, "test --all");
    assert_eq!(
        text(&reply, 0, 99),
        "run cargo test --all\nsrc/ab.rs\n- item  more"
    );
    assert_eq!(text(&reply[..2], 4, 4), "cargo test");
    assert_eq!(text(&reply[..1], 4, 9), "cargo");
    // Gutters are left out, also where the selection starts or ends in one; the last line
    // a copy takes is not joined.
    let output = lines(&format!(
        "  {FROM}first\n  {FROM}  second\n  {FROM}wrapped\n  {JOINED}on"
    ));
    assert_eq!(text(&output, 0, 99), "first\n  second\nwrappedon");
    assert_eq!(text(&output, 3, 1), "irst\n  second\nwrapped");
    // The prompt's rows keep the spaces they end with.
    let prompt = lines(&format!("> {FROM}one two \n  {JOINED}three\n. {FROM}next"));
    assert_eq!(prompt[1].shown, "  three");
    assert_eq!(text(&prompt, 0, 99), "one two three\nnext");
}

#[test]
fn rows_make_a_line_each_and_a_copy_leaves_rules_out() {
    let dock = [
        rows(&["", "status"]),
        vec![Line::rule("\x1b[2m────\x1b[0m")],
        rows(&[format!("> {FROM}one "), format!("  {JOINED}two")]),
    ]
    .concat();
    assert_eq!(dock.len(), 5);
    assert_eq!(dock[2].shown, "\x1b[2m────\x1b[0m");
    assert_eq!(text(&dock, 0, 99), "\nstatus\none two");
    assert_eq!(text(&dock[2..], 0, 99), "one two");
    assert_eq!(text(&dock[1..3], 2, 99), "atus");
}
