use super::*;

#[test]
fn printed_hotkeys_list_every_action_with_its_keys_in_columns_within_80() {
    let settings = Path::new("/config/scramjet-rs/settings.json");
    let text = style::themed(&printed(Some(settings)), false);
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines[..3], ["Keyboard Shortcuts", "", "Navigation"]);
    // Each section's actions start in one column, after its widest keys.
    let row = |width: usize, key: &str, action: &str| format!("  {key:<width$}  {action}");
    assert_eq!(lines[3], row(30, "Up", "Move cursor up / browse history"));
    for line in [
        row(30, "Home", "Start of line"),
        row(34, "Ctrl+A", "Select all"),
        row(18, "Ctrl+Shift+P", "Cycle to the previous model"),
        row(
            18,
            "Escape Escape",
            "Open /tree on an empty prompt (doubleEscapeAction)",
        ),
        row(30, "Shift+L", "Label the entry"),
        row(
            21,
            "Right click",
            "Paste text into the prompt (with no selection)",
        ),
    ] {
        assert!(lines.contains(&line.as_str()), "{line:?} in {text}");
    }
    let rows: Vec<_> = lines.iter().filter(|line| line.starts_with("  ")).collect();
    let listed: usize = keymap::listing().iter().map(|(_, rows)| rows.len()).sum();
    let wrapped = (rows.iter())
        .filter(|row| !row.trim_start().contains("  "))
        .count();
    assert_eq!(rows.len() - wrapped, listed);
    let at = |start: &str| {
        lines
            .iter()
            .position(|line| line.starts_with(start))
            .unwrap()
    };
    let word = at("  Ctrl+W / Alt+Backspace /");
    assert_eq!(
        lines[word],
        row(36, "Ctrl+W / Alt+Backspace /", "Delete word backwards")
    );
    assert_eq!(lines[word + 1], "  Ctrl+Backspace");
    assert_eq!(
        lines[word + 2],
        row(
            36,
            "Alt+D / Alt+Delete / Ctrl+Delete",
            "Delete word forwards"
        )
    );
    for row in rows {
        assert!(row.width() <= 80, "{row}");
    }
    assert!(
        lines.last().unwrap().starts_with(&format!(
            "Other keys for an action go in {}: {{",
            settings.with_file_name("keybindings.json").display()
        )),
        "{text}"
    );
}

#[test]
fn the_lists_rows_put_keys_in_a_column_of_at_most_half_the_row() {
    let rows = Rows::now();
    assert_eq!((rows.what[0], rows.headings[0]), ("Navigation", true));
    assert_eq!(rows.bindings[1], Some(Binding::CursorUp));
    assert_eq!(rows.shown(0, 40), "Navigation");
    let widest = rows.keys.iter().map(|keys| keys.width()).max().unwrap();
    let wide = rows.shown(1, 100);
    assert_eq!(
        wide,
        format!("  {:widest$}  Move cursor up / browse history", "Up")
    );
    assert_eq!(
        rows.shown(1, 42),
        format!("  {:20}  Move cursor up / …", "Up")
    );
    let word_left = (rows.bindings.iter())
        .position(|&binding| binding == Some(Binding::CursorWordLeft))
        .unwrap();
    assert!(
        rows.shown(word_left, 42)
            .starts_with("  Alt+Left / Ctrl+Lef…  ")
    );
    assert_eq!(
        rows.notes[1],
        "Move cursor up / browse history\ntui.editor.cursorUp, by default Up"
    );
    // The fixed rows are listed, with no action to change.
    let mouse = (rows.what.iter())
        .position(|&what| what == "Mouse")
        .unwrap();
    assert!(rows.headings[mouse] && rows.bindings[mouse + 1].is_none());
}
