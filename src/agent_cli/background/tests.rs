use super::*;

#[test]
fn answers_name_their_color_in_xterms_forms() {
    assert_eq!(parse("rgb:0c0c/0c0c/0c0c"), Some((12, 12, 12)));
    assert_eq!(parse("rgb:ff/80/0"), Some((255, 128, 0)));
    assert_eq!(parse("rgb:f/8/0"), Some((255, 136, 0)));
    assert_eq!(parse("rgb:fafa/f4f4/e3e3"), Some((250, 244, 227)));
    assert_eq!(parse("#1e1e2e"), Some((30, 30, 46)));
    assert_eq!(parse("#fff"), Some((255, 255, 255)));
    assert_eq!(parse("#ffff00000000"), Some((255, 0, 0)));
    for wrong in [
        "?",
        "rgb:ff/ff",
        "rgb:ff/ff/ff/ff",
        "rgb:fffff/0/0",
        "rgb:g0/0/0",
        "rgb://0",
        "#ffff",
        "#éé00",
        "red",
    ] {
        assert_eq!(parse(wrong), None, "{wrong}");
    }
}

#[test]
fn answers_say_which_question_they_answer() {
    assert_eq!(
        answer("11;rgb:0c0c/0c0c/0c0c"),
        Some((Asked::Background, (12, 12, 12)))
    );
    assert_eq!(
        answer("10;rgb:cccc/cccc/cccc"),
        Some((Asked::Foreground, (204, 204, 204)))
    );
    assert_eq!(
        answer("4;1;rgb:c5c5/0f0f/1f1f"),
        Some((Asked::Palette(1), (197, 15, 31)))
    );
    assert_eq!(
        answer("4;15;#f2f2f2"),
        Some((Asked::Palette(15), (242, 242, 242)))
    );
    for wrong in [
        "4;16;rgb:0/0/0",
        "4;rgb:0/0/0",
        "4;x;#000",
        "12;#000",
        "11;?",
        "11",
    ] {
        assert_eq!(answer(wrong), None, "{wrong}");
    }
    let questions = color_questions();
    assert!(questions.starts_with("\x1b]10;?\x1b\\\x1b]4;0;?\x1b\\"));
    assert!(questions.ends_with("\x1b]4;15;?\x1b\\"));
    assert_eq!(questions.matches("\x1b]4;").count(), 16);
}

#[test]
fn the_colors_answered_say_how_the_terminal_shows_a_themes_colors() {
    let mut answers = Answers::default();
    assert_eq!(answers.shown(Color::Index(1)), None);
    assert_eq!(answers.shown(Color::Faint), None);
    answers.set(Asked::Palette(1), (197, 15, 31));
    answers.set(Asked::Foreground, (204, 204, 204));
    assert_eq!(answers.shown(Color::Index(1)), Some((197, 15, 31)));
    assert_eq!(answers.shown(Color::Index(2)), None);
    assert_eq!(answers.shown(Color::Index(67)), Some((95, 135, 175)));
    assert_eq!(answers.shown(Color::Rgb(1, 2, 3)), Some((1, 2, 3)));
    // Faint text needs both the text color and the background.
    assert_eq!(answers.shown(Color::Faint), None);
    answers.set(Asked::Background, (12, 12, 12));
    assert_eq!(answers.shown(Color::Faint), Some((108, 108, 108)));
    assert_eq!(answers.shown(Color::Default), None);
    assert!(!answers.has_colors());
    for index in 0..16 {
        answers.set(Asked::Palette(index), (index, index, index));
    }
    assert!(answers.has_colors());
    // The latest answer replaces one before it.
    answers.set(Asked::Palette(1), (255, 0, 0));
    assert_eq!(answers.shown(Color::Index(1)), Some((255, 0, 0)));
}

#[test]
fn the_environment_names_the_background_as_scramjet_reads_it() {
    assert_eq!(from_environment("15;0", ""), Some((0, 0, 0)));
    assert_eq!(from_environment("0;15", ""), Some((255, 255, 255)));
    assert_eq!(from_environment("15;default;7", ""), Some((192, 192, 192)));
    assert_eq!(from_environment("0;231", ""), Some((255, 255, 255)));
    assert_eq!(from_environment("0;67", ""), Some((95, 135, 175)));
    assert_eq!(from_environment("0;235", ""), Some((38, 38, 38)));
    assert_eq!(
        from_environment("15;default", "Apple_Terminal"),
        Some((255, 255, 255))
    );
    for (colorfgbg, program) in [("", ""), ("0", ""), ("15;256", ""), ("15;default", "")] {
        assert_eq!(from_environment(colorfgbg, program), None, "{colorfgbg}");
    }
}
