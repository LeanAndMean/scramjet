use super::*;
use scramjet::agent::ProblemFile;

#[test]
fn without_a_setting_the_theme_follows_the_background_as_scramjets() {
    assert_eq!(following(None), "scramjet-dark");
    assert_eq!(following(Some((12, 12, 12))), "scramjet-dark");
    assert_eq!(following(Some((118, 118, 118))), "scramjet-dark");
    assert_eq!(following(Some((128, 128, 128))), "scramjet-light");
    assert_eq!(following(Some((250, 244, 227))), "scramjet-light");
}

#[test]
fn the_built_in_themes_color_every_token() {
    for name in BUILT_IN {
        assert_eq!(Theme::built_in(name).unwrap().colors.len(), KEYS.len());
    }
    let dark = Theme::built_in("scramjet-dark").unwrap();
    assert_eq!(dark.color(Token::Accent), Color::Rgb(0x38, 0xe1, 0xff));
    assert_eq!(dark.color(Token::Text), Color::Rgb(0xcc, 0xcc, 0xcc));
    assert_eq!(
        dark.color(Token::SyntaxKeyword),
        Color::Rgb(0x56, 0x9c, 0xd6)
    );
    assert_eq!(KEYS.len(), 52);
}

#[test]
fn scramjet_light_keeps_every_role_within_the_theme_editors_contrast_band() {
    let light = Theme::built_in("scramjet-light").unwrap();
    let rgb = |color| match color {
        Color::Rgb(r, g, b) => (r, g, b),
        other => panic!("{other:?}"),
    };
    let background = rgb(light.background());
    assert!(!super::super::palette::is_dark(background));
    for &token in TOKENS {
        let (kind, _) = super::super::palette::own(token);
        let (low, high) = kind.band();
        let ratio = super::super::palette::contrast(rgb(light.color(token)), background);
        assert!((low..=high).contains(&ratio), "{token:?}: {ratio:.2}");
    }
}

#[test]
fn a_theme_follows_its_palette_and_says_what_is_wrong() {
    let all = |value: &str| {
        let colors: Vec<String> = (KEYS.iter())
            .map(|key| format!(r#""{key}": {value}"#))
            .collect();
        colors.join(", ")
    };
    let theme = format!(
        r##"{{"vars": {{"a": "b", "b": "#0a0B0c"}}, "colors": {{{}}}}}"##,
        all(r#""a""#)
    );
    let theme = Theme::parse(&theme).unwrap();
    assert_eq!(theme.color(Token::MdHr), Color::Rgb(10, 11, 12));
    let indexed = format!(r#"{{"colors": {{{}}}}}"#, all("39"));
    assert_eq!(
        Theme::parse(&indexed).unwrap().color(Token::Dim),
        Color::Index(39)
    );

    let wrong = |vars: &str, value: &str| {
        let text = format!(r#"{{"vars": {vars}, "colors": {{{}}}}}"#, all(value));
        Theme::parse(&text).unwrap_err()
    };
    assert_eq!(wrong("{}", r#""a""#), "accent: a is not in vars");
    assert_eq!(
        wrong(r#"{"a": "b", "b": "a"}"#, r#""a""#),
        "accent: a refers to itself"
    );
    assert_eq!(
        wrong("{}", r##""#12345""##),
        "accent: #12345 is not #rrggbb"
    );
    assert_eq!(wrong("{}", "256"), "accent: 256 is not 0 to 255");
    assert_eq!(wrong("[]", "1"), "vars must be an object");
    let short = r#"{"colors": {"accent": "", "border": ""}}"#;
    let error = Theme::parse(short).unwrap_err();
    assert!(
        error.starts_with("colors lacks borderAccent, borderMuted, "),
        "{error}"
    );
}

#[test]
fn a_theme_may_color_the_main_background() {
    let with = |background: &str| {
        let colors: Vec<String> = (KEYS.iter()).map(|key| format!(r#""{key}": """#)).collect();
        format!(
            r##"{{"vars": {{"night": "#10141c"}}, "colors": {{{}{background}}}}}"##,
            colors.join(", ")
        )
    };
    let background = |text: &str| Theme::parse(text).map(|theme| theme.background());
    assert_eq!(background(&with("")), Ok(Color::Default));
    assert_eq!(
        background(&with(r#", "background": """#)),
        Ok(Color::Default)
    );
    assert_eq!(
        background(&with(r#", "background": "night""#)),
        Ok(Color::Rgb(0x10, 0x14, 0x1c))
    );
    assert_eq!(
        background(&with(r#", "background": "day""#)),
        Err("background: day is not in vars".into())
    );
    let own = |name| Theme::built_in(name).unwrap().background();
    assert_eq!(own(TERMINAL_COLORS), Color::Default);
    assert_eq!(own("scramjet-dark"), Color::Rgb(0x0c, 0x0c, 0x0c));
    assert_eq!(own("scramjet-light"), Color::Rgb(0xf7, 0xf8, 0xfa));
    assert_eq!(own("pi-light"), Color::Rgb(0xf7, 0xf7, 0xf7));
    for name in ["scramjet-dark", "scramjet-light", "pi-light"] {
        let theme = Theme::built_in(name).unwrap();
        assert!(
            theme.colors.iter().all(|color| *color != Color::Default),
            "{name}"
        );
    }
    assert_eq!(Color::Index(4).background(Mode::Indexed), Some("44".into()));
    assert_eq!(
        Color::Index(12).background(Mode::Indexed),
        Some("104".into())
    );
    assert_eq!(
        Color::Rgb(16, 20, 28).background(Mode::TrueColor),
        Some("48;2;16;20;28".into())
    );
    assert_eq!(
        Color::Rgb(16, 20, 28).background(Mode::Indexed),
        Some("48;5;16".into())
    );
}

#[cfg(unix)]
#[test]
fn themes_are_found_in_their_directories_the_first_of_a_name_kept() {
    let scratch = Scratch::new("found");
    let root = scratch.0.clone();
    let (user, project) = (root.join("user"), root.join("project"));
    for directory in [&user, &project, &user.join("folder.json")] {
        std::fs::create_dir_all(directory).unwrap();
    }
    let theme = |name: Option<&str>, accent: &str| {
        let colors: Vec<String> = (KEYS.iter())
            .map(|key| {
                format!(
                    r#""{key}": "{}""#,
                    if *key == "accent" { accent } else { "" }
                )
            })
            .collect();
        let name = name.map_or(String::new(), |name| format!(r#""name": "{name}", "#));
        format!(r#"{{{name}"colors": {{{}}}}}"#, colors.join(", "))
    };
    let write = |path: &Path, text: &str| std::fs::write(path, text).unwrap();
    write(&user.join("ocean.json"), &theme(Some("Ocean"), "#0000ff"));
    write(&user.join("plain.json"), &theme(None, "#00ff00"));
    write(&user.join("broken.json"), "{");
    write(&user.join("light.json"), &theme(Some("pi-light"), ""));
    write(&user.join("notes.txt"), &theme(Some("notes"), ""));
    write(&project.join("sea.json"), &theme(Some("Ocean"), "#ff0000"));
    write(
        &project.join("forest.json"),
        &theme(Some("Forest"), "#00ff00"),
    );
    std::os::unix::fs::symlink(project.join("forest.json"), project.join("link.json")).unwrap();
    std::fs::create_dir(root.join("elsewhere")).unwrap();
    write(&root.join("elsewhere/r.json"), &theme(Some("River"), ""));
    std::os::unix::fs::symlink(root.join("elsewhere/r.json"), project.join("river.json")).unwrap();

    let directories = [user.clone(), root.join("missing"), project.clone()];
    let places: Vec<_> = (directories.into_iter())
        .map(|directory| (directory, Place::Directory))
        .collect();
    let themes = Themes::load(&places);
    let names: Vec<&str> = themes.listed.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "terminal-colors",
            "scramjet-dark",
            "scramjet-light",
            "pi-light",
            "Ocean",
            "plain",
            "Forest",
            "River"
        ]
    );
    let ocean = themes.get("Ocean").unwrap();
    assert_eq!(
        ocean.file.as_deref(),
        Some(user.join("ocean.json").as_path())
    );
    assert_eq!(
        themes.theme("Ocean").color(Token::Accent),
        Color::Rgb(0, 0, 255)
    );
    assert_eq!(themes.theme("gone"), terminal_colors());
    let problems: Vec<String> = (themes.problems("gone").into_iter())
        .map(|problem| problem.text)
        .collect();
    let shown = |path: PathBuf| path.display().to_string();
    assert_eq!(problems.len(), 4, "{problems:#?}");
    assert_eq!(
        problems[0],
        "settings: theme gone is not one of the themes found; using terminal-colors"
    );
    assert!(
        problems[1].starts_with(&format!(
            "skipping theme {}: EOF",
            shown(user.join("broken.json"))
        )),
        "{}",
        problems[1]
    );
    assert_eq!(
        problems[2],
        format!(
            "skipping theme {}: name pi-light is already a built-in theme's",
            shown(user.join("light.json"))
        )
    );
    assert_eq!(
        problems[3],
        format!(
            "skipping theme {}: name Ocean is already loaded from {}",
            shown(project.join("sea.json")),
            shown(user.join("ocean.json"))
        )
    );
    assert_eq!(themes.problems("River").len(), 3);
    drop(scratch);
}

struct Scratch(PathBuf);
impl Scratch {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("scramjet-rs-themes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        Self(root)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A theme whose accent is `accent` and whose other colors are the terminal's.
fn accented(name: &str, accent: &str) -> String {
    let colors: Vec<String> = (KEYS.iter())
        .map(|key| match *key {
            "accent" => format!(r#""{key}": "{accent}""#),
            _ => format!(r#""{key}": """#),
        })
        .collect();
    format!(
        r#"{{"name": "{name}", "colors": {{{}}}}}"#,
        colors.join(", ")
    )
}

#[test]
fn the_settings_and_the_command_line_add_files_and_directories_after_the_others() {
    let scratch = Scratch::new("given");
    let root = &scratch.0;
    let (listed, given) = (root.join("listed"), root.join("given"));
    for directory in [&listed, &given, &root.join(".scramjet/themes")] {
        std::fs::create_dir_all(directory).unwrap();
    }
    let write = |path: PathBuf, text: &str| std::fs::write(path, text).unwrap();
    write(
        root.join(".scramjet/themes/a.json"),
        &accented("Project", ""),
    );
    write(listed.join("b.json"), &accented("Listed", ""));
    write(root.join("one.json"), &accented("File", ""));
    write(root.join("notes.txt"), "");
    write(given.join("c.json"), &accented("Given", "#010203"));
    write(root.join("two.json"), &accented("Project", "#040506"));
    write(root.join("same.json"), &accented("Project", ""));
    let settings = [
        listed,
        root.join("one.json"),
        root.join("notes.txt"),
        root.join("gone"),
    ];
    let options = ThemeOptions {
        paths: vec![
            given,
            root.join("two.json"),
            root.join("same.json"),
            root.join("missing.json"),
        ],
        no_themes: false,
    };
    // Leaving out the user's own themes, in the agent directory.
    let names = |themes: &Themes| -> Vec<String> {
        (themes.listed.iter().skip(BUILT_IN.len()))
            .filter(|listed| {
                listed
                    .file
                    .as_ref()
                    .is_some_and(|file| file.starts_with(root))
            })
            .map(|listed| listed.name.clone())
            .collect()
    };
    let problems = |themes: &Themes| -> Vec<(String, Option<ProblemFile>)> {
        (themes.problems.iter())
            .map(|problem| (problem.text.clone(), problem.file.clone()))
            .collect()
    };
    let shown = |name: &str| scramjet::os::join(root, name).display().to_string();

    let themes = Themes::discover(root, &settings, &options);
    assert_eq!(names(&themes), ["Project", "Listed", "File", "Given"]);
    assert_eq!(
        themes.theme("Given").color(Token::Accent),
        Color::Rgb(1, 2, 3)
    );
    let skipped = format!(
        "skipping theme {}: name Project is already loaded from {}",
        shown("two.json"),
        shown(".scramjet/themes/a.json")
    );
    assert_eq!(
        problems(&themes),
        [
            (
                format!("theme path is not a json file: {}", shown("notes.txt")),
                Some(ProblemFile::Settings)
            ),
            (
                format!("theme path does not exist: {}", shown("gone")),
                Some(ProblemFile::Settings)
            ),
            (skipped, Some(ProblemFile::Path(root.join("two.json")))),
            (
                format!(
                    "theme path given with --theme does not exist: {}",
                    shown("missing.json")
                ),
                None
            ),
        ]
    );

    // `--no-themes` leaves only those `--theme` gives.
    let none = ThemeOptions {
        no_themes: true,
        ..options
    };
    let themes = Themes::discover(root, &settings, &none);
    assert_eq!(names(&themes), ["Given", "Project"]);
    // `missing.json`, and `same.json`, which now differs from the `Project` loaded first.
    assert_eq!(problems(&themes).len(), 2);
}

#[test]
fn the_theme_in_use_is_read_again_once_its_file_has_changed_and_settled() {
    let scratch = Scratch::new("watched");
    let file = scratch.0.join("ocean.json");
    // Each write of its own length: two within one tick of the clock that dates files
    // would otherwise look the same.
    let write = |accent: &str, version: usize| {
        let text = accented("Ocean", accent) + &" ".repeat(version);
        std::fs::write(&file, text).unwrap();
    };
    write("#000001", 1);
    let themes = Themes::load(&[(scratch.0.clone(), Place::Directory)]);
    let mut watched = Watched::new(themes.get("Ocean").unwrap()).unwrap();
    assert!(Watched::new(themes.get(TERMINAL_COLORS).unwrap()).is_none());
    let start = Instant::now();
    watched.checked = start;
    let at = |millis| start + Duration::from_millis(millis);
    assert_eq!(watched.due(start), CHECK);
    assert!(watched.check(at(0)).is_none());
    // Unchanged, and looked at no sooner than `CHECK` after the last time.
    assert!(watched.check(at(250)).is_none());
    write("#000002", 2);
    assert!(watched.check(at(300)).is_none());
    assert!(watched.check(at(500)).is_none());
    assert_eq!(watched.due(at(500)), SETTLE);
    // Changed again before it settled: it waits again.
    write("#000003", 3);
    assert!(watched.check(at(600)).is_none());
    let theme = watched.check(at(700)).unwrap().unwrap();
    assert_eq!(theme.color(Token::Accent), Color::Rgb(0, 0, 3));
    assert!(!watched.failed);
    assert!(watched.check(at(950)).is_none());

    // A file that is no theme says why, once, and is read again when it changes.
    write("#00000x", 4);
    assert!(watched.check(at(1200)).is_none());
    let error = watched.check(at(1300)).unwrap().unwrap_err();
    assert_eq!(error, "accent: #00000x is not #rrggbb");
    assert!(watched.failed);
    assert!(watched.check(at(1550)).is_none());
    // Gone, as while a save replaces it: nothing changes until it is back, nor is it looked
    // at sooner meanwhile.
    write("#000005", 5);
    assert!(watched.check(at(1800)).is_none());
    std::fs::remove_file(&file).unwrap();
    assert!(watched.check(at(1900)).is_none());
    assert_eq!(watched.due(at(1900)), CHECK);
    write("#000006", 6);
    assert!(watched.check(at(2150)).is_none());
    let theme = watched.check(at(2250)).unwrap().unwrap();
    assert_eq!(theme.color(Token::Accent), Color::Rgb(0, 0, 6));
    assert!(!watched.failed);
}

#[test]
fn exact_colors_fall_back_to_the_nearest_of_256_as_scramjets() {
    // Expected values from Scramjet's rgbTo256, run under Node.
    for (rgb, index) in [
        ((0, 0, 0), 16),
        ((255, 255, 255), 231),
        ((128, 128, 128), 244),
        ((0x38, 0xe1, 0xff), 81),
        ((0x8b, 0x95, 0xa7), 103),
        ((0x16, 0x1b, 0x26), 16),
        ((0xff, 0x5f, 0x6d), 203),
        ((0x59, 0x59, 0x59), 240),
    ] {
        assert_eq!(nearest_index(rgb.0, rgb.1, rgb.2), index, "{rgb:?}");
    }
    let color = Color::Rgb(0x38, 0xe1, 0xff);
    assert_eq!(
        color.foreground(Mode::TrueColor).unwrap(),
        "38;2;56;225;255"
    );
    assert_eq!(color.foreground(Mode::Indexed).unwrap(), "38;5;81");
    assert_eq!(Color::Index(3).foreground(Mode::TrueColor).unwrap(), "33");
    assert_eq!(Color::Index(9).foreground(Mode::TrueColor).unwrap(), "91");
    assert_eq!(
        Color::Index(100).foreground(Mode::Indexed).unwrap(),
        "38;5;100"
    );
    assert_eq!(Color::Default.foreground(Mode::TrueColor), None);
}
