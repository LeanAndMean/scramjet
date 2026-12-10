use super::*;
use crate::agent_cli::text::plain;

fn sample() -> Opening {
    Opening {
        model: "gpt-6-luna · thinking medium".into(),
        root: "/work/words".into(),
        session: Some("/state/sessions/1.jsonl".into()),
        context: vec!["/home/AGENTS.md".into(), "/work/words/CLAUDE.md".into()],
        sets: vec![("mach12".into(), "/sets/mach12".into())],
        providers: Vec::new(),
        skills: vec![("writing".into(), "/skills/writing/SKILL.md".into())],
        claude_commands: Vec::new(),
        commands: 14,
        agents: 3,
    }
}

fn shown(banner: Banner, opening: &Opening, width: usize, full: bool) -> Vec<String> {
    let rows = rows(banner, opening, width, full, false);
    rows.iter()
        .map(|row| plain(row).trim_end().to_owned())
        .collect()
}

#[test]
fn rows_marked_for_the_copy_are_as_wide_as_unmarked_ones() {
    for banner in [Banner::Header, Banner::Card, Banner::Logo] {
        for full in [false, true] {
            let marked = rows(banner, &sample(), 70, full, true);
            let unmarked = rows(banner, &sample(), 70, full, false);
            let unmark = |row: &String| row.replace([FROM, UNTIL, RULE], "");
            assert_eq!(
                marked.iter().map(unmark).collect::<Vec<_>>(),
                unmarked,
                "{banner:?}"
            );
        }
    }
    // The card's text is copied without its borders, the logo's without the logo.
    let card = rows(Banner::Card, &sample(), 70, false, true);
    assert!(card[0].starts_with(RULE) && card[1].contains(FROM) && card[1].contains(UNTIL));
    let logo = rows(Banner::Logo, &sample(), 100, false, true);
    assert!(logo[0].starts_with(RULE) && plain(&logo[1]).contains(&format!("   {FROM}{VERSION}")));
    // The header's copy leaves out the trail under its name.
    let header = rows(Banner::Header, &sample(), 70, false, true);
    assert!(
        header[1].starts_with(RULE) && !header[0].contains(FROM),
        "{header:?}"
    );
}

#[test]
fn the_headers_trail_underlines_its_name_and_version() {
    let rows = shown(Banner::Header, &sample(), 20, false);
    let name = format!("scramjet {VERSION}");
    assert_eq!(
        rows[..2],
        [name.clone(), format!("{}▶", "━".repeat(columns(&name)))]
    );
}

#[test]
fn each_banner_has_a_name() {
    for banner in Banner::ALL {
        assert_eq!(Banner::named(banner.name()), Some(banner));
    }
    assert_eq!(Banner::named("big"), None);
}

#[test]
fn the_plain_banner_says_the_model_the_directory_and_the_session() {
    let mut opening = sample();
    assert_eq!(
        super::plain(&opening),
        "scramjet · gpt-6-luna · thinking medium · /work/words\nsession /state/sessions/1.jsonl"
    );
    opening.session = None;
    assert!(super::plain(&opening).ends_with("\nsession not saved (--no-session)"));
}

#[test]
fn the_header_shows_the_main_keys_then_what_was_loaded_and_every_key_expanded() {
    let rows = shown(Banner::Header, &sample(), 100, false);
    assert_eq!(rows[0], format!("scramjet {VERSION}"));
    assert_eq!(
        rows[2],
        "Esc interrupt · Ctrl+C/D clear/exit · / commands · ! bash · Ctrl+O more"
    );
    assert_eq!(
        rows[3..],
        [
            "",
            "[Context]",
            "  /home/AGENTS.md, CLAUDE.md",
            "",
            "[Command sets]",
            "  mach12",
            "",
            "[Skills]",
            "  writing"
        ]
    );
    // Narrow, the keys take more rows.
    let rows = shown(Banner::Header, &sample(), 40, false);
    assert_eq!(
        rows[2..4],
        [
            "Esc interrupt · Ctrl+C/D clear/exit",
            "/ commands · ! bash · Ctrl+O more"
        ]
    );
    let rows = shown(Banner::Header, &sample(), 100, true);
    assert_eq!(rows[2], "Esc to interrupt");
    assert!(
        rows.contains(&"/hotkeys for every key".to_owned()),
        "{rows:#?}"
    );
    assert!(
        rows.contains(&"  mach12  /sets/mach12".to_owned()),
        "{rows:#?}"
    );
}

#[test]
fn packages_bringing_only_providers_are_listed_apart_from_command_sets() {
    let mut opening = sample();
    opening.providers = vec![("company".into(), "/packages/company".into())];
    let rows = shown(Banner::Header, &opening, 100, false);
    assert_eq!(
        rows[7..],
        [
            "[Command sets]",
            "  mach12",
            "",
            "[Providers]",
            "  company",
            "",
            "[Skills]",
            "  writing"
        ]
    );
    let rows = shown(Banner::Card, &opening, 100, true);
    assert!(
        rows.iter().any(|row| row.contains("providers  company")),
        "{rows:#?}"
    );
    assert!(
        rows.iter().any(|row| row.contains("1 command set ·")),
        "{rows:#?}"
    );
}

#[test]
fn claude_codes_commands_are_listed_after_the_command_sets() {
    let mut opening = sample();
    let path = "/work/words/.claude/commands/fix.md";
    opening.claude_commands = vec![("/fix".into(), path.into())];
    let rows = shown(Banner::Header, &opening, 100, false);
    assert_eq!(
        rows[7..12],
        ["[Command sets]", "  mach12", "", "[Commands]", "  /fix"]
    );
    let rows = shown(Banner::Card, &opening, 100, true);
    assert!(
        rows.iter()
            .any(|row| row.contains(&format!("commands  /fix     {path}"))),
        "{rows:#?}"
    );
}

#[test]
fn the_card_boxes_what_was_loaded_within_the_width() {
    let rows = shown(Banner::Card, &sample(), 100, false);
    let title = format!("─ scramjet {VERSION} ");
    let top = format!("╭{title}{}╮", "─".repeat(59 - title.chars().count()));
    assert_eq!(
        rows[..6],
        [
            top,
            "│ model    gpt-6-luna · thinking medium                     │".into(),
            "│ project  /work/words                                      │".into(),
            "│ context  /home/AGENTS.md, CLAUDE.md                       │".into(),
            "│ loaded   1 command set · 14 commands · 3 agents · 1 skill │".into(),
            "╰───────────────────────────────────────────────────────────╯".into(),
        ]
    );
    // Narrower, the values are cut; expanded, each file, set and skill has its row.
    let rows = shown(Banner::Card, &sample(), 40, false);
    assert!(rows.iter().all(|row| columns(row) <= 40), "{rows:#?}");
    assert_eq!(
        rows[4..7],
        [
            "│ loaded   1 command set · 14 commands │",
            "│          3 agents · 1 skill          │",
            "╰──────────────────────────────────────╯"
        ]
    );
    let rows = shown(Banner::Card, &sample(), 100, true);
    assert!(
        rows.contains(&"│ sets     mach12   /sets/mach12                            │".to_owned()),
        "{rows:#?}"
    );
}

#[test]
fn the_logo_goes_beside_its_text_or_over_it_or_gives_way_to_the_name() {
    let rows = shown(Banner::Logo, &sample(), 100, false);
    assert_eq!(rows[0], LOGO[0]);
    assert_eq!(rows[1], format!("{}    {VERSION}", LOGO[1]));
    assert!(
        rows[2].ends_with("   gpt-6-luna · thinking medium"),
        "{rows:#?}"
    );
    // The "RS" past the `t`'s foot, in the descender's row.
    assert_eq!(rows[4], format!("{:<55}RS", LOGO[4]));
    let rows = shown(Banner::Logo, &sample(), 60, false);
    let mut art = LOGO.map(|row| row.trim_end().to_owned());
    art[4] = format!("{:<55}RS", LOGO[4]);
    assert_eq!(rows[..5], art);
    assert_eq!(rows[5], VERSION);
    assert_eq!(
        rows[8..10],
        [
            "",
            "Esc interrupt · Ctrl+C/D clear/exit · / commands · ! bash"
        ]
    );
    let rows = shown(Banner::Logo, &sample(), 40, false);
    assert_eq!(
        rows[..3],
        [
            format!("scramjet {VERSION}"),
            "gpt-6-luna · thinking medium".into(),
            "/work/words".into()
        ]
    );
    for row in LOGO {
        assert!(columns(row) <= LOGO_COLUMNS);
    }
    assert!(columns(LOGO[MARK.0]) <= MARK.1);
    assert_eq!(MARK.1 + columns(MARK.2), LOGO_COLUMNS);
}

#[test]
fn a_session_not_saved_is_said() {
    let mut opening = sample();
    opening.session = None;
    let rows = shown(Banner::Logo, &opening, 100, false);
    assert!(
        rows.contains(&"Session not saved (--no-session)".to_owned()),
        "{rows:#?}"
    );
    let rows = shown(Banner::Card, &opening, 100, false);
    assert!(
        rows.iter()
            .any(|row| row.contains("session  not saved (--no-session)")),
        "{rows:#?}"
    );
}
