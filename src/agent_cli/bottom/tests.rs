use super::*;

fn shown(rows: &[String]) -> Vec<String> {
    rows.iter().map(|row| plain(row)).collect()
}

fn segments(texts: &[&str]) -> Vec<Segment> {
    texts
        .iter()
        .map(|text| (text.to_string(), style::FOOTER))
        .collect()
}

#[test]
fn names_round_trip() {
    for bottom in Bottom::ALL {
        assert_eq!(Bottom::named(bottom.name()), Some(bottom));
    }
    assert_eq!(Bottom::named("tall"), None);
    assert_eq!(Bottom::default(), Bottom::Pi);
}

#[test]
fn segments_share_a_row_where_they_fit_and_wrap_where_they_do_not() {
    let left = segments(&["~/repos/project (main)", "Refactor"]);
    let right = segments(&["sandbox read-only", "autopilot"]);
    assert_eq!(
        shown(&spread(&left, &right, 70)),
        ["~/repos/project (main) · Refactor        sandbox read-only · autopilot"]
    );
    // The right goes on a row of its own, at the right, rather than being cut.
    assert_eq!(
        shown(&spread(&left, &right, 40)),
        [
            "~/repos/project (main) · Refactor",
            "           sandbox read-only · autopilot"
        ]
    );
    assert_eq!(
        shown(&spread(&left, &right, 24)),
        [
            "~/repos/project (main)",
            "Refactor",
            "       sandbox read-only",
            "               autopilot"
        ]
    );
    // Beside the last row of the left when it fits there.
    assert_eq!(
        shown(&spread(&left, &segments(&["auto"]), 24)),
        ["~/repos/project (main)", "Refactor            auto"]
    );
    assert_eq!(shown(&spread(&[], &right, 40)).len(), 1);
    // A segment wider than the row is clipped.
    assert_eq!(
        shown(&spread(&segments(&["a-very-long-directory-name"]), &[], 10)),
        ["a-very-lo…"]
    );
}

#[test]
fn the_gauge_fills_by_half_cells_and_shows_any_fill() {
    let shown = |percent| {
        let (filled, rest) = gauge(percent, 10);
        assert_eq!(columns(&filled) + columns(&rest), 10);
        filled
    };
    assert_eq!(shown(0.0), "");
    assert_eq!(shown(0.4), "╸");
    assert_eq!(shown(9.2), "━");
    assert_eq!(shown(85.0), "━━━━━━━━╸");
    assert_eq!(shown(88.0), "━━━━━━━━━");
    assert_eq!(shown(100.0), "━━━━━━━━━━");
    assert_eq!(shown(130.0), "━━━━━━━━━━");
}

#[test]
fn the_bar_puts_the_figures_and_the_model_at_the_right_of_where_the_session_is() {
    let parts = Parts {
        place: segments(&["~/p (main)"]),
        modes: segments(&["autopilot"]),
        rate: Some(("52tok/s".into(), style::FOOTER_FIGURE)),
        context: ("92k/1.0M (9.2%)".into(), style::FOOTER_FIGURE),
        fill: Some(9.2),
        cost: Some(("$0.053".into(), style::FOOTER)),
        model: ("gpt-6-luna • medium".into(), style::FOOTER),
    };
    let rows = shown(&bar(&parts, style::PROMPT_MEDIUM, 110));
    let gauge = "━".repeat(10);
    let right = format!("52tok/s · {gauge} 92k/1.0M (9.2%) · $0.053 · ▌ gpt-6-luna • medium");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0].starts_with("~/p (main) · autopilot  "), "{rows:?}");
    assert!(
        rows[0].ends_with(&right) && columns(&rows[0]) == 110,
        "{rows:?}"
    );
    // Narrower, the figures go on a row of their own, then onto more, and the gauge goes
    // before the figure is cut.
    let rows = shown(&bar(&parts, style::PROMPT_MEDIUM, 60));
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert_eq!(rows[0], "~/p (main) · autopilot");
    assert!(rows[2].ends_with("  ▌ gpt-6-luna • medium"), "{rows:?}");
    let rows = shown(&bar(&parts, style::PROMPT_MEDIUM, 24));
    assert!(
        rows.contains(&"92k/1.0M (9.2%) · $0.053".to_owned()),
        "{rows:?}"
    );
    assert!(rows.iter().all(|row| columns(row) <= 24), "{rows:?}");
}

#[test]
fn a_box_has_rounded_edges_with_labels_and_sides_a_copy_leaves_out() {
    let top = edge(style::FOOTER, ('╭', '╮'), "↑ 3 more", 20);
    assert_eq!(plain(&top), "╭─── ↑ 3 more ─────╮");
    assert_eq!(columns(&top), 20);
    assert_eq!(
        plain(&edge(style::FOOTER, ('╰', '╯'), "", 10)),
        "╰────────╯"
    );
    let rows = sides(style::FOOTER, &["> hello".into()], 20);
    let line = selection::row(&rows[0]);
    assert_eq!(plain(&line.shown), "│ > hello          │");
    assert_eq!(line.copied(0, usize::MAX), Some((2, 18)));
    assert!(is_rule("\x1b[2m──────\x1b[0m"));
    let rows = banded(&["› hi".into()], ("", "↓ 2 more"), (0, 20), Pads::Band);
    let lines: Vec<_> = rows.iter().map(|row| selection::row(row)).collect();
    let shown: Vec<_> = lines.iter().map(|line| plain(&line.shown)).collect();
    assert_eq!(
        shown,
        [
            " ".repeat(20),
            "› hi".into(),
            format!("{}↓ 2 more", " ".repeat(12))
        ]
    );
    assert!(lines.iter().all(|line| line.band == Some(Band::Prompt)));
    assert_eq!(lines[1].copied(0, usize::MAX), Some((0, usize::MAX)));
    // A dialog two columns in; with no band, rules a copy leaves out.
    let rows = banded(
        &["Pick".into()],
        ("↑ 1 more", ""),
        (2, 20),
        Pads::Rules(style::FOOTER),
    );
    let lines: Vec<_> = rows.iter().map(|row| selection::row(row)).collect();
    let shown: Vec<_> = lines.iter().map(|line| plain(&line.shown)).collect();
    assert_eq!(shown, ["───────── ↑ 1 more ─", "  Pick", &"─".repeat(20)]);
    assert!(lines[0].copied(0, 9).is_none() && lines[2].copied(0, 9).is_none());
    assert_eq!(lines[1].copied(0, usize::MAX), Some((2, usize::MAX)));
    assert!(!is_rule("── a ──") && !is_rule(""));
    // Half rows of the band in its color, which a copy leaves out too.
    let rows = banded(
        &["> hi".into()],
        ("", "↓ 2 more"),
        (1, 20),
        Pads::Halves("\x1b[38;2;1;2;3m"),
    );
    let lines: Vec<_> = rows.iter().map(|row| selection::row(row)).collect();
    let shown: Vec<_> = lines.iter().map(|line| plain(&line.shown)).collect();
    assert_eq!(
        shown,
        [
            "▄".repeat(20),
            " > hi".into(),
            "▀▀▀▀▀▀▀▀▀ ↓ 2 more ▀".into()
        ]
    );
    assert!(rows[0].starts_with(&format!("{RULE}\x1b[38;2;1;2;3m")));
    assert!(lines[0].copied(0, 9).is_none() && lines[2].copied(0, 9).is_none());
    assert_eq!(lines[1].copied(0, usize::MAX), Some((1, usize::MAX)));
}

#[test]
fn labelled_columns_spread_from_edge_to_edge_or_do_not_fit() {
    let items: Vec<Column> = vec![
        ("workspace", ("~/p (main)".into(), style::FOOTER_FIGURE)),
        ("/sandbox", ("read-only".into(), style::FOOTER_FIGURE)),
        ("context", ("9%".into(), style::FOOTER_FIGURE)),
    ];
    let [labels, values] = labelled(&items, 40).unwrap();
    // 10 + 9 + 7 columns used, 14 between them; the last at the right.
    assert_eq!(plain(&labels), "workspace        /sandbox        context");
    assert_eq!(plain(&values), "~/p (main)       read-only            9%");
    assert_eq!((columns(&labels), columns(&values)), (40, 40));
    assert!(labels.starts_with(&format!("{}workspace", style::FOOTER)));
    // An odd remainder goes to the first gap.
    let [wider, _] = labelled(&items, 41).unwrap();
    assert_eq!(plain(&wider), "workspace         /sandbox        context");
    // Three columns apart at least.
    assert!(labelled(&items, 32).is_some() && labelled(&items, 31).is_none());
    assert_eq!(
        labelled(&items[..1], 20).map(|rows| rows.map(|row| plain(&row))),
        Some(["workspace ".into(), "~/p (main)".into()])
    );
    assert!(labelled(&[], 20).is_none());
}
