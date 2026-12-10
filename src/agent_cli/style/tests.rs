use super::*;

#[test]
fn the_terminal_colors_are_the_16_colors_shown_before_themes() {
    let theme = Theme::built_in(TERMINAL_COLORS).unwrap();
    let table = table(&theme, Mode::TrueColor);
    let shown = |style: Style| table[style.0 as usize].as_str();
    assert_eq!(shown(STATUS), "\x1b[2m");
    assert_eq!(shown(SPINNER), "\x1b[36m");
    assert_eq!(shown(SUBAGENT_NAME), "\x1b[1m");
    assert_eq!(shown(THINKING_HIDDEN), "\x1b[2;3m");
    assert_eq!(shown(QUOTE), "\x1b[2;3m");
    assert_eq!(shown(TITLE), "\x1b[1;4;33m");
    assert_eq!(shown(LINK), "\x1b[4;34m");
    assert_eq!(shown(COMMAND_LINE), "\x1b[1;32m");
    assert_eq!(shown(SYNTAX_VARIABLE), "\x1b[35m");
    assert_eq!(shown(STRONG_EMPHASIS), "\x1b[1;3m");
    assert_eq!(shown(SELECTION), "\x1b[7m");
    assert_eq!(shown(NONE), "");
    assert_eq!(STATUS.get(), "\x1b[2m");
}

#[test]
fn marked_text_is_painted_when_shown() {
    let text = format!("{} of {}", mark(TITLE, "Keys"), mark(MUTED, "these"));
    let painted_now = format!("{TITLE}Keys{RESET} of {MUTED}these{RESET}");
    assert_eq!(themed(&text, true), painted_now);
    assert_eq!(themed(&text, false), "Keys of these");
    assert_eq!(themed("plain", true), "plain");
}

#[test]
fn an_exact_theme_sends_24_bit_colors_or_the_nearest_of_256() {
    let theme = Theme::built_in("scramjet-dark").unwrap();
    let exact = table(&theme, Mode::TrueColor);
    let indexed = table(&theme, Mode::Indexed);
    let shown = |table: &[String], style: Style| table[style.0 as usize].clone();
    assert_eq!(shown(&exact, SPINNER), "\x1b[38;2;56;225;255m");
    assert_eq!(shown(&indexed, SPINNER), "\x1b[38;5;81m");
    assert_eq!(shown(&exact, TITLE), "\x1b[1;4;38;2;255;158;90m");
    assert_eq!(shown(&exact, SUBAGENT_NAME), "\x1b[1;38;2;204;204;204m");
    assert_eq!(shown(&exact, CODE_BLOCK), "\x1b[38;2;204;204;204m");
}

#[test]
fn the_trail_runs_from_the_background_through_the_headings_color_to_the_accent() {
    let trail = |name| {
        let theme = Theme::built_in(name).unwrap();
        let table = table(&theme, Mode::TrueColor);
        let start = SPECS.len() + 1 + BANDS.len();
        let trail = table[start..start + TRAIL].to_vec();
        (theme, trail)
    };
    let (theme, cells) = trail("scramjet-dark");
    assert_eq!(cells.len(), TRAIL);
    // scramjet-dark: from #0c0c0c to #ff9e5a, then to #38e1ff.
    let exact = |color: Color| format!("\x1b[{}m", color.foreground(Mode::TrueColor).unwrap());
    assert_eq!(cells[0], exact(theme.background()));
    assert_eq!(cells[TRAIL - 1], exact(theme.color(Token::Accent)));
    assert!(cells.windows(2).all(|pair| pair[0] != pair[1]), "{cells:?}");
    // The terminal's palette: the headings' color in every cell.
    let (_, cells) = trail(TERMINAL_COLORS);
    assert!(
        cells
            .iter()
            .all(|cell| *cell == cells[0] && !cell.is_empty()),
        "{cells:?}"
    );
}

#[test]
fn the_tide_tints_the_background_toward_the_accent_or_the_warning_only_with_exact_colors() {
    let tints = |name| {
        let theme = Theme::built_in(name).unwrap();
        let start = SPECS.len() + 1 + BANDS.len() + TRAIL + 2 * FADE;
        table(&theme, Mode::TrueColor)[start..].to_vec()
    };
    let tints_dark = tints("scramjet-dark");
    assert_eq!(tints_dark.len(), 2 * FADE);
    let (accent, warning) = tints_dark.split_at(FADE);
    for steps in [accent, warning] {
        assert!(steps[0].is_empty());
        assert!(steps[1..].iter().all(|step| step.starts_with("\x1b[48;2;")));
        assert!(steps.windows(2).all(|pair| pair[0] != pair[1]), "{steps:?}");
    }
    assert_ne!(accent[FADE - 1], warning[FADE - 1]);
    assert!(tints(TERMINAL_COLORS).iter().all(String::is_empty));
}

#[test]
fn a_theme_with_a_background_paints_it_under_its_text_color() {
    let base = |text: &str, mode| {
        let theme = include_str!("../themes/scramjet-dark.json")
            .replace(r#""text": "fg","#, &format!(r#""text": {text},"#))
            .replace(r#""background": "bg""#, r##""background": "#10141c""##);
        let theme = Theme::parse(&theme).unwrap();
        table(&theme, mode).swap_remove(SPECS.len())
    };
    assert_eq!(
        base(r##""#e0e4ec""##, Mode::TrueColor),
        "\x1b[38;2;224;228;236;48;2;16;20;28m"
    );
    assert_eq!(base(r#""""#, Mode::TrueColor), "\x1b[48;2;16;20;28m");
    assert_eq!(base("15", Mode::Indexed), "\x1b[97;48;5;16m");
    let built_in = |name| table(&Theme::built_in(name).unwrap(), Mode::TrueColor);
    assert_eq!(built_in(TERMINAL_COLORS)[SPECS.len()], "");
    assert_eq!(
        built_in("scramjet-dark")[SPECS.len()],
        "\x1b[38;2;204;204;204;48;2;12;12;12m"
    );
    assert_eq!(
        built_in("pi-light")[SPECS.len()],
        "\x1b[38;2;30;30;30;48;2;247;247;247m"
    );
    // A selected row on the theme's selectedBg, or on the base where it has none.
    let selected = |name| {
        let theme = Theme::built_in(name).unwrap();
        table(&theme, Mode::TrueColor).swap_remove(SPECS.len() + 1 + Band::Selected as usize)
    };
    assert_eq!(
        selected("scramjet-dark"),
        "\x1b[38;2;204;204;204;48;2;31;39;54m"
    );
    assert_eq!(selected("pi-light"), "\x1b[38;2;30;30;30;48;2;212;212;224m");
    assert_eq!(selected(TERMINAL_COLORS), "");

    let row = "plain \x1b[1mbold\x1b[0m end\x1b[0m";
    assert_eq!(painted(row, ""), row);
    assert_eq!(
        painted(row, "\x1b[44m"),
        "\x1b[44mplain \x1b[1mbold\x1b[0m\x1b[44m end\x1b[0m\x1b[44m"
    );
}
