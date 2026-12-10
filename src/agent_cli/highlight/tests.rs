use super::*;

fn highlighted(language: &str, code: &str) -> Vec<String> {
    let mut highlighter = Highlighter::new(named(language).unwrap(), "");
    code.lines().map(|line| highlighter.line(line)).collect()
}

#[test]
fn code_is_colored_as_scramjets_theme_colors_its_classes() {
    assert_eq!(
        highlighted("rust", "fn main() -> u8 { \"s\".len() + 1 } // done"),
        [format!(
            "{SYNTAX_KEYWORD}fn{RESET} {SYNTAX_FUNCTION}main{RESET}() -> \
{SYNTAX_KEYWORD}u8{RESET} {{ {SYNTAX_STRING}\"s\"{RESET}.{SYNTAX_FUNCTION}len{RESET}() + \
{SYNTAX_NUMBER}1{RESET} }} {SYNTAX_COMMENT}// done{RESET}"
        )]
    );
    // A key, and diff lines.
    assert_eq!(
        highlighted("json", "{\"a\": true}"),
        [format!(
            "{{{SYNTAX_VARIABLE}\"a\"{RESET}: {SYNTAX_NUMBER}true{RESET}}}"
        )]
    );
    assert_eq!(
        highlighted("diff", "-old\n+new"),
        [
            format!("{DIFF_REMOVED}-old{RESET}"),
            format!("{DIFF_ADDED}+new{RESET}")
        ]
    );
    // Styles end in the base style around them.
    let mut highlighter = Highlighter::new(named("py").unwrap(), "\x1b[2m");
    assert_eq!(
        highlighter.line("x = 'a'"),
        format!("x = {SYNTAX_STRING}'a'{RESET}\x1b[2m")
    );
}

#[test]
fn a_line_depends_on_the_lines_before_it_however_often_it_is_highlighted() {
    let code = "/* a\nstill comment */ let x = 1;\nlet y = 2;";
    let first = highlighted("js", code);
    assert_eq!(
        first[1],
        format!(
            "{SYNTAX_COMMENT}still comment */{RESET} {SYNTAX_KEYWORD}let{RESET} x = {SYNTAX_NUMBER}1{RESET};"
        )
    );
    assert_eq!(highlighted("js", code), first);
    // The same line after other lines is highlighted for them.
    let other = highlighted("js", "let a;\nstill comment */ let x = 1;");
    assert_ne!(other[1], first[1]);
    // Kept lines are found after a new line too.
    let longer = highlighted("js", &format!("{code}\n/* b */"));
    assert_eq!(longer[..3], first[..]);
    assert_eq!(longer[3], format!("{SYNTAX_COMMENT}/* b */{RESET}"));
}

#[test]
fn languages_are_found_by_highlight_js_names_and_file_names() {
    let name = |language: Option<Language>| language.map(|Language(syntax)| &*syntax.name);
    assert_eq!(name(named("Rust")), Some("Rust"));
    assert_eq!(name(named("ts {title=x}")), Some("TypeScript"));
    assert_eq!(name(named("rust,ignore")), Some("Rust"));
    assert_eq!(name(named("console")), Some("Bourne Again Shell (bash)"));
    assert_eq!(name(named("text")), Some("Plain Text"));
    assert_eq!(name(named("nonsense")), None);
    assert_eq!(name(named("")), None);
    assert_eq!(name(of_path("src/main.rs")), Some("Rust"));
    assert_eq!(name(of_path("/x/Makefile")), Some("Makefile"));
    assert_eq!(name(of_path("a/b.TOML")), Some("TOML"));
    assert_eq!(name(of_path("notes.txt")), None);
    assert_eq!(name(of_path("README")), None);
    assert!(is_markdown("docs/TASKS.md") && is_markdown("a.markdown"));
    assert!(!is_markdown("a.rs") && !is_markdown("README"));
}
