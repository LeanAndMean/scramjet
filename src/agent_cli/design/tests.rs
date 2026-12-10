use super::*;

#[test]
fn a_band_s_exact_background_is_taken_as_a_text_color_past_its_own_text_color() {
    let shown = foreground("\x1b[38;2;148;2;3;48;2;16;20;28m");
    assert_eq!(shown.as_deref(), Some("\x1b[38;2;16;20;28m"));
    assert_eq!(foreground("\x1b[38;5;7;48;5;8m"), None);
    assert_eq!(foreground("\x1b[44m"), None);
}

#[test]
fn each_look_has_a_name() {
    for design in Design::ALL {
        assert_eq!(Design::named(design.name()), Some(design));
    }
    assert_eq!(Design::named("plain"), None);
}

#[test]
fn a_heading_shows_the_call_how_it_went_and_how_long_it_took_at_the_right() {
    let shown = |design: Design, outcome, took| {
        let heading = design.heading("bash", "cargo test", outcome, took, 30, false);
        heading.split('\n').map(plain).collect::<Vec<_>>()
    };
    assert_eq!(
        shown(Design::Rails, Outcome::Failed, Some("1.2s")),
        ["✗ bash cargo test         1.2s"]
    );
    assert_eq!(
        shown(Design::Panels, Outcome::Done, None),
        ["\u{13}▎bash  cargo test           ✓ "]
    );
    assert_eq!(
        shown(Design::Margin, Outcome::Running, None),
        ["  bash cargo test            ○"]
    );
    assert_eq!(
        shown(Design::Margin, Outcome::Done, Some("3.0s")),
        ["  bash cargo test       3.0s ✓"]
    );
    // A command's later lines go under its first.
    let heading = Design::Rails.heading("bash", "cd x\nmake", Outcome::Done, None, 30, false);
    assert_eq!(plain(&heading), "✓ bash cd x\n       make");
    // A panel's edge, in 16 colors as here, runs down them too.
    let heading = Design::Panels.heading("bash", "cd x\nmake", Outcome::Done, None, 30, false);
    let rows: Vec<String> = heading.split('\n').map(plain).collect();
    assert_eq!(rows[1], "\u{13}▎      make");
    // Long names have a short label, or show whole after a cut one.
    let heading = Design::Margin.heading("subagent", "2 tasks", Outcome::Done, None, 20, false);
    assert_eq!(plain(&heading), " agent 2 tasks     ✓");
    let heading = Design::Margin.heading("mcp_search", "q", Outcome::Done, None, 22, false);
    assert_eq!(plain(&heading), "mcp_s… mcp_search q  ✓");
}

#[test]
fn a_card_has_its_call_inside_under_a_plain_top_edge_and_its_sides_down_each_row() {
    let heading = Design::Cards.heading("bash", "cd x\nmake", Outcome::Done, None, 24, true);
    let rows: Vec<String> = heading.split('\n').map(plain).collect();
    // A copy leaves the top edge out, and of each row holds the command alone.
    assert_eq!(
        rows,
        [
            format!("╭──────────────────────╮{RULE}"),
            format!("│ ✓  bash {FROM}cd x{UNTIL}         │"),
            format!("│         {FROM}make{UNTIL}         │"),
        ]
    );
    // Once a call ended its border is neutral, and its glyph says how it went.
    assert!(heading.contains(&format!("{}╭─", style::CARD_BORDER)));
    assert!(heading.contains(&format!("{}✓", style::OUTCOME_DONE)));
    let heading = Design::Cards.heading("bash", "make", Outcome::Failed, Some("2.0s"), 24, false);
    let rows: Vec<String> = heading.split('\n').map(plain).collect();
    assert_eq!(rows[1], "│ ✗  bash make    2.0s │");
    assert!(heading.contains(&format!("{}✗", style::LABEL_FAILED)));
    let heading = Design::Cards.heading("bash", "make", Outcome::Running, None, 24, false);
    assert!(heading.contains(&format!("{}╭─", style::OUTCOME_RUNNING)));
    let output = Design::Cards.output(Outcome::Done, 12, true);
    assert_eq!(
        plain(&output.row(true, "ab")),
        format!("│ {FROM}ab{UNTIL}       │")
    );
    assert!(output.first.contains(&format!("{}│", style::CARD_BORDER)));
    let bottom = Design::Cards.bottom(Outcome::Failed, None, 6).unwrap();
    assert!(bottom.starts_with(&format!("{}╰────╯", style::CARD_BORDER)));
    // A prompt after `>`, on its band, or beside its edge where the theme paints none.
    let prompt = Design::Cards.prompt(12, false).unwrap();
    assert_eq!(
        (plain(&prompt.row(true, "hi")), prompt.columns),
        ("\u{11}▎> hi".into(), 3)
    );
    assert_eq!(Design::Cards.prompt_pads(6), (None, None));
    let reasoning = Design::Cards.reasoning(false).unwrap();
    assert_eq!(
        (plain(&reasoning.rest), reasoning.columns),
        (" │ ".into(), 3)
    );
    let notice = |kind| {
        plain(
            &Design::Cards
                .notice(kind, style::ERROR, false)
                .unwrap()
                .first,
        )
    };
    assert_eq!(
        [notice("error"), notice("retry"), notice("note")],
        ["✕ ", "⚠  ", "ℹ "]
    );
}

#[test]
fn a_tinted_card_unpainted_has_its_call_on_the_top_edge_and_its_sides_down_each_row() {
    let heading = Design::Tinted.heading("bash", "cd x\nmake", Outcome::Done, None, 24, true);
    let rows: Vec<String> = heading.split('\n').map(plain).collect();
    // A copy of each row holds the command alone, without the edge or the side.
    assert_eq!(
        rows,
        [
            format!("╭─ ✓ bash {FROM}cd x{UNTIL} ────────╮"),
            format!("│         {FROM}make{UNTIL}         │"),
        ]
    );
    assert!(heading.contains(&format!("{}╭─", style::OUTCOME_DONE)));
    let heading = Design::Tinted.heading("bash", "make", Outcome::Failed, Some("2.0s"), 24, false);
    assert_eq!(plain(&heading), "╭─ ✗ bash make ─ 2.0s ─╮");
    let output = Design::Tinted.output(Outcome::Running, 12, true);
    assert_eq!(
        plain(&output.row(true, "ab")),
        format!("│ {FROM}ab{UNTIL}       │")
    );
    assert_eq!(plain(&output.blank), format!("│ {FROM} {UNTIL}        │"));
    assert!(
        output
            .first
            .contains(&format!("{}│", style::OUTCOME_RUNNING))
    );
    // A row too long for the card keeps its text whole.
    assert_eq!(
        plain(&output.row(false, "abcdefghij")),
        format!("│ {FROM}abcdefghij{UNTIL} │")
    );
    let prompt = Design::Tinted.prompt(12, false).unwrap();
    assert_eq!(
        (plain(&prompt.row(true, "hi")), prompt.columns),
        ("│ › hi     │".into(), 6)
    );
    let (above, below) = Design::Tinted.prompt_pads(6);
    assert_eq!(
        (above.as_deref().map(plain), below.as_deref().map(plain)),
        (Some("╭────╮".into()), Some("╰────╯".into()))
    );
    assert_eq!(Design::Panels.bottom(Outcome::Done, None, 6), None);
    let bottom = Design::Tinted.bottom(Outcome::Failed, None, 6).unwrap();
    assert!(bottom.starts_with(&format!("{}╰────╯", style::OUTCOME_FAILED)));
}

#[test]
fn outline_shows_a_command_after_a_dollar_its_output_at_the_edge_and_how_it_went_under_it() {
    let shown =
        |name, outcome, took| plain(&Design::Outline.heading(name, "src", outcome, took, 30, true));
    // A copy of the heading holds what the call was called with; the time counts at the
    // right only while it runs.
    assert_eq!(
        shown("bash", Outcome::Running, Some("4s")),
        format!("$ {FROM}src{UNTIL}                       4s")
    );
    assert_eq!(
        shown("bash", Outcome::Done, Some("4.0s")),
        format!("$ {FROM}src")
    );
    let running = Design::Outline.heading("bash", "x", Outcome::Running, None, 30, false);
    assert!(running.starts_with(&format!("{}$", style::LABEL_RUNNING)));
    assert_eq!(
        shown("grep", Outcome::Done, None),
        format!("Searched {FROM}src")
    );
    assert_eq!(
        shown("read", Outcome::Running, None),
        format!("Reading {FROM}src")
    );
    assert_eq!(
        shown("mcp_call", Outcome::Done, None),
        format!("mcp_call {FROM}src")
    );
    let bottom = |outcome, took| {
        Design::Outline
            .bottom(outcome, took, 30)
            .map(|row| plain(&row))
    };
    assert_eq!(bottom(Outcome::Running, Some("4s")), None);
    assert_eq!(
        bottom(Outcome::Done, Some("4.0s")).as_deref(),
        Some("✓ • 4.0s")
    );
    assert_eq!(bottom(Outcome::Failed, None).as_deref(), Some("✗"));
    let failed = Design::Outline.bottom(Outcome::Failed, None, 30).unwrap();
    assert!(failed.starts_with(&format!("{}✗", style::OUTCOME_FAILED)));
    let output = Design::Outline.output(Outcome::Failed, 30, true);
    assert_eq!(plain(&output.row(true, "a")), format!("{FROM}a"));
    assert_eq!(plain(&output.row(false, "b")), format!("{FROM}b"));
    let reply = Design::Outline.reply(false).unwrap();
    assert_eq!(plain(&reply.row(true, "ok")), "• ok");
    assert_eq!(plain(&reply.row(false, "more")), "  more");
    let notice = Design::Outline.notice("retry", style::WARNING, false);
    assert_eq!(plain(&notice.unwrap().row(true, "busy")), "■ busy");
    let prompt = Design::Outline.prompt(30, false).unwrap();
    // On the prompt's band.
    let band = Band::Prompt.mark();
    assert_eq!(plain(&prompt.row(true, "hi")), format!("{band}› hi"));
    assert_eq!(Design::Outline.prompt_pads(30), (None, None));
}

#[test]
fn timeline_puts_a_node_on_its_spine_for_each_event_and_the_spine_beside_the_rest() {
    let shown =
        |outcome, took| plain(&Design::Timeline.heading("bash", "make", outcome, took, 30, true));
    assert_eq!(
        shown(Outcome::Running, Some("4s")),
        format!("○ bash {FROM}make{UNTIL}{}4s", " ".repeat(17))
    );
    assert_eq!(shown(Outcome::Done, None), format!("● bash {FROM}make"));
    assert_eq!(shown(Outcome::Failed, None), format!("✗ bash {FROM}make"));
    let heading = Design::Timeline.heading("bash", "x", Outcome::Done, None, 30, false);
    assert!(heading.starts_with(&format!("{}●", style::OUTCOME_DONE)));
    // A command's later lines keep the spine, in the color of how it went.
    let lines = Design::Timeline.heading("bash", "a\nb", Outcome::Failed, None, 30, false);
    let below = format!("{}│{}      b", style::RAIL_FAILED, style::RESET);
    assert!(lines.ends_with(&below), "{lines:?}");
    let output = Design::Timeline.output(Outcome::Failed, 30, true);
    assert_eq!(plain(&output.row(true, "a")), format!("│ {FROM}a"));
    assert!(output.first.contains(&format!("{}│", style::RAIL_FAILED)));
    let done = Design::Timeline.output(Outcome::Done, 30, false);
    assert!(done.first.contains(&format!("{}│", style::RAIL)));
    let prompt = Design::Timeline.prompt(30, false).unwrap();
    assert_eq!(plain(&prompt.row(true, "hi")), "◆ hi");
    assert_eq!(plain(&prompt.row(false, "there")), "│ there");
    assert!(prompt.first.contains(&format!("{}◆", style::PROMPT_MARK)));
    assert_eq!(Design::Timeline.prompt_pads(30), (None, None));
    let reply = Design::Timeline.reply(false).unwrap();
    assert_eq!(plain(&reply.row(true, "ok")), "◇ ok");
    assert_eq!(plain(&reply.row(false, "")), "│ ");
    let thought = Design::Timeline.reasoning(false).unwrap();
    assert_eq!(plain(&thought.row(true, "hm")), "┊ hm");
    let notice = Design::Timeline
        .notice("retry", style::WARNING, false)
        .unwrap();
    assert_eq!(plain(&notice.row(true, "busy")), "! busy");
    assert_eq!(plain(&notice.row(false, "again")), "│ again");
    let message = Design::Timeline.message(false).unwrap();
    assert_eq!(plain(&message.row(true, "(cancelled)")), "│ (cancelled)");
    assert_eq!(plain(&spine(true)), format!("│{FROM}"));
    assert!(on_spine("● bash make") && on_spine("│") && !on_spine("Scramjet"));
}

#[test]
fn mono_shows_how_a_call_went_by_glyph_weight_and_rail_with_no_hue_but_a_failures() {
    let reset = style::RESET;
    let shown =
        |outcome, took| plain(&Design::Mono.heading("bash", "make", outcome, took, 30, true));
    assert_eq!(
        shown(Outcome::Running, Some("4s")),
        format!("○ bash {FROM}make{UNTIL}{}4s", " ".repeat(17))
    );
    assert_eq!(shown(Outcome::Done, None), format!("✓ bash {FROM}make"));
    assert_eq!(shown(Outcome::Failed, None), format!("✗ bash {FROM}make"));
    let heading = |outcome| Design::Mono.heading("read", "a.rs:3", outcome, None, 30, false);
    assert!(heading(Outcome::Running).starts_with(&format!("{}○", style::MONO_MARK)));
    assert!(heading(Outcome::Done).starts_with(&format!("{}✓", style::MONO_TEXT)));
    assert!(heading(Outcome::Failed).starts_with(&format!("{}✗", style::MONO_FAILED)));
    let path = format!("{}a.rs{reset}{}:3{reset}", style::MONO_TEXT, style::MUTED);
    assert!(heading(Outcome::Done).contains(&path));
    let rail = |outcome| Design::Mono.output(outcome, 30, false).first;
    assert_eq!(rail(Outcome::Running), format!("{}┆{reset} ", style::RAIL));
    assert_eq!(rail(Outcome::Done), format!("{}│{reset} ", style::RAIL));
    assert_eq!(
        rail(Outcome::Failed),
        format!("{}┃{reset} ", style::MONO_FAILED)
    );
    let output = Design::Mono.output(Outcome::Done, 30, true);
    assert_eq!(plain(&output.row(true, "a")), format!("│ {FROM}a"));
    let prompt = Design::Mono.prompt(30, false).unwrap();
    assert_eq!(plain(&prompt.row(true, "hi")), "› hi");
    assert_eq!(plain(&prompt.row(false, "there")), "  there");
    assert!(prompt.first.contains(&format!("{}›", style::MONO_MARK)));
    let rule = format!("{}{}{reset}", style::RAIL, "─".repeat(30));
    assert_eq!(Design::Mono.prompt_pads(30), (Some(rule), None));
    let reply = Design::Mono.reply(false).unwrap();
    assert_eq!(plain(&reply.row(true, "ok")), "  ok");
    let thought = Design::Mono.reasoning(false).unwrap();
    assert_eq!(plain(&thought.row(true, "hm")), "  hm");
    let retry = Design::Mono.notice("retry", style::WARNING, false).unwrap();
    assert_eq!(plain(&retry.row(true, "busy")), "! busy");
    assert!(retry.first.starts_with(&format!("{}!", style::MONO_MARK)));
    let error = Design::Mono.notice("error", style::ERROR, false).unwrap();
    assert!(error.first.starts_with(&format!("{}!", style::ERROR)));
    assert_eq!(Design::Mono.tone(style::WARNING), style::MONO_MARK);
    assert_eq!(Design::Mono.tone(style::SUBAGENT_DONE), style::MONO_TEXT);
    assert_eq!(Design::Mono.tone(style::ERROR), style::ERROR);
    assert_eq!(Design::Panels.tone(style::WARNING), style::WARNING);
    let message = Design::Mono.message(false).unwrap();
    assert_eq!(plain(&message.row(true, "(cancelled)")), "  (cancelled)");
}

#[test]
fn a_file_tools_path_takes_the_accent_and_a_reads_lines_the_warning_color() {
    let (path, range, reset) = (style::TOOL_PATH, style::TOOL_RANGE, style::RESET);
    let heading =
        |name, summary| Design::Panels.heading(name, summary, Outcome::Done, None, 60, false);
    assert!(
        heading("read", "src/main.rs:3-10")
            .contains(&format!("{path}src/main.rs{reset}{range}:3-10{reset}"))
    );
    assert!(heading("edit", "a:b.rs").contains(&format!("{path}a:b.rs{reset}")));
    assert!(heading("grep", "/x in y/ in src").contains(&format!("/x in y/ in {path}src{reset}")));
    assert!(!heading("bash", "cat src/main.rs").contains(path.get()));
    assert_eq!(line_range("a.rs:3"), 2);
    assert_eq!(line_range("a.rs:3-"), 0);
    assert_eq!(line_range("a.rs"), 0);
}

#[test]
fn gutters_go_before_each_row_and_blank_rows_keep_rails_and_bands() {
    let rails = Design::Rails.output(Outcome::Failed, 40, true);
    assert_eq!(plain(&rails.row(true, "x")), format!("│ {FROM}x"));
    // A copy of an empty row holds nothing of its rail.
    assert_eq!(plain(&rails.blank), format!("│ {FROM}"));
    assert!(rails.first.contains(style::RAIL_FAILED.get()));
    let done = Design::Rails.output(Outcome::Done, 40, false);
    assert!(done.first.contains(style::RAIL_DONE.get()));
    let reply = Design::Rails.reply(false).unwrap();
    assert_eq!(plain(&reply.row(true, "ok")), "▏ ok");
    let notice = Design::Rails
        .notice("retry", style::WARNING, false)
        .unwrap();
    assert_eq!(plain(&notice.row(true, "a")), "! a");
    assert_eq!(plain(&notice.row(false, "b")), "  b");
    // Panels put a notice, and a message of the session's own, at the replies' edge.
    let notice = Design::Panels
        .notice("retry", style::WARNING, false)
        .unwrap();
    assert_eq!(plain(&notice.row(true, "a")), " a");
    for design in Design::ALL {
        let reply = design.reply(false).map_or(0, |gutter| gutter.columns);
        let message = design.message(false).map_or(0, |gutter| gutter.columns);
        assert_eq!(message, reply, "{design:?}");
    }
    assert_eq!(
        plain(&Design::Margin.message(true).unwrap().blank),
        format!("       {FROM}")
    );
    // The margin labels a notice with its kind, in its color.
    let notice = Design::Margin
        .notice("retry", style::WARNING, false)
        .unwrap();
    assert_eq!(plain(&notice.row(true, "a")), " retry a");
    assert_eq!(plain(&notice.row(false, "b")), "       b");
    assert!(notice.first.contains(style::WARNING.get()));
    // Its output keeps the width but for a thin rail in the color of how the call went.
    let failed = Design::Margin.output(Outcome::Failed, 40, false);
    assert_eq!(
        (plain(&failed.row(true, "x")), failed.columns),
        ("▏ x".into(), 2)
    );
    assert!(failed.first.contains(style::RAIL_FAILED.get()));
    assert!(
        Design::Margin
            .output(Outcome::Done, 40, false)
            .first
            .contains(style::RAIL.get())
    );
    // A rule above a prompt says where a turn starts.
    let (above, below) = Design::Margin.prompt_pads(5);
    assert_eq!(
        (above.as_deref().map(plain), below),
        (Some("─".repeat(5)), None)
    );
    let classic = Design::Classic.output(Outcome::Done, 40, true);
    assert_eq!(plain(&classic.row(true, "x")), format!("  ⎿  {FROM}x"));
    assert_eq!(classic.row(false, "x"), format!("     {FROM}x"));
    assert_eq!(classic.row(false, ""), "");
    let panels = Design::Panels.prompt(40, false).unwrap();
    // In 16 colors, as here, an edge in the accent stands for the prompt's band.
    assert_eq!(plain(&panels.row(true, "hi")), "\u{11}▎› hi");
    assert_eq!(plain(&panels.row(false, "")), "\u{11}▎  ");
    assert!(panels.first.contains(&format!("{}▎", style::PROMPT_MARK)));
    assert_eq!(plain(&pad_row(Band::Prompt)), "\u{11}▎");
    assert_eq!(plain(&pad_row(Band::Message)), "\u{16}");
    let margin = Design::Margin.reasoning(false).unwrap();
    assert_eq!(plain(&margin.row(true, "a")), " think a");
    assert_eq!(plain(&margin.row(false, "b")), "       b");
    // A reply is labeled, so it does not read as part of the call before it.
    let reply = Design::Margin.reply(false).unwrap();
    assert_eq!(plain(&reply.row(true, "ok")), " reply ok");
    assert_eq!(plain(&reply.row(false, "more")), "       more");
}
