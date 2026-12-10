use super::*;
use crate::agent_cli::keys::{Code, Press};
use crate::agent_cli::text::plain;

fn press(code: Code) -> Key {
    Key::Press(Press::new(code, 0))
}

fn typed(text: &str) -> Key {
    Key::Text(text.into())
}

fn lines(editor: &ThemeEditor) -> Vec<String> {
    editor
        .lines((100, 40))
        .iter()
        .map(|line| plain(line))
        .collect()
}

#[test]
fn rolls_change_the_colors_not_locked_and_undo_and_redo_go_through_them() {
    let mut editor = ThemeEditor::new(1, Background::Dark, None);
    let first = editor.draft().clone();
    let shown = lines(&editor);
    assert!(shown[0].starts_with("Theme editor  "), "{shown:?}");
    assert_eq!(shown[1], "› Colors      ‹ 3 ›");
    assert_eq!(shown[2], "  Harmony     triadic");
    assert!(shown[6].starts_with("  Color 1     ████ #"), "{shown:?}");
    // Down to the second color, locked; a roll keeps it.
    for _ in 0..6 {
        editor.key(&press(Code::Down));
    }
    assert_eq!(editor.key(&typed("l")), None);
    assert!(
        lines(&editor)[7].ends_with(" · locked ›"),
        "{:?}",
        lines(&editor)
    );
    editor.key(&typed("r"));
    let rolled = editor.draft().clone();
    assert_eq!(rolled.mains[1], first.mains[1]);
    assert_ne!(rolled.mains[0], first.mains[0]);
    assert_ne!(rolled.mains[2], first.mains[2]);
    assert_ne!(
        editor.theme(),
        ThemeEditor::new(1, Background::Dark, None).theme()
    );
    editor.key(&typed("u"));
    assert_eq!(*editor.draft(), first);
    editor.key(&typed("U"));
    assert_eq!(*editor.draft(), rolled);
    editor.key(&typed("U"));
    assert_eq!(editor.status, Some(("Nothing to redo".into(), true)));
    // A step after an undo drops what redo would bring back.
    editor.key(&typed("u"));
    editor.key(&typed("+"));
    assert_eq!(editor.draft().contrast, 1);
    editor.key(&typed("U"));
    assert_eq!(editor.status, Some(("Nothing to redo".into(), true)));
    assert_eq!(editor.key(&press(Code::Enter)), Some(Ended::Save));
    assert_eq!(editor.key(&press(Code::Escape)), Some(Ended::Cancel));
}

#[test]
fn the_count_row_rolls_anew_and_keeps_the_locked_colors_and_the_harmony_row_keeps_all() {
    let mut editor = ThemeEditor::new(2, Background::Dark, None);
    // Lock the third color, then go down to two colors: it stays, as the first.
    editor.row = 7;
    editor.key(&typed("l"));
    let kept = editor.draft().mains[2].clone();
    editor.row = 0;
    editor.key(&press(Code::Left));
    assert_eq!(editor.draft().mains.len(), 2);
    assert_eq!(editor.draft().mains[0], kept);
    assert_eq!(editor.locked, [true, false]);
    assert_eq!(HARMONIES[editor.draft().harmony].name, "complementary");
    editor.key(&press(Code::Left));
    assert_eq!(editor.draft().mains, std::slice::from_ref(&kept));
    editor.key(&press(Code::Left));
    assert_eq!(
        editor.status.as_ref().unwrap().0,
        "A theme has 1 to 5 main colors"
    );
    editor.row = 1;
    editor.key(&press(Code::Right));
    assert!(
        editor
            .status
            .as_ref()
            .unwrap()
            .0
            .contains("monochrome is the only one")
    );
    editor.row = 0;
    for _ in 0..4 {
        editor.key(&press(Code::Right));
    }
    assert_eq!(editor.draft().mains.len(), 5);
    assert_eq!(editor.draft().mains[0], kept);
    let (mains, score) = (editor.draft().mains.clone(), editor.score);
    editor.row = 1;
    editor.key(&press(Code::Right));
    assert_eq!(HARMONIES[editor.draft().harmony].name, "analogous");
    assert_eq!(editor.draft().mains, mains);
    assert_ne!(editor.score, score);
    // Back to the three colors of the start, the lock on the third again.
    for _ in 0..8 {
        editor.key(&typed("u"));
    }
    assert_eq!(editor.draft().mains.len(), 3);
    assert_eq!(editor.draft().mains[2], kept);
    assert_eq!(editor.locked, [false, false, true]);
}

#[test]
fn stepping_toward_the_harmony_ends_in_harmony_and_contrast_stops_at_its_ends() {
    let mut editor = ThemeEditor::new(3, Background::Dark, None);
    editor.row = 6;
    for _ in 0..8 {
        editor.key(&press(Code::Right));
    }
    assert!(editor.draft().fit(&editor.locked).score < 0.9);
    for _ in 0..30 {
        editor.key(&typed("h"));
    }
    assert_eq!(editor.status, Some(("Already in harmony".into(), false)));
    assert!(
        lines(&editor)
            .iter()
            .any(|line| line.contains("Harmony  100% "))
    );
    for _ in 0..CONTRAST_STEPS {
        editor.key(&typed("+"));
    }
    assert_eq!(editor.draft().contrast, CONTRAST_STEPS);
    editor.key(&typed("+"));
    assert_eq!(
        editor.status,
        Some(("Contrast is at its highest".into(), true))
    );
    editor.key(&typed("-"));
    assert_eq!(editor.draft().contrast, CONTRAST_STEPS - 1);
}

#[test]
fn the_lightness_row_steps_the_background_through_rolls_undo_and_the_file() {
    let mut editor = ThemeEditor::new(8, Background::Dark, None);
    editor.row = 3;
    let rolled = editor.built.background;
    let text_before = editor.built.color(Token::Text);
    assert_eq!(lines(&editor)[4], "› Lightness   ‹ as rolled ›");
    editor.key(&press(Code::Right));
    assert_eq!(editor.draft().lightness, 1);
    assert_eq!(lines(&editor)[4], "› Lightness   ‹ +1, lighter ›");
    let lighter = editor.built.background;
    assert!(Oklch::of(lighter).l > Oklch::of(rolled).l + 0.01);
    // Every color is lit anew on it: text keeps its contrast, so it is lighter too.
    let ratio = |editor: &ThemeEditor| {
        palette::contrast(editor.built.color(Token::Text), editor.built.background)
    };
    assert!((ratio(&editor) / palette::contrast(text_before, rolled) - 1.0).abs() < 0.03);
    for _ in 0..LIGHTNESS_STEPS {
        editor.key(&press(Code::Left));
    }
    assert_eq!(editor.draft().lightness, 1 - LIGHTNESS_STEPS);
    editor.key(&press(Code::Left));
    assert_eq!(editor.draft().lightness, -LIGHTNESS_STEPS);
    assert_eq!(lines(&editor)[4], "› Lightness   ‹ -3, the darkest ›");
    editor.key(&press(Code::Left));
    assert_eq!(
        editor.status,
        Some(("The background is at its darkest".into(), true))
    );
    // A roll keeps the steps; undo goes back through them.
    editor.key(&typed("r"));
    assert_eq!(editor.draft().lightness, -LIGHTNESS_STEPS);
    editor.key(&typed("u"));
    editor.key(&typed("u"));
    assert_eq!(editor.draft().lightness, 1 - LIGHTNESS_STEPS);
    // The file keeps them, and a file saved before they were kept opens at none.
    let text = editor.file_text("dim");
    let json: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json[STATE]["lightness"], 1 - LIGHTNESS_STEPS);
    let opened = ThemeEditor::open(&text, 1, None).unwrap();
    assert_eq!(opened.draft(), editor.draft());
    assert_eq!(opened.theme(), editor.theme());
    let older = text.replacen("\"lightness\": -2,", "", 1);
    assert_ne!(older, text);
    assert_eq!(
        ThemeEditor::open(&older, 1, None)
            .unwrap()
            .draft()
            .lightness,
        0
    );
    let broken = text.replacen("\"lightness\": -2", "\"lightness\": -4", 1);
    assert!(ThemeEditor::open(&broken, 1, None).is_none());

    // A step from the terminal's background makes the theme set its own, starting from it.
    let campbell = (12, 12, 12);
    let mut editor = ThemeEditor::new(11, Background::Terminal(campbell), Some(campbell));
    editor.row = 3;
    let shown = lines(&editor).join(" ");
    let shown = shown.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(shown.contains("makes the theme set its own"), "{shown}");
    editor.key(&press(Code::Right));
    let own = editor.theme().background();
    assert_ne!(own, Color::Default);
    assert!(Oklch::of(editor.built.background).l > Oklch::of(campbell).l);
    editor.key(&press(Code::Left));
    assert_eq!(editor.theme().background(), Color::Default);
    assert_eq!(editor.built.background, campbell);
}

#[test]
fn a_short_dock_leaves_out_the_note_then_the_keys() {
    let editor = ThemeEditor::new(4, Background::Light, None);
    let tall = lines(&editor);
    assert!(
        tall.iter()
            .any(|line| line.contains("How many main colors"))
    );
    assert!(tall.iter().any(|line| line.contains("R roll · L lock")));
    let short: Vec<String> = editor.lines((100, 10)).iter().map(|l| plain(l)).collect();
    assert_eq!(short.len(), 10);
    assert!(short.last().unwrap().contains("Harmony "), "{short:?}");
    let shorter: Vec<String> = editor.lines((100, 4)).iter().map(|l| plain(l)).collect();
    assert_eq!(shorter.len(), 4);
}

#[test]
fn the_saved_file_is_the_theme_shown_in_scramjets_format() {
    let mut editor = ThemeEditor::new(5, Background::Dark, None);
    editor.key(&typed("r"));
    let text = editor.file_text("sunset \"two\"");
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["name"], "sunset \"two\"");
    assert_eq!(json["colors"]["background"], "background");
    assert_eq!(json["colors"]["text"], "text");
    assert_eq!(json["colors"]["muted"], "muted");
    let vars = json["vars"].as_object().unwrap();
    assert_eq!(vars.len(), 3 + 5);
    assert_eq!(Theme::parse(&text).unwrap(), editor.theme());
}

#[test]
fn a_theme_on_the_terminals_background_leaves_it_to_the_terminal() {
    let campbell = (12, 12, 12);
    let mut editor = ThemeEditor::new(11, Background::Terminal(campbell), Some(campbell));
    editor.row = 2;
    let shown = lines(&editor);
    assert_eq!(shown[3], "› Background  ‹ the terminal's, #0c0c0c ›");
    assert!((shown.iter()).any(|line| line.contains("The terminal's own, which the theme leaves")));
    // Its colors are lit and scored on it, and the theme and its file leave it out.
    assert_eq!(editor.built.background, campbell);
    assert_eq!(editor.theme().background(), Color::Default);
    let text = editor.file_text("on-terminal");
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(json["colors"].get("background").is_none(), "{text}");
    assert!(json["vars"].get("background").is_none(), "{text}");
    assert_eq!(Theme::parse(&text).unwrap(), editor.theme());
    // Right goes to dark, light, then the terminal's again.
    editor.key(&press(Code::Right));
    assert_eq!(editor.draft().background, Background::Dark);
    assert_ne!(editor.theme().background(), Color::Default);
    editor.key(&press(Code::Right));
    assert_eq!(editor.draft().background, Background::Light);
    editor.key(&press(Code::Right));
    assert_eq!(editor.draft().background, Background::Terminal(campbell));
    editor.key(&press(Code::Left));
    assert_eq!(editor.draft().background, Background::Light);
    // Unknown, it is not offered, and the note says why.
    let mut editor = ThemeEditor::new(11, Background::Dark, None);
    editor.row = 2;
    editor.key(&press(Code::Right));
    assert_eq!(editor.draft().background, Background::Light);
    editor.key(&press(Code::Right));
    assert_eq!(editor.draft().background, Background::Dark);
    let shown = lines(&editor).join(" ");
    let shown = shown.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(shown.contains("The terminal did not say"), "{shown}");
}

fn token_at(token: Token) -> usize {
    TOKENS.iter().position(|&t| t == token).unwrap()
}

#[test]
fn every_role_can_follow_another_main_color_and_its_own_again() {
    let mut editor = ThemeEditor::new(6, Background::Dark, None);
    editor.key(&press(Code::Tab));
    let shown = lines(&editor);
    assert!(
        shown[0].starts_with("Theme editor · role 1 of 52  "),
        "{shown:?}"
    );
    assert!(shown[1].starts_with("› accent  "), "{shown:?}");
    assert!(shown[1].ends_with("‹ color 1 ›"), "{shown:?}");
    assert!(shown.iter().any(|line| line.contains("The main accent")));
    // The heading follows color 3; Right makes it follow color 1, then color 2, then its own.
    editor.role = token_at(Token::MdHeading);
    let accent =
        |editor: &ThemeEditor, index| editor.draft().accent(index, editor.built.background);
    editor.key(&press(Code::Right));
    assert_eq!(editor.draft().picks[editor.role], Some(Pick::Follow(0)));
    assert_eq!(editor.built.color(Token::MdHeading), accent(&editor, 0));
    assert!(
        lines(&editor)
            .iter()
            .any(|line| line.contains("‹ color 1, picked ›"))
    );
    assert!(
        lines(&editor)
            .iter()
            .any(|line| line.contains("1 role picked"))
    );
    editor.key(&press(Code::Right));
    assert_eq!(editor.built.color(Token::MdHeading), accent(&editor, 1));
    editor.key(&press(Code::Right));
    assert_eq!(editor.draft().picks[editor.role], None);
    assert_eq!(editor.built.color(Token::MdHeading), accent(&editor, 2));
    editor.key(&press(Code::Left));
    assert_eq!(editor.draft().picks[editor.role], Some(Pick::Follow(1)));
    // A roll gives the colors anew; the role follows color 2 as it is now.
    editor.key(&typed("r"));
    assert_eq!(editor.built.color(Token::MdHeading), accent(&editor, 1));
    editor.key(&press(Code::Backspace));
    assert_eq!(editor.draft().picks[editor.role], None);
    editor.key(&press(Code::Backspace));
    assert_eq!(
        editor.status,
        Some(("It follows its own color already".into(), false))
    );
    editor.key(&typed("u"));
    assert_eq!(editor.draft().picks[editor.role], Some(Pick::Follow(1)));
    // Locks are for the main colors' view.
    editor.key(&typed("l"));
    assert!(
        editor
            .status
            .as_ref()
            .unwrap()
            .0
            .contains("first view (Tab)")
    );
    // Up from the first role goes round to the last; End and Home go there too.
    editor.key(&press(Code::Home));
    editor.key(&press(Code::Up));
    assert_eq!(TOKENS[editor.role], Token::SpellcheckError);
    editor.key(&press(Code::Tab));
    assert!(lines(&editor)[0].starts_with("Theme editor  "));
}

#[test]
fn a_color_with_a_meaning_leaves_its_hue_range_when_it_follows_a_main_color() {
    let mut editor = ThemeEditor::new(7, Background::Dark, None);
    editor.view = View::Roles;
    editor.role = token_at(Token::Error);
    assert!(
        lines(&editor)
            .iter()
            .any(|line| line.contains("‹ red, for errors ›"))
    );
    assert!(
        editor
            .role_note()
            .contains("Its hue stays within errors' reds unless")
    );
    // A main color far from red: the error color goes with it.
    let mut draft = editor.draft().clone();
    draft.mains[0].hue = 250.0;
    draft.picks[editor.role] = Some(Pick::Follow(0));
    editor.push(draft);
    let hue = Oklch::of(editor.built.color(Token::Error)).h;
    assert!((hue - 250.0).abs() < 5.0, "{hue}");
    // With one main color, the diff's added lines follow it or their own.
    editor.view = View::Main;
    editor.row = 0;
    editor.key(&press(Code::Left));
    editor.key(&press(Code::Left));
    assert_eq!(editor.draft().mains.len(), 1);
    editor.view = View::Roles;
    editor.role = token_at(Token::ToolDiffAdded);
    editor.key(&press(Code::Right));
    editor.key(&press(Code::Right));
    assert_eq!(editor.draft().picks[editor.role], None);
    editor.role = token_at(Token::Accent);
    editor.key(&press(Code::Right));
    assert_eq!(
        editor.status.as_ref().unwrap().0,
        "With one main color, it can follow only that one"
    );
}

#[test]
fn a_role_set_to_an_exact_color_keeps_it_through_rolls_and_into_the_file() {
    let mut editor = ThemeEditor::new(8, Background::Dark, None);
    editor.key(&press(Code::Tab));
    editor.role = token_at(Token::SyntaxNumber);
    editor.key(&typed("#"));
    editor.key(&typed("F8"));
    assert!(
        lines(&editor).iter().any(|line| line.contains("‹ #f8  ›")),
        "{:?}",
        lines(&editor)
    );
    // Not a hex digit, or a seventh: refused, and what was typed stays.
    editor.key(&typed("g"));
    assert!(editor.status.as_ref().unwrap().0.contains("six hex digits"));
    editor.key(&press(Code::Enter));
    assert_eq!(
        editor.status,
        Some(("Type six hex digits, or three".into(), true))
    );
    editor.key(&typed("0"));
    // Keys that change the theme are typed text meanwhile.
    editor.key(&typed("r"));
    assert_eq!(editor.typing.as_deref(), Some("f80"));
    editor.key(&press(Code::Enter));
    assert_eq!(editor.typing, None);
    let orange = (0xff, 0x88, 0x00);
    assert_eq!(editor.built.color(Token::SyntaxNumber), orange);
    assert!(
        lines(&editor)
            .iter()
            .any(|line| line.contains("‹ set by hand ›"))
    );
    editor.key(&typed("r"));
    assert_eq!(editor.built.color(Token::SyntaxNumber), orange);
    // A pasted color, `#` and all; Escape leaves one being typed, and the editor stays.
    editor.role = token_at(Token::SyntaxString);
    editor.key(&Key::Paste("#1E90FF\n".into()));
    assert_eq!(editor.typing.as_deref(), Some("1e90ff"));
    editor.key(&press(Code::Backspace));
    assert_eq!(editor.key(&press(Code::Escape)), None);
    assert_eq!(editor.typing, None);
    assert_eq!(editor.draft().picks[editor.role], None);
    let text = editor.file_text("exact");
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["colors"]["syntaxNumber"], "#ff8800");
    assert_eq!(Theme::parse(&text).unwrap(), editor.theme());
}

#[test]
fn roles_following_a_main_color_follow_it_where_a_change_of_count_moves_it() {
    let mut editor = ThemeEditor::new(9, Background::Dark, None);
    let (heading, link) = (token_at(Token::MdHeading), token_at(Token::MdLink));
    let mut draft = editor.draft().clone();
    draft.picks[heading] = Some(Pick::Follow(2));
    draft.picks[link] = Some(Pick::Follow(0));
    editor.push(draft);
    // The third color locked goes first when there are two; the first is dropped.
    editor.row = 7;
    editor.key(&typed("l"));
    let kept = editor.draft().mains[2].clone();
    editor.row = 0;
    editor.key(&press(Code::Left));
    assert_eq!(editor.draft().mains[0], kept);
    assert_eq!(editor.draft().picks[heading], Some(Pick::Follow(0)));
    let first = editor.draft().accent(0, editor.built.background);
    assert_eq!(editor.built.color(Token::MdHeading), first);
    assert_eq!(editor.draft().picks[link], Some(Pick::Follow(1)));
    editor.key(&press(Code::Left));
    assert_eq!(editor.draft().picks[link], None);
}

#[test]
fn alt_up_and_down_move_a_main_color_with_its_lock_and_the_roles_picked_to_follow_it() {
    use crate::agent_cli::keys::ALT;
    let alt = |code| Key::Press(Press::new(code, ALT));
    let mut editor = ThemeEditor::new(11, Background::Dark, None);
    let heading = token_at(Token::MdHeading);
    let mut draft = editor.draft().clone();
    draft.picks[heading] = Some(Pick::Follow(1));
    editor.push(draft);
    let before = editor.draft().mains.clone();
    // The second color, locked, moves first: the accent and the background take it.
    editor.row = 6;
    editor.key(&typed("l"));
    let background = editor.built.background;
    editor.key(&alt(Code::Up));
    let mains = &editor.draft().mains;
    assert_eq!(
        (&mains[0], &mains[1], &mains[2]),
        (&before[1], &before[0], &before[2])
    );
    assert_eq!(editor.locked, [true, false, false]);
    assert_eq!(editor.rows()[editor.row], Row::Main(0));
    assert_eq!(editor.draft().picks[heading], Some(Pick::Follow(0)));
    let first = editor.draft().accent(0, editor.built.background);
    assert_eq!(editor.built.color(Token::Accent), first);
    assert_eq!(editor.built.color(Token::MdHeading), first);
    assert_ne!(editor.built.background, background);
    editor.key(&alt(Code::Up));
    assert_eq!(
        editor.status,
        Some(("It is the first color already".into(), true))
    );
    // A roll keeps the locked color where it went; undo brings the order and lock back.
    editor.key(&typed("r"));
    assert_eq!(editor.draft().mains[0], before[1]);
    editor.key(&typed("u"));
    editor.key(&typed("u"));
    assert_eq!(editor.draft().mains, before);
    assert_eq!(editor.locked, [false, true, false]);
    editor.key(&typed("U"));
    assert_eq!(editor.locked, [true, false, false]);
    // Down from the last color, and from rows that are not colors, say why not.
    editor.row = 7;
    editor.key(&alt(Code::Down));
    assert_eq!(
        editor.status,
        Some(("It is the last color already".into(), true))
    );
    editor.row = 0;
    editor.key(&alt(Code::Down));
    assert_eq!(
        editor.status,
        Some(("Select a main color to move it".into(), true))
    );
    assert_eq!(editor.draft().mains[0], before[1]);
}

#[test]
fn the_roles_view_shows_a_window_around_the_selected_role() {
    let mut editor = ThemeEditor::new(10, Background::Dark, None);
    editor.view = View::Roles;
    editor.role = token_at(Token::MdCode);
    let shown = lines(&editor);
    let roles: Vec<&String> = (shown.iter())
        .filter(|line| line.contains("████ #"))
        .collect();
    assert_eq!(roles.len(), ROLE_ROWS, "{shown:?}");
    assert!(roles[ROLE_ROWS / 2].starts_with("› mdCode "), "{roles:?}");
    assert!(
        shown
            .iter()
            .any(|line| line.contains("Code in a line of text."))
    );
    editor.role = TOKENS.len() - 1;
    let shown = lines(&editor);
    let last = (shown.iter())
        .rfind(|line| line.contains("████ #"))
        .unwrap();
    assert!(last.starts_with("› spellcheckError "), "{shown:?}");
    let short: Vec<String> = editor.lines((100, 8)).iter().map(|l| plain(l)).collect();
    assert_eq!(short.len(), 8);
    assert!(
        short[1..6].iter().all(|line| line.contains("████ #")),
        "{short:?}"
    );
    assert!(short[7].contains("R roll"), "{short:?}");
    for (at, &token) in TOKENS.iter().enumerate() {
        let note = about(token);
        assert!(note.ends_with('.') && note.len() < 130, "{}", KEYS[at]);
    }
}

#[test]
fn roles_the_sample_does_not_show_show_on_the_dock_while_selected() {
    let mut editor = ThemeEditor::new(10, Background::Dark, None);
    editor.role = token_at(Token::ThinkingHigh);
    assert_eq!(editor.rule(), style::DIALOG_RULE);
    editor.view = View::Roles;
    assert_eq!(editor.rule(), style::PROMPT_HIGH);
    let note = lines(&editor).join(" ");
    assert!(
        note.contains("Shown on the rule under the editor"),
        "{note}"
    );
    editor.role = token_at(Token::BashMode);
    assert_eq!(editor.rule(), style::PROMPT_COMMAND);
    editor.role = token_at(Token::Border);
    assert_eq!(editor.rule(), style::DIALOG_RULE);
    let painted = |editor: &ThemeEditor| {
        let rows = editor.lines((100, 40));
        (crate::agent_cli::selection::rows(&rows).into_iter())
            .filter(|line| line.band == Some(Band::Selected))
            .map(|line| plain(&line.shown))
            .collect::<Vec<_>>()
    };
    assert_eq!(painted(&editor), Vec::<String>::new());
    editor.role = token_at(Token::SelectedBg);
    let rows = painted(&editor);
    assert!(
        rows.len() == 1 && rows[0].starts_with("› selectedBg "),
        "{rows:?}"
    );
    editor.view = View::Main;
    assert_eq!(painted(&editor), Vec::<String>::new());
}

#[test]
fn a_saved_theme_opens_as_it_was_saved_with_the_roles_changed_in_its_file() {
    let mut editor = ThemeEditor::new(12, Background::Dark, None);
    editor.row = 0;
    editor.key(&press(Code::Right));
    editor.row = 6;
    editor.key(&typed("l"));
    editor.key(&typed("r"));
    editor.key(&typed("+"));
    let mut draft = editor.draft().clone();
    draft.picks[token_at(Token::MdHeading)] = Some(Pick::Follow(3));
    draft.picks[token_at(Token::Error)] = Some(Pick::Exact((0xff, 0x22, 0x11)));
    editor.push(draft);
    let text = editor.file_text("mine");
    let json: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json[STATE]["mains"][1]["locked"], true);
    assert_eq!(json[STATE]["picks"]["mdHeading"]["follow"], 4);
    assert_eq!(json[STATE]["picks"]["error"], "#ff2211");
    let opened = ThemeEditor::open(&text, 1, None).unwrap();
    assert_eq!(opened.draft(), editor.draft());
    assert_eq!(opened.locked, editor.locked);
    assert_eq!(opened.theme(), editor.theme());
    assert_eq!(opened.at, 0);
    assert_eq!(opened.file_text("mine"), text);
    // A role changed by hand in the file is set to its color there; the others still follow.
    let changed = text.replace("\"mdLink\": ", "\"mdLink\": \"#123456\", \"_was\": ");
    let opened = ThemeEditor::open(&changed, 1, None).unwrap();
    let link = token_at(Token::MdLink);
    assert_eq!(
        opened.draft().picks[link],
        Some(Pick::Exact((0x12, 0x34, 0x56)))
    );
    let mut expected = editor.draft().clone();
    expected.picks[link] = Some(Pick::Exact((0x12, 0x34, 0x56)));
    assert_eq!(*opened.draft(), expected);
    // Themes the editor did not make, or whose state it would not make, do not open.
    let built_in = include_str!("../themes/scramjet-dark.json");
    assert!(ThemeEditor::open(built_in, 1, None).is_none());
    for (from, to) in [
        ("\"harmony\": \"", "\"harmony\": \"no "),
        ("\"contrast\": 1", "\"contrast\": 4"),
        ("\"follow\": 4", "\"follow\": 5"),
        ("\"#ff2211\"", "\"#ff22é\""),
        ("\"mdHeading\": {", "\"mdHeadline\": {"),
    ] {
        assert!(text.contains(from), "{from}");
        let broken = text.replacen(from, to, 1);
        assert!(ThemeEditor::open(&broken, 1, None).is_none(), "{to}");
    }
}

fn kept(editor: &ThemeEditor, token: Token) -> bool {
    matches!(editor.draft().picks[token_at(token)], Some(Pick::Kept(_)))
}

#[test]
fn a_theme_the_editor_did_not_make_starts_a_new_one_showing_its_colors() {
    let campbell = (12, 12, 12);
    // The built-in themes as they were before they painted their own background and text.
    let on_the_terminals = |text: &str| {
        let text =
            (text.replace(r#": "fg""#, r#": """#)).replace(",\n    \"background\": \"bg\"", "");
        Theme::parse(&text).unwrap()
    };
    let dark = on_the_terminals(include_str!("../themes/scramjet-dark.json"));
    let editor = ThemeEditor::from_theme("scramjet-dark", &dark, 1, Some(campbell)).unwrap();
    // Its accent, border, heading, variable and string colors are the main colors, each
    // lit as it is, on the terminal's background, which it leaves to the terminal.
    assert_eq!(editor.draft().mains.len(), 5);
    assert_eq!(editor.draft().background, Background::Terminal(campbell));
    let slots = [
        Token::Accent,
        Token::Border,
        Token::MdHeading,
        Token::SyntaxVariable,
        Token::SyntaxString,
    ];
    // Each is lit as it is where its contrast is within the accents' band; the cyan, above
    // it, keeps its hue and chroma.
    for (index, token) in slots.into_iter().enumerate() {
        let theirs = rgb(dark.color(token)).unwrap();
        let lit = editor.draft().accent(index, campbell);
        match token {
            Token::Accent => {
                let (lit, theirs) = (Oklch::of(lit), Oklch::of(theirs));
                assert!((lit.h - theirs.h).abs() < 1.0 && (lit.c - theirs.c).abs() < 0.005);
                assert!(lit.l < theirs.l);
            }
            _ => assert_eq!(lit, theirs, "{}", KEYS[token as usize]),
        }
    }
    // It shows scramjet-dark, but for the colors that theme leaves to the terminal.
    let shown = editor.theme();
    assert_eq!(shown.background(), Color::Default);
    for (at, &token) in TOKENS.iter().enumerate() {
        match dark.color(token) {
            Color::Rgb(..) => assert_eq!(shown.color(token), dark.color(token), "{}", KEYS[at]),
            _ => assert_eq!(editor.draft().picks[at], None, "{}", KEYS[at]),
        }
    }
    let shown = lines(&editor);
    assert!(
        shown[0].contains("From scramjet-dark: its colors stay until"),
        "{shown:?}"
    );
    assert!(
        (shown.iter()).any(|line| line.ends_with(" · 38 roles from scramjet-dark")),
        "{shown:?}"
    );
    // Without the terminal's background, a light one for a theme with dark secondary text.
    let light = on_the_terminals(include_str!("../themes/pi-light.json"));
    let editor = ThemeEditor::from_theme("pi-light", &light, 1, None).unwrap();
    assert_eq!(editor.draft().background, Background::Light);
    assert_eq!(
        editor.theme().color(Token::Muted),
        light.color(Token::Muted)
    );
    let editor = ThemeEditor::from_theme("scramjet-dark", &dark, 1, None).unwrap();
    assert_eq!(editor.draft().background, Background::Dark);
    // The terminal's 16 colors have nothing exact to start from.
    let terminal = Theme::built_in(theme::TERMINAL_COLORS).unwrap();
    assert!(ThemeEditor::from_theme("terminal-colors", &terminal, 1, None).is_none());
    // In the colors a terminal answered it shows them in, they do: Campbell's here, its
    // faint text halfway to the background, its own text color left to the editor.
    let campbell_colors: [Rgb; 16] = [
        (12, 12, 12),
        (197, 15, 31),
        (19, 161, 14),
        (193, 156, 0),
        (0, 55, 218),
        (136, 23, 152),
        (58, 150, 221),
        (204, 204, 204),
        (118, 118, 118),
        (231, 72, 86),
        (22, 198, 12),
        (249, 241, 165),
        (59, 120, 255),
        (180, 0, 158),
        (97, 214, 214),
        (242, 242, 242),
    ];
    let shown = terminal.exactly(|color| match color {
        Color::Index(index) => Some(campbell_colors[usize::from(index)]),
        Color::Faint => Some((108, 108, 108)),
        _ => None,
    });
    let editor = ThemeEditor::from_theme("terminal-colors", &shown, 1, Some(campbell)).unwrap();
    assert_eq!(editor.draft().mains.len(), 5);
    assert_eq!(editor.draft().background, Background::Terminal(campbell));
    assert_eq!(editor.theme().background(), Color::Default);
    for (token, color) in [
        (Token::Accent, (58, 150, 221)),
        (Token::Border, (0, 55, 218)),
        (Token::Error, (197, 15, 31)),
        (Token::MdHeading, (193, 156, 0)),
        (Token::Muted, (108, 108, 108)),
    ] {
        assert_eq!(
            editor.theme().color(token),
            Color::Rgb(color.0, color.1, color.2),
            "{}",
            KEYS[token as usize]
        );
    }
    for token in [Token::Text, Token::SelectedBg, Token::UserMessageBg] {
        assert_eq!(editor.draft().picks[token as usize], None);
    }
    // A color used again is one main color.
    let text = include_str!("../themes/scramjet-dark.json")
        .replace(r#""border": "shockBlue""#, r#""border": "plasmaCyan""#);
    let twice = Theme::parse(&text).unwrap();
    let editor = ThemeEditor::from_theme("twice", &twice, 1, Some(campbell)).unwrap();
    assert_eq!(editor.draft().mains.len(), 4);
    assert_eq!(
        editor.theme().color(Token::Border),
        dark.color(Token::Accent)
    );
}

#[test]
fn kept_colors_follow_the_main_colors_once_what_they_follow_changes() {
    let campbell = (12, 12, 12);
    let dark = Theme::built_in("scramjet-dark").unwrap();
    let mut editor = ThemeEditor::from_theme("scramjet-dark", &dark, 2, Some(campbell)).unwrap();
    let start = editor.draft().clone();
    // Color 1 locked, a roll leaves its roles as they were and lights the others anew.
    editor.row = 5;
    editor.key(&typed("l"));
    editor.key(&typed("r"));
    assert!(kept(&editor, Token::Accent) || start.picks[token_at(Token::Accent)].is_none());
    assert!(kept(&editor, Token::Muted) && kept(&editor, Token::MdCodeBlockBorder));
    assert!(!kept(&editor, Token::Border) && !kept(&editor, Token::MdHeading));
    assert_eq!(editor.theme().color(Token::Muted), dark.color(Token::Muted));
    assert_ne!(
        editor.theme().color(Token::Border),
        dark.color(Token::Border)
    );
    let status = editor.status.clone().unwrap().0;
    assert!(
        status.ends_with(" roles follow the main colors now, not scramjet-dark's"),
        "{status}"
    );
    // In the roles' view, Backspace lets one follow its own; the others stay.
    editor.key(&press(Code::Tab));
    editor.role = token_at(Token::Muted);
    let shown = lines(&editor).join(" ");
    let shown = shown.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(shown.contains("‹ scramjet-dark's ›"), "{shown}");
    assert!(
        shown.contains(
            "It has scramjet-dark's color, lighter or darker as the contrast and the background \
             change, until a tint of color 1 changes."
        ),
        "{shown}"
    );
    editor.key(&press(Code::Backspace));
    assert!(!kept(&editor, Token::Muted) && kept(&editor, Token::MdCodeBlockBorder));
    // A step of contrast keeps them, each lighter on this dark background, with its hue;
    // undo brings them back.
    let was: Vec<_> = (TOKENS.iter())
        .filter(|&&token| kept(&editor, token))
        .map(|&token| (token, editor.built.color(token)))
        .collect();
    editor.key(&typed("+"));
    assert!(editor.status.is_none(), "{:?}", editor.status);
    let on = editor.built.background;
    let mut changed = 0;
    for &(token, before) in &was {
        assert!(kept(&editor, token), "{token:?}");
        let now = editor.built.color(token);
        assert!(palette::contrast(now, on) >= palette::contrast(before, on) - 0.05);
        if now != before {
            changed += 1;
            let (before, now) = (Oklch::of(before), Oklch::of(now));
            assert!(now.l > before.l, "{token:?}");
            if before.c > 0.02 {
                assert!(
                    (now.h - before.h).abs() < 3.0,
                    "{token:?} {before:?} {now:?}"
                );
            }
        }
    }
    assert!(changed > 10, "{changed} of {}", was.len());
    assert_ne!(
        editor.theme().color(Token::MdCodeBlockBorder),
        dark.color(Token::MdCodeBlockBorder)
    );
    // A lighter background keeps them too, each at its contrast on the one before.
    let was: Vec<_> = (was.iter())
        .map(|&(token, _)| (token, palette::contrast(editor.built.color(token), on)))
        .collect();
    editor.view = View::Main;
    editor.row = 3;
    editor.key(&press(Code::Right));
    assert!(editor.status.is_none(), "{:?}", editor.status);
    let lighter = editor.built.background;
    assert!(Oklch::of(lighter).l > Oklch::of(on).l);
    for (token, ratio) in was {
        assert!(kept(&editor, token), "{token:?}");
        let now = palette::contrast(editor.built.color(token), lighter);
        assert!((now / ratio - 1.0).abs() < 0.06, "{token:?} {ratio} {now}");
    }
    editor.view = View::Roles;
    for _ in 0..4 {
        editor.key(&typed("u"));
    }
    assert_eq!(*editor.draft(), start);
    assert_eq!(
        editor.theme().color(Token::Border),
        dark.color(Token::Border)
    );
    // Saved, it opens again with the colors kept and where they came from.
    let text = editor.file_text("mine");
    let json: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json[STATE]["from"], "scramjet-dark");
    assert_eq!(json[STATE]["picks"]["muted"]["kept"], "#8b95a7");
    let opened = ThemeEditor::open(&text, 1, Some(campbell)).unwrap();
    assert_eq!(opened.draft(), editor.draft());
    assert_eq!(opened.from.as_deref(), Some("scramjet-dark"));
    assert_eq!(opened.theme(), editor.theme());
}

#[test]
fn a_background_of_a_themes_own_is_kept_and_offered_beside_the_others() {
    let campbell = (12, 12, 12);
    let text = include_str!("../themes/scramjet-dark.json")
        .replace(r#""background": "bg""#, r##""background": "#10141c""##);
    let own = Theme::parse(&text).unwrap();
    let mut editor = ThemeEditor::from_theme("own", &own, 1, Some(campbell)).unwrap();
    assert_eq!(editor.draft().background, Background::Own((16, 20, 28)));
    assert_eq!(editor.theme().background(), Color::Rgb(16, 20, 28));
    editor.row = 2;
    let shown = lines(&editor);
    assert_eq!(shown[3], "› Background  ‹ its own, #10141c ›");
    // After the terminal's, dark and light; saved and opened again, it is still there.
    editor.key(&press(Code::Right));
    assert_eq!(editor.draft().background, Background::Terminal(campbell));
    editor.key(&press(Code::Left));
    assert_eq!(editor.draft().background, Background::Own((16, 20, 28)));
    let file = editor.file_text("mine");
    let opened = ThemeEditor::open(&file, 1, Some(campbell)).unwrap();
    assert_eq!(opened.draft().background, Background::Own((16, 20, 28)));
    assert_eq!(opened.own, Some((16, 20, 28)));
    assert_eq!(opened.theme(), editor.theme());
    // A theme the editor made whose background was changed in its file opens on that one,
    // its roles still following their main colors, lit on it.
    let made = ThemeEditor::new(3, Background::Dark, None);
    let file = made.file_text("made");
    let json: Value = serde_json::from_str(&file).unwrap();
    let was = json["vars"]["background"].as_str().unwrap().to_owned();
    let changed = file.replace(
        &format!(r#""background": "{was}""#),
        r##""background": "#203040""##,
    );
    let opened = ThemeEditor::open(&changed, 1, None).unwrap();
    assert_eq!(
        opened.draft().background,
        Background::Own((0x20, 0x30, 0x40))
    );
    assert!(opened.draft().picks.iter().all(Option::is_none));
    assert_eq!(opened.theme().background(), Color::Rgb(0x20, 0x30, 0x40));
}

#[test]
fn a_theme_on_the_terminals_background_opens_on_the_terminals_as_it_is_now() {
    let (campbell, solarized) = ((12, 12, 12), (0, 43, 54));
    let editor = ThemeEditor::new(13, Background::Terminal(campbell), Some(campbell));
    let text = editor.file_text("on-terminal");
    let json: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json[STATE]["terminal"], "#0c0c0c");
    // Its colors are lit for the terminal's background now, none taken as changed by hand.
    let opened = ThemeEditor::open(&text, 1, Some(solarized)).unwrap();
    assert_eq!(opened.draft().background, Background::Terminal(solarized));
    assert_eq!(opened.terminal, Some(solarized));
    assert!(opened.draft().picks.iter().all(Option::is_none));
    assert_ne!(opened.theme(), editor.theme());
    // A terminal that does not say: the one it was saved on.
    let opened = ThemeEditor::open(&text, 1, None).unwrap();
    assert_eq!(opened.terminal, Some(campbell));
    assert_eq!(opened.theme(), editor.theme());
}

#[test]
fn the_sample_session_shows_a_failed_and_a_passing_call_a_diff_a_reply_and_a_running_call() {
    let parts = sample();
    assert_eq!(parts.len(), 5);
    let results: Vec<bool> = (parts[0].iter())
        .filter_map(|event| match event {
            Event::ToolResult(_, _, _, failed, _) => Some(*failed),
            _ => None,
        })
        .collect();
    assert_eq!(results, [true, false, false]);
    assert!(parts[0].iter().any(|event| matches!(
        event,
        Event::ToolResult(_, _, Some(ToolDetail::Diff(_)), ..)
    )));
    let reply = (parts[0].iter())
        .find_map(|event| match event {
            Event::Assistant(reply) => Some(reply.as_str()),
            _ => None,
        })
        .unwrap();
    // Highlighted code, code that is not (`mdCodeBlock`) and a rule (`mdHr`).
    assert!(reply.contains("```rust\n") && reply.contains("\n\n```\nbefore:"));
    assert!(reply.contains("\n\n---\n\n"));
    // The last part's call still runs, on `toolPendingBg` in the panels look.
    assert!(matches!(parts[4].last(), Some(Event::ToolOutput(_))));
}
