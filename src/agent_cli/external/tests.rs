#[test]
fn an_edited_file_has_its_line_breaks_made_newlines_and_one_trailing_dropped() {
    assert_eq!(super::taken("a\r\nb\rc\r\n".into()), "a\nb\nc");
    assert_eq!(super::taken("a\n\n".into()), "a\n");
    assert_eq!(super::taken("a".into()), "a");
}

#[test]
fn cmd_gets_the_editor_and_its_file_quoted_within_one_quoted_line() {
    let file = std::path::Path::new(r"C:\Users\A B\Temp\p.md");
    assert_eq!(
        super::windows_line(" code --wait ", file),
        r#"/d /s /c "code --wait "C:\Users\A B\Temp\p.md"""#
    );
}
