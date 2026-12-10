use super::*;
use crate::agent_cli::keys::tests::keys;

fn edit(text: &str, cursor: usize, input: &[u8]) -> (String, usize) {
    let mut buffer = Buffer {
        text: text.into(),
        cursor,
        anchor: None,
    };
    for key in keys(input) {
        match (&key, super::edit(&key)) {
            (Key::Text(text) | Key::Paste(text), _) => buffer.insert(text),
            (_, Some(edit)) => buffer.apply(edit),
            _ => panic!("{key:?} is no edit"),
        }
    }
    (buffer.text, buffer.cursor)
}

#[test]
fn paste_is_inserted_literally_without_submitting() {
    assert_eq!(
        keys(b"\x1b[200~one\r\ntwo\rthree\x03\x1b[A\tend\x1b[201~\r"),
        [
            Key::Paste("one\ntwo\nthree[A\tend".into()),
            crate::agent_cli::keys::tests::key("enter")
        ]
    );
    assert_eq!(
        edit("ab", 1, b"\x1b[200~x\ny\x1b[201~"),
        ("ax\nyb".into(), 4)
    );
}

#[test]
fn edits_by_grapheme_word_and_line() {
    let family = "👨‍👩‍👧";
    let text = format!("a{family}é");
    assert_eq!(edit(&text, text.len(), b"\x7f\x7f"), ("a".into(), 1));
    assert_eq!(
        edit(&text, 1, b"\x1b[C\x1b[C\x7f"),
        (format!("a{family}"), 1 + family.len())
    );
    assert_eq!(
        edit("cargo test  --all", 17, b"\x17"),
        ("cargo test  ".into(), 12)
    );
    assert_eq!(
        edit("cargo test  --all", 17, b"\x17\x17"),
        ("cargo ".into(), 6)
    );
    assert_eq!(edit("one two", 0, b"\x1bd"), (" two".into(), 0));
    assert_eq!(edit("one\ntwo", 5, b"\x15"), ("one\nwo".into(), 4));
    assert_eq!(edit("one\ntwo", 4, b"\x15"), ("onetwo".into(), 3));
    assert_eq!(edit("one\ntwo", 1, b"\x0b"), ("o\ntwo".into(), 1));
    assert_eq!(
        edit("one\ntwo", 5, b"\x1b[H\x02\x05"),
        ("one\ntwo".into(), 3)
    );
}

#[test]
fn layout_wraps_by_display_width_and_places_the_cursor() {
    let layout = Layout::new("abcdefg\n界界界", 7);
    assert_eq!(layout.rows, ["> abcd", "  efg", "  界界", "  界"]);
    let cursor = layout.at(7);
    assert_eq!((cursor.row, cursor.column), (1, 5));
    let wide = layout.at(8 + 6);
    assert_eq!((wide.row, wide.column), (3, 2));
    let exact = Layout::new("abcd", 7);
    assert_eq!(exact.rows, ["> abcd"]);
    assert_eq!((exact.at(4).row, exact.at(4).column), (0, 6));
    assert_eq!(Layout::new("a\tb", 80).rows, ["> a    b"]);
}

#[test]
fn control_characters_show_escaped_and_the_cursor_counts_them() {
    let layout = Layout::new("a\x1b]52;c;eA==\x07b\r", 80);
    assert_eq!(layout.rows, ["> a\\u{1b}]52;c;eA==\\u{7}b\\r"]);
    let after = layout.at("a\x1b".len());
    assert_eq!((after.row, after.column), (0, 9));
    let end = layout.at("a\x1b]52;c;eA==\x07b\r".len());
    assert_eq!(end.column, layout.rows[0].len());
}

#[test]
#[allow(clippy::single_range_in_vec_init)]
fn misspelled_words_are_underlined_on_every_row_they_reach() {
    let (on, off) = (spelling_style(), style::RESET);
    let marked = |text, width, ranges: &[Range<usize>]| {
        Layout::marked(text, width, false, ranges, None).rows
    };
    assert_eq!(
        marked("teh cat", 80, &[0..3]),
        [format!("> {on}teh{off} cat")]
    );
    // A word moved to the next row takes its underline along; the stops are unchanged.
    assert_eq!(
        marked("hello wrld", 10, &[6..10]),
        ["> hello ".to_owned(), format!("  {on}wrld{off}")]
    );
    assert_eq!(
        Layout::marked("hello wrld", 10, false, &[6..10], None)
            .at(8)
            .column,
        Layout::new("hello wrld", 10).at(8).column
    );
    // One broken across rows is underlined on each, not the gutter between.
    assert_eq!(
        marked("a bcdefghij", 8, &[2..11]),
        [
            "> a ".to_owned(),
            format!("  {on}bcdef{off}"),
            format!("  {on}ghij{off}")
        ]
    );
    assert_eq!(
        marked("ab\ncd", 80, &[3..5]),
        ["> ab".to_owned(), format!("  {on}cd{off}")]
    );
}

#[test]
fn layout_wraps_between_words() {
    let at = |layout: &Layout, offset| {
        let stop = layout.at(offset);
        (stop.row, stop.column)
    };
    let layout = Layout::new("hello world again", 10);
    assert_eq!(layout.rows, ["> hello ", "  world ", "  again"]);
    assert_eq!(at(&layout, 6), (1, 2));
    assert_eq!(at(&layout, 5), (0, 7));
    // A space reaching the last free column hangs there; the next word starts a row.
    let hung = Layout::new("one two three", 10);
    assert_eq!(hung.rows, ["> one two", "  three"]);
    assert_eq!(at(&hung, 7), (0, 9));
    assert_eq!(at(&hung, 8), (1, 2));
    let typed = Layout::new("one two ", 10);
    assert_eq!(typed.rows, ["> one two"]);
    assert_eq!(at(&typed, 8), (0, 9));
    // A word longer than a row starts a new row and breaks at its edge.
    assert_eq!(
        Layout::new("a bcdefghij", 8).rows,
        ["> a ", "  bcdef", "  ghij"]
    );
    // Indentation is not left alone on a row.
    assert_eq!(Layout::new("   abcdef", 8).rows, [">    ab", "  cdef"]);
    assert_eq!(
        Layout::new("ab 界界\nx y", 8).rows,
        ["> ab ", "  界界", "  x y"]
    );
}

#[test]
fn vertical_moves_follow_screen_rows_then_reach_history() {
    let text = "abcdef\nxy";
    let layout = Layout::new(text, 7);
    assert_eq!(layout.vertical(9, true), Some(6));
    assert_eq!(layout.vertical(6, true), Some(2));
    assert_eq!(layout.vertical(2, true), None);
    assert_eq!(layout.vertical(1, false), Some(5));
    assert_eq!(layout.vertical(9, false), None);
}

#[test]
fn row_edges_are_the_screen_rows_in_a_wrapped_line() {
    // "> one two" hangs its space, "  three" then; "abcdefghij" breaks inside the word.
    let text = "one two three\nabcdefghij";
    let layout = Layout::new(text, 10);
    assert_eq!(layout.rows, ["> one two", "  three", "  abcdefg", "  hij"]);
    assert_eq!(layout.row_edge(text, 2, false), 7);
    assert_eq!(layout.row_edge(text, 9, true), 8);
    assert_eq!(layout.row_edge(text, 9, false), 13);
    assert_eq!(layout.row_edge(text, 16, false), 21);
    assert_eq!(layout.row_edge(text, 23, true), 21);
    assert_eq!(layout.row_edge(text, 21, false), 24);
}

/// Types `input` into `draft`, as the terminal sends it.
fn type_in(editor: &mut Editor, draft: &mut Draft, input: &[u8]) {
    for key in keys(input) {
        editor.key(draft, key, false);
    }
}

fn prompt_editor(history: Vec<String>) -> Editor {
    let root = PathBuf::new();
    Editor::new(
        history,
        Arc::default(),
        root,
        Completions::default(),
        Vec::new(),
        false,
    )
}

#[test]
fn a_note_goes_at_the_next_key_and_one_not_an_error_after_a_while() {
    let mut editor = prompt_editor(Vec::new());
    let mut draft = editor.draft(String::new());
    draft.set_note(Note::Info("Copied".into()));
    assert_eq!(draft.note().as_deref(), Some("Copied"));
    // Keys that leave the prompt as it is keep it.
    type_in(&mut editor, &mut draft, b"\x1b[5~");
    assert_eq!(draft.note().as_deref(), Some("Copied"));
    type_in(&mut editor, &mut draft, b"a");
    assert_eq!(draft.note(), None);
    let set = |draft: &mut Draft, note, ago| {
        draft.note = Some((note, Instant::now() - ago));
    };
    set(&mut draft, Note::Info("Copied".into()), NOTE_TIME);
    assert_eq!(draft.note(), None);
    set(
        &mut draft,
        Note::Error("Copy failed".into()),
        NOTE_TIME * 10,
    );
    assert_eq!(draft.note().as_deref(), Some("Copy failed"));
    type_in(&mut editor, &mut draft, b"\x7f");
    assert_eq!(draft.note(), None);
    // The exit's note lasts as long as the second Ctrl-C would exit.
    type_in(&mut editor, &mut draft, b"\x15\x03");
    assert_eq!(
        draft.note().as_deref(),
        Some("Ctrl+C again or Ctrl+D to exit")
    );
    type_in(&mut editor, &mut draft, b"b");
    assert_eq!(draft.note(), None);
}

#[test]
fn undo_takes_back_words_edits_and_cleared_prompts_as_scramjets() {
    let mut editor = prompt_editor(vec!["first".into(), "second".into()]);
    let mut draft = editor.draft(String::new());
    type_in(&mut editor, &mut draft, b"hello big world");
    // A word goes with the space before it.
    type_in(&mut editor, &mut draft, b"\x1f");
    assert_eq!(draft.text(), "hello big");
    type_in(&mut editor, &mut draft, b"\x1f");
    assert_eq!(draft.text(), "hello");
    // Each deletion is undone on its own, the cursor back where it was.
    type_in(&mut editor, &mut draft, b"\x7f\x7f\x1f");
    assert_eq!((draft.text(), draft.buffer.cursor), ("hell", 4));
    // Ctrl-C's clearing too.
    type_in(&mut editor, &mut draft, b"\x03");
    assert_eq!(draft.text(), "");
    type_in(&mut editor, &mut draft, b"\x1f");
    assert_eq!(draft.text(), "hell");
    // Going through history is undone at once.
    type_in(&mut editor, &mut draft, b"\x1b[A\x1b[A");
    assert_eq!(draft.text(), "first");
    type_in(&mut editor, &mut draft, b"\x1f");
    assert_eq!(draft.text(), "hell");
    // Back to the start, where Ctrl+- changes nothing.
    type_in(&mut editor, &mut draft, b"\x1f\x1f\x1f\x1f");
    assert_eq!(draft.text(), "");
    // Text put in for the user, as a fork's prompt, is undone too.
    draft.replace("forked".into());
    type_in(&mut editor, &mut draft, b"\x1f");
    assert_eq!(draft.text(), "");
}

#[test]
fn redo_puts_back_what_undo_took_until_the_next_edit() {
    let mut editor = prompt_editor(Vec::new());
    let mut draft = editor.draft(String::new());
    type_in(&mut editor, &mut draft, b"one two three\x1f\x1f");
    assert_eq!(draft.text(), "one");
    type_in(&mut editor, &mut draft, b"\x1e");
    assert_eq!((draft.text(), draft.buffer.cursor), ("one two", 7));
    // Undo and redo go back and forth over the same steps.
    type_in(&mut editor, &mut draft, b"\x1f\x1e\x1e");
    assert_eq!(draft.text(), "one two three");
    type_in(&mut editor, &mut draft, b"\x1e");
    assert_eq!(draft.text(), "one two three");
    // An edit after an undo ends what redo can bring back.
    type_in(&mut editor, &mut draft, b"\x1f\x1fX\x1e");
    assert_eq!(draft.text(), "oneX");
    type_in(&mut editor, &mut draft, b"\x1f\x1e");
    assert_eq!(draft.text(), "oneX");
    draft.replace("forked".into());
    type_in(&mut editor, &mut draft, b"\x1e");
    assert_eq!(draft.text(), "forked");
    // Ctrl+Z and Ctrl+Y do the same.
    type_in(&mut editor, &mut draft, b"\x1a");
    assert_eq!(draft.text(), "oneX");
    type_in(&mut editor, &mut draft, b"\x19");
    assert_eq!(draft.text(), "forked");
}

#[test]
fn a_draft_comes_back_with_its_undo_steps_capped() {
    let mut editor = prompt_editor(Vec::new());
    let mut draft = editor.draft(String::new());
    assert_eq!(draft.kept(), None);
    type_in(&mut editor, &mut draft, b"one two\x1b[D");
    let revision = draft.revision();
    let kept = serde_json::to_vec(&draft.kept().unwrap()).unwrap();
    let back = serde_json::from_slice(&kept).unwrap();
    let mut back = editor.restored(back).unwrap();
    assert_ne!(back.revision(), revision);
    assert_eq!((back.text(), back.buffer.cursor), ("one two", 6));
    type_in(&mut editor, &mut back, b"\x1f");
    assert_eq!(back.text(), "one");
    // What undo took back is redone after a restart too.
    let kept = serde_json::to_vec(&back.kept().unwrap()).unwrap();
    let mut again = editor
        .restored(serde_json::from_slice(&kept).unwrap())
        .unwrap();
    type_in(&mut editor, &mut again, b"\x1e");
    assert_eq!(again.text(), "one two");
    // An undone empty prompt is kept for its redo, and a draft kept without redo steps
    // (2.327.0's) comes back.
    let mut emptied = editor.draft(String::new());
    type_in(&mut editor, &mut emptied, b"a\x1f");
    assert!(emptied.keeps());
    let older = r#"{"version":1,"text":"a","cursor":1,"undo":[]}"#;
    let older = editor
        .restored(serde_json::from_str(older).unwrap())
        .unwrap();
    assert_eq!(older.text(), "a");
    // A cursor between a character's bytes is no draft's, nor another version's.
    let wrong = r#"{"version":1,"text":"é","cursor":1,"undo":[]}"#;
    assert!(
        editor
            .restored(serde_json::from_str(wrong).unwrap())
            .is_none()
    );
    let later = r#"{"version":2,"text":"","cursor":0,"undo":[]}"#;
    assert!(
        editor
            .restored(serde_json::from_str(later).unwrap())
            .is_none()
    );
    // Typing on past the cap drops the oldest words, by count and by size.
    let mut long = editor.draft(String::new());
    type_in(
        &mut editor,
        &mut long,
        " w".repeat(UNDO_STEPS + 50).as_bytes(),
    );
    assert_eq!(long.undo.len(), UNDO_STEPS);
    assert_eq!(long.undo[0].text.len(), 100);
    let mut big = editor.draft("x".repeat(UNDO_BYTES / 4));
    type_in(&mut editor, &mut big, b" a b c d e");
    assert_eq!(big.undo.len(), 3);
    assert!(big.undo.iter().map(|step| step.text.len()).sum::<usize>() <= UNDO_BYTES);
}

#[test]
fn a_click_finds_its_place_word_and_line_and_the_view_scrolls_only_as_needed() {
    let editor = prompt_editor(Vec::new());
    let draft = editor.draft("let x = a.b(1);\n  second".into());
    // Rows `> let x…` and `  ␣␣second`: before the cell clicked, a row's end past it.
    assert_eq!(draft.offset_at(40, (0, 6)), 4);
    assert_eq!(draft.offset_at(40, (0, 0)), 0);
    assert_eq!(draft.offset_at(40, (0, 39)), 15);
    assert_eq!(draft.offset_at(40, (5, 4)), 18);
    let word = |offset| draft.word_at(offset).map(|range| &draft.text()[range]);
    assert_eq!(word(8), Some("a"));
    assert_eq!(word(9), Some("."));
    assert_eq!(word(13), Some(");"));
    assert_eq!(word(16), Some("  "));
    assert_eq!(word(15), None);
    assert_eq!(&draft.text()[draft.line_at(20)], "  second");
    // Ten rows in three: the view keeps its place while the cursor stays in it.
    assert_eq!(draft.view_top(9, 3, 10), 7);
    assert_eq!(draft.view_top(8, 3, 10), 7);
    assert_eq!(draft.view_top(7, 3, 10), 7);
    assert_eq!(draft.view_top(5, 3, 10), 5);
    assert_eq!(draft.view_top(6, 3, 10), 5);
    assert_eq!(draft.view_top(1, 3, 2), 0);
}

#[test]
fn exiting_right_after_clearing_keeps_the_draft_it_cleared() {
    let mut editor = prompt_editor(Vec::new());
    let mut draft = editor.draft(String::new());
    let press = |editor: &mut Editor, draft: &mut Draft, input: &[u8]| {
        keys(input)
            .into_iter()
            .map(|key| editor.key(draft, key, false))
            .last()
    };
    type_in(&mut editor, &mut draft, b"long prompt");
    assert_eq!(
        press(&mut editor, &mut draft, b"\x03\x03"),
        Some(Action::Edited(true))
    );
    assert_eq!(draft.text(), "");
    assert_eq!(press(&mut editor, &mut draft, b"\x03"), Some(Action::Exit));
    assert_eq!(draft.text(), "long prompt");
    // Ctrl+D likewise, and the clear stays undoable when the user goes on typing.
    type_in(&mut editor, &mut draft, b"\x03");
    assert_eq!(press(&mut editor, &mut draft, b"\x04"), Some(Action::Exit));
    assert_eq!(draft.text(), "long prompt");
    type_in(&mut editor, &mut draft, b"\x03x\x7f");
    assert_eq!(press(&mut editor, &mut draft, b"\x04"), Some(Action::Exit));
    assert_eq!(draft.text(), "");
    type_in(&mut editor, &mut draft, b"\x1f\x1f\x1f");
    assert_eq!(draft.text(), "long prompt");
}

#[test]
fn jumps_to_the_next_or_previous_character_typed() {
    let mut editor = prompt_editor(Vec::new());
    let mut draft = editor.draft("a,b\nc,d".into());
    let cursor = |draft: &Draft| draft.buffer.cursor;
    type_in(&mut editor, &mut draft, b"\x1b[H\x1b[A");
    assert_eq!(cursor(&draft), 0);
    // Past the character at the cursor, and over lines.
    type_in(&mut editor, &mut draft, b"\x1d,");
    assert_eq!(cursor(&draft), 1);
    type_in(&mut editor, &mut draft, b"\x1d,");
    assert_eq!(cursor(&draft), 5);
    // Not found: the cursor stays.
    type_in(&mut editor, &mut draft, b"\x1d,");
    assert_eq!(cursor(&draft), 5);
    type_in(&mut editor, &mut draft, b"\x1b\x1da");
    assert_eq!(cursor(&draft), 0);
    assert_eq!(draft.text(), "a,b\nc,d");
    // The key again cancels, as does a key that types nothing, which then does its own.
    type_in(&mut editor, &mut draft, b"\x1d\x1db");
    assert_eq!(draft.text(), "ba,b\nc,d");
    type_in(&mut editor, &mut draft, b"\x1d\x05");
    assert_eq!(cursor(&draft), 4);
    // A character of several bytes, and not inside another's grapheme.
    let mut draft = editor.draft("e\u{301}x é e".into());
    type_in(&mut editor, &mut draft, b"\x1b[H");
    type_in(&mut editor, &mut draft, "\x1d\u{301}\x1dé".as_bytes());
    assert_eq!(cursor(&draft), "e\u{301}x ".len());
    type_in(&mut editor, &mut draft, b"\x1de");
    assert_eq!(cursor(&draft), "e\u{301}x é ".len());
}

#[test]
fn ctrl_a_selects_all_and_home_goes_to_the_line_start() {
    let mut editor = prompt_editor(Vec::new());
    let mut draft = editor.draft("one\ntwo".into());
    type_in(&mut editor, &mut draft, b"\x01");
    assert_eq!(draft.selected(), Some("one\ntwo"));
    type_in(&mut editor, &mut draft, b"x");
    assert_eq!(draft.text(), "x");
    type_in(&mut editor, &mut draft, b"\x1a\x01\x7f");
    assert_eq!(draft.text(), "");
    let mut draft = editor.draft("one\ntwo".into());
    type_in(&mut editor, &mut draft, b"\x1b[H");
    assert_eq!((draft.selected(), draft.buffer.cursor), (None, 4));
    // An empty prompt has nothing to select.
    let mut draft = editor.draft(String::new());
    type_in(&mut editor, &mut draft, b"\x01");
    assert_eq!(draft.selected(), None);
}

#[test]
fn shift_keys_select_and_typing_or_deleting_replaces_the_selection() {
    let mut editor = prompt_editor(Vec::new());
    let mut draft = editor.draft("one two three".into());
    // Shift+Left twice, then Ctrl+Shift+Left: back over "ee", then to the word's start.
    type_in(&mut editor, &mut draft, b"\x1b[1;2D\x1b[1;2D");
    assert_eq!(draft.selected(), Some("ee"));
    type_in(&mut editor, &mut draft, b"\x1b[1;6D");
    assert_eq!(draft.selected(), Some("three"));
    // Back past the anchor, the selection goes to its other side.
    type_in(&mut editor, &mut draft, b"\x1b[1;2F\x1b[1;2C");
    assert_eq!(draft.selected(), None);
    type_in(&mut editor, &mut draft, b"\x1b[1;2H");
    assert_eq!(draft.selected(), Some("one two three"));
    type_in(&mut editor, &mut draft, b"x");
    assert_eq!(draft.text(), "x");
    assert_eq!(draft.selected(), None);
    // Undo brings the text back.
    type_in(&mut editor, &mut draft, b"\x1f");
    assert_eq!(draft.text(), "one two three");

    let mut draft = editor.draft("one two three".into());
    type_in(&mut editor, &mut draft, b"\x1b[1;5D\x1b[D\x1b[1;6D\x7f");
    assert_eq!(draft.text(), "one  three");
    // A move without Shift drops the selection, Left at its start.
    type_in(&mut editor, &mut draft, b"\x1b[1;2C\x1b[1;2C\x1b[D");
    assert_eq!((draft.selected(), draft.buffer.cursor), (None, 4));
    type_in(&mut editor, &mut draft, b"\x1b[1;2C\x1b[3~");
    assert_eq!(draft.text(), "one three");
    // A paste takes its place too.
    type_in(
        &mut editor,
        &mut draft,
        b"\x1b[1;2C\x1b[1;2F\x1b[200~ree\x1b[201~",
    );
    assert_eq!(draft.text(), "one ree");
    // Shift+Up on the first row selects to the start, Shift+Down on the last to the end.
    let mut draft = editor.draft("first\nsecond".into());
    type_in(&mut editor, &mut draft, b"\x1b[1;2A");
    assert_eq!(draft.selected(), Some("\nsecond"));
    type_in(&mut editor, &mut draft, b"\x1b[1;2A");
    assert_eq!(draft.selected(), Some("first\nsecond"));
    type_in(&mut editor, &mut draft, b"\x1b[1;2B\x1b[1;2B");
    assert_eq!(draft.selected(), None);
    // Escape lets it go and leaves the text.
    type_in(&mut editor, &mut draft, b"\x1b[1;2H\x1b");
    assert_eq!((draft.selected(), draft.text()), (None, "first\nsecond"));
    // Shift+PgUp and Shift+PgDn move it as many rows as the prompt has room for, keeping
    // the column, and past the first or last row to the start or end.
    let mut draft = editor.draft("a1\nb2\nc3\nd4\ne5".into());
    draft.shown(2);
    type_in(&mut editor, &mut draft, b"\x1b[D\x1b[5;2~");
    assert_eq!(draft.selected(), Some("3\nd4\ne"));
    type_in(&mut editor, &mut draft, b"\x1b[5;2~");
    assert_eq!(draft.selected(), Some("1\nb2\nc3\nd4\ne"));
    type_in(&mut editor, &mut draft, b"\x1b[5;2~");
    assert_eq!(draft.selected(), Some("a1\nb2\nc3\nd4\ne"));
    type_in(&mut editor, &mut draft, b"\x1b[6;2~");
    assert_eq!(draft.selected(), Some("c3\nd4\ne"));
    type_in(&mut editor, &mut draft, b"\x1b[6;2~");
    assert_eq!(draft.selected(), Some("e"));
    type_in(&mut editor, &mut draft, b"\x1b[6;2~");
    assert_eq!(draft.selected(), Some("5"));
}

#[test]
fn the_selection_shows_reversed_and_a_misspelled_word_after_it_underlined() {
    let mut draft = prompt_editor(Vec::new()).draft("ab cd".into());
    draft.buffer.anchor = Some(1);
    draft.buffer.cursor = 3;
    let layout = Layout::marked(
        &draft.buffer.text,
        40,
        false,
        std::slice::from_ref(&(3..5)),
        draft.buffer.selection(),
    );
    let (selected, end) = (style::SELECTION.get(), style::RESET);
    let underline = spelling_style();
    assert_eq!(
        layout.rows[0],
        format!("> a{selected}b {end}{underline}cd{end}")
    );
}

#[test]
fn a_selection_across_a_wrap_shows_whole_on_both_rows() {
    let (on, end) = (style::SELECTION.get(), style::RESET);
    let rows = |selected| Layout::marked("aaaa bbbb", 10, false, &[], Some(selected)).rows;
    assert_eq!(
        rows(4..6),
        [format!("> aaaa{on} {end}"), format!("  {on}b{end}bbb")]
    );
    assert_eq!(
        rows(3..9),
        [format!("> aaa{on}a {end}"), format!("  {on}bbbb{end}")]
    );
}

#[test]
fn a_selected_line_break_shows_as_a_selected_cell_left_out_of_a_copy() {
    let selected = Some(1..4);
    let (on, end) = (style::SELECTION.get(), style::RESET);
    let layout = Layout::marked(
        "ab
cd",
        40,
        false,
        &[],
        selected.clone(),
    );
    assert_eq!(
        layout.rows,
        [format!("> a{on}b {end}"), format!("  {on}c{end}d")]
    );
    let layout = Layout::marked(
        "ab
cd",
        40,
        true,
        &[],
        selected,
    );
    assert_eq!(
        layout.rows[0],
        format!("> {FROM}a{on}b{end}{UNTIL}{on} {end}")
    );
}
