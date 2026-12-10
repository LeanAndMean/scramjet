use super::*;
use crate::agent_cli::keys::tests::key;

/// A list's hint with the default keys, which the tests run with.
const HINT: &str = "↑↓ move · Enter select · Esc cancel";

fn searched(list: &List) -> Option<(&str, &str)> {
    (list.search.as_ref()).map(|search| (search.query.as_str(), search.none.as_str()))
}

fn plain(lines: Vec<String>) -> Vec<String> {
    lines
        .into_iter()
        .map(|line| text::printable(&line))
        .collect()
}

fn haystacks(texts: &[String]) -> Vec<Haystack> {
    texts.iter().map(|text| Haystack::new(text)).collect()
}

#[test]
fn a_query_in_order_keeps_each_match_under_its_heading_and_selects_the_best() {
    let texts: Vec<String> = [
        "",
        "gpt-5 one",
        "sonnet one",
        "",
        "gpt-5-mini two",
        "gpt-5 two",
    ]
    .map(str::to_owned)
    .into();
    let headings = texts.iter().map(String::is_empty).collect();
    let mut list = List::searching(haystacks(&texts), 0, 10, "None");
    list.headings = headings;
    list.search.as_mut().unwrap().ordered = true;
    let type_in = |list: &mut List, query: &str| {
        list.search.as_mut().unwrap().query = query.into();
        list.filter();
    };
    type_in(&mut list, "two");
    // "gpt-5 two" is the shorter text, so the better match.
    assert_eq!((list.rows.clone(), list.selected), (vec![3, 4, 5], 2));
    type_in(&mut list, "gpt");
    assert_eq!((list.rows.clone(), list.selected), (vec![0, 1, 3, 4, 5], 1));
    let row = |index: usize, width: usize| text::clip(&texts[index], width);
    let shown = |list: &List| {
        let filter = Some("");
        plain(lines(
            ("Pick", HINT, style::MUTED),
            list,
            searched(list),
            filter,
            (None, None),
            (40, 24),
            &row,
        ))
    };
    assert_eq!(
        shown(&list),
        [
            "Pick  ↑↓ move · Enter select",
            "  Esc cancel",
            "> gpt ",
            "  ",
            "› gpt-5 one",
            "",
            "  ",
            "  gpt-5-mini two",
            "  gpt-5 two",
            "  (1/3)"
        ]
    );
    type_in(&mut list, "zzz");
    assert!(list.rows.is_empty());
    assert_eq!(shown(&list).last().unwrap(), "  (0/0)");
    // Without a query, all the rows again, off the heading the list started on.
    type_in(&mut list, "");
    assert_eq!((list.rows.len(), list.selected), (6, 1));
}

#[test]
fn keys_move_the_selection_around_and_choose_or_cancel() {
    let mut list = List::new(25, 0, 10);
    let mut moved = Vec::new();
    for key in [
        key("up"),
        key("up"),
        key("down"),
        key("down"),
        key("pageUp"),
        key("pageUp"),
        key("pageDown"),
        key("home"),
        key("end"),
        Key::Text("j".into()),
    ] {
        assert_eq!(list.key(&key), None);
        moved.push(list.selected);
    }
    assert_eq!(moved, [24, 23, 24, 0, 0, 0, 10, 0, 24, 24]);
    assert_eq!(list.key(&key("enter")), Some(Some(24)));
    assert_eq!(list.key(&key("escape")), Some(None));
    assert_eq!(list.key(&key("ctrl+c")), Some(None));
}

#[test]
fn a_styled_row_stays_bold_where_selected_and_is_clipped_by_its_text() {
    let styled = "\x1b[36muser: \x1b[0mhello world";
    let row = |_: usize, width: usize| text::clip(styled, width);
    let shown = lines(
        ("Pick", HINT, style::MUTED),
        &List::new(2, 0, 10),
        searched(&List::new(2, 0, 10)),
        None,
        (None, None),
        (12, 9),
        &row,
    );
    let (bold, end) = ("\x1b[1m", "\x1b[0m");
    assert_eq!(
        shown[3],
        format!("\x1b[36m›{end} {bold}\x1b[36muser: {end}{bold}he…{end}{bold}{end}")
    );
    assert_eq!(shown[4], format!("  \x1b[36muser: {end}he…{end}"));
}

#[test]
fn shows_ten_rows_around_the_selection_with_its_position() {
    let row = |index: usize, width: usize| text::clip(&format!("row {index}"), width);
    let list = |selected| List::new(25, selected, 10);
    let shown = plain(lines(
        ("Pick", HINT, style::MUTED),
        &list(12),
        searched(&list(12)),
        None,
        (Some(9), None),
        (50, 24),
        &row,
    ));
    assert_eq!(
        shown,
        [
            "Pick  ↑↓ move · Enter select · Esc cancel",
            "  row 7",
            "  row 8",
            "  row 9 ✓",
            "  row 10",
            "  row 11",
            "› row 12",
            "  row 13",
            "  row 14",
            "  row 15",
            "  row 16",
            "  (13/25)",
        ]
    );
    let first = plain(lines(
        ("Pick", HINT, style::MUTED),
        &list(0),
        searched(&list(0)),
        None,
        (None, None),
        (50, 24),
        &row,
    ));
    assert_eq!(first[1], "› row 0");
    assert_eq!(first[10], "  row 9");
    let last = plain(lines(
        ("Pick", HINT, style::MUTED),
        &list(24),
        searched(&list(24)),
        None,
        (None, None),
        (50, 24),
        &row,
    ));
    assert_eq!(last[1], "  row 15");
    assert_eq!(last[10], "› row 24");
    // A short terminal shows fewer rows; a narrow one cuts the hint and the rows.
    let short = plain(lines(
        ("Pick", HINT, style::MUTED),
        &list(3),
        searched(&list(3)),
        None,
        (None, None),
        (12, 6),
        &row,
    ));
    assert_eq!(
        short,
        [
            "Pick  ↑↓ m…",
            "  Enter se…",
            "  row 2",
            "› row 3",
            "  (4/25)"
        ]
    );
    let few = List::new(2, 1, 10);
    assert_eq!(
        plain(lines(
            ("Pick", HINT, style::MUTED),
            &few,
            searched(&few),
            None,
            (None, None),
            (50, 24),
            &row
        )),
        [
            "Pick  ↑↓ move · Enter select · Esc cancel",
            "  row 0",
            "› row 1"
        ]
    );
}

#[test]
fn headings_group_rows_and_are_passed_over() {
    // Two groups: a heading, then three rows under each.
    let headings: Vec<bool> = (0..8).map(|index| index % 4 == 0).collect();
    let row = |index: usize, width: usize| {
        let text = match index % 4 {
            0 => format!("After {}", index / 4),
            at => format!("  row {}.{at}", index / 4),
        };
        text::clip(&text, width)
    };
    let mut list = List::new(8, 0, 3);
    list.headings = headings;
    list.settle(false);
    assert_eq!(list.selected, 1);
    let mut moved = Vec::new();
    for key in [
        key("up"),
        key("down"),
        key("up"),
        key("home"),
        key("down"),
        key("down"),
        key("down"),
        key("pageUp"),
    ] {
        assert_eq!(list.key(&key), None);
        moved.push(list.selected);
    }
    assert_eq!(moved, [7, 1, 7, 1, 2, 3, 5, 2]);
    let shown = |list: &List| {
        plain(lines(
            ("Pick", HINT, style::MUTED),
            list,
            searched(list),
            None,
            (None, None),
            (40, 24),
            &row,
        ))
    };
    list.selected = 7;
    // The rows shown lost their heading above: it shows over them, taking a line.
    assert_eq!(
        shown(&list),
        [
            "Pick  ↑↓ move · Enter select",
            "  Esc cancel",
            "  After 1",
            "    row 1.2",
            "›   row 1.3",
            "  (6/6)",
        ]
    );
    // A heading shows only with a row under it: not "After 1" alone under a group's last row.
    list.selected = 3;
    assert_eq!(
        shown(&list),
        [
            "Pick  ↑↓ move · Enter select",
            "  Esc cancel",
            "  After 0",
            "    row 0.2",
            "›   row 0.3",
            "  (3/6)",
        ]
    );
    // With room for all, a blank line over each heading but the first.
    list.visible = 10;
    assert_eq!(
        shown(&list)[2..],
        [
            "  After 0",
            "    row 0.1",
            "    row 0.2",
            "›   row 0.3",
            "",
            "  After 1",
            "    row 1.1",
            "    row 1.2",
            "    row 1.3",
        ]
    );
}

#[test]
fn question_options_show_their_descriptions_under_them() {
    let option = |label: &str, description: Option<&str>| Choice {
        label: label.into(),
        description: description.map(str::to_owned),
        value: String::new(),
    };
    let options = [
        option("Ship it", Some("Commit and push the change now")),
        option("Wait", None),
        option("Ask again later", Some(&"long words ".repeat(20))),
    ];
    let list = List::new(3, 2, 8);
    assert_eq!(
        plain(question_lines(
            ("Choose", &options, Some(2)),
            &[HINT.to_owned()],
            &list,
            (31, 24),
            &|_| false,
            None,
        )),
        [
            "─".repeat(30).as_str(),
            "Choose",
            "  Ship it",
            "     Commit and push the",
            "     change now",
            "  Wait",
            "→ Ask again later",
            "     [recommended] long words",
            "     long words long words",
            "     long words long words",
            "     long words long words…",
            "↑↓ move · Enter select · Esc …",
            "─".repeat(30).as_str(),
        ]
    );
    // A short terminal keeps the selected option and the ones nearest it, with its position.
    let first = List::new(3, 0, 8);
    let short = plain(question_lines(
        ("Choose", &options, None),
        &[HINT.to_owned()],
        &first,
        (31, 8),
        &|_| false,
        None,
    ));
    assert_eq!(
        short[1..6],
        [
            "Choose",
            "→ Ship it",
            "     Commit and push the",
            "     change now",
            "  (1/3)"
        ]
    );
}

#[test]
fn a_question_ends_with_a_row_to_type_an_answer_in() {
    let options = ["Red", "Blue"].map(|label| Choice {
        label: label.into(),
        description: None,
        value: label.into(),
    });
    let mut picker = Picker::question("Choose an option", &options, Some(0)).typing();
    let rows = |picker: &Picker| plain(picker.lines((40, 24)))[2..6].to_vec();
    assert_eq!(rows(&picker)[..3], ["→ Red", "  Blue", "  Type something."]);
    // Enter opens the field on the last row, and with nothing typed sends nothing.
    assert_eq!(picker.key(&key("up")), None);
    assert_eq!(picker.key(&key("enter")), None);
    assert_eq!(picker.key(&key("enter")), None);
    assert_eq!(rows(&picker)[2], "→  ");
    assert_eq!(rows(&picker)[3], "↑↓ move · Enter send · Esc cancel");
    for text in ["Gree", "x"] {
        assert_eq!(picker.key(&Key::Text(text.into())), None);
    }
    assert_eq!(picker.key(&key("backspace")), None);
    assert_eq!(picker.key(&Key::Paste("n\nish ".into())), None);
    assert_eq!(rows(&picker)[2], "→ Green ish  ");
    // Up leaves the typed answer in the row, and typing there opens it again.
    assert_eq!(picker.key(&key("up")), None);
    assert_eq!(rows(&picker)[..3], ["  Red", "→ Blue", "  Green ish"]);
    assert_eq!(picker.key(&key("down")), None);
    assert_eq!(picker.key(&Key::Text("!".into())), None);
    assert_eq!(
        picker.key(&key("enter")),
        Some(Picked::Typed("Green ish !".into()))
    );
    // Escape in the field cancels the question.
    let mut picker = Picker::question("Confirm", &options, None).typing();
    assert_eq!(picker.key(&key("up")), None);
    assert_eq!(picker.key(&Key::Text("no".into())), None);
    assert_eq!(picker.key(&key("escape")), Some(Picked::Row(None)));
    // Without `typing` there is no such row.
    let picker = Picker::question("Confirm", &options, None);
    assert_eq!(plain(picker.lines((40, 24)))[4], HINT);
}

#[test]
fn a_hint_too_long_beside_the_title_goes_on_under_it_between_its_parts() {
    let hint = "Tab all folders · Ctrl+S sort · Ctrl+N named · Ctrl+D delete";
    assert_eq!(header_lines("Resume", hint, 80, 3), [hint]);
    assert_eq!(
        header_lines("Resume", hint, 40, 3),
        [
            "Tab all folders · Ctrl+S sort",
            "Ctrl+N named · Ctrl+D delete"
        ]
    );
    let three = header_lines("Resume", hint, 24, 3);
    assert_eq!(three[..2], ["Tab all folders", "Ctrl+S sort"]);
    assert_eq!(three.len(), HINT_LINES);
    assert!(three[2].starts_with("Ctrl+N named ·") && three[2].ends_with('…'));
    let list = List::new(4, 0, 8);
    let lines_of = |list: &List, height| {
        lines(
            ("Resume", hint, style::MUTED),
            list,
            None,
            None,
            (None, None),
            (41, height),
            &|index, _| format!("row {index}"),
        )
    };
    let lines = plain(lines_of(&list, 8));
    assert_eq!(lines[0], "Resume  Tab all folders · Ctrl+S sort");
    assert_eq!(lines[1], "  Ctrl+N named · Ctrl+D delete");
    assert_eq!(lines.len(), 6, "{lines:#?}");
    // A list longer than the screen gives up rows for the keys, keeping three.
    let long = plain(lines_of(&List::new(25, 0, 25), 7));
    assert_eq!(long[1], "  Ctrl+N named · Ctrl+D delete");
    assert_eq!(long[2..], ["› row 0", "  row 1", "  row 2", "  (1/25)"]);
    // Under that, the second line of keys keeps the selected row only.
    let short = plain(lines_of(&List::new(25, 0, 25), 6));
    assert_eq!(short[1], "  Ctrl+N named · Ctrl+D delete");
    assert_eq!(short[2..], ["› row 0", "  row 1", "  (1/25)"]);
    let shorter = plain(lines_of(&List::new(25, 0, 25), 5));
    assert_eq!(
        shorter[1..],
        ["  Ctrl+N named · Ctrl+D delete", "› row 0", "  (1/25)"]
    );
    let tiny = plain(lines_of(&List::new(25, 0, 25), 4));
    assert_eq!(tiny[0], "Resume  Tab all folders · Ctrl+S sort ·…");
    assert_eq!(tiny.len(), 3, "{tiny:#?}");
    let short = header_lines("Resume", hint, 40, 1);
    assert_eq!(short, ["Tab all folders · Ctrl+S sort ·…"]);
}

#[test]
fn the_session_lists_status_goes_after_a_while_and_other_lists_keep_theirs() {
    let spot = || Spot {
        query: String::new(),
        position: 0,
        shown: vec![0, 1],
    };
    let picker = |acting: bool, warning: bool| {
        let picker = Picker::select("Resume", 8, 2, 0, None, |index, _| index.to_string());
        let picker = if acting { picker.acting() } else { picker };
        picker.at(spot(), Some(("Session deleted".into(), warning)))
    };
    let header = |picker: &Picker| plain(picker.lines((80, 24)))[0].clone();
    let mut deleted = picker(true, false);
    assert_eq!(header(&deleted), "Resume  Session deleted");
    let wait = deleted.next_change().unwrap();
    assert!(wait > Duration::from_millis(1900) && wait <= Duration::from_millis(2001));
    deleted.status_at = Some(Instant::now() - Duration::from_millis(2100));
    assert_eq!(
        header(&deleted),
        "Resume  ↑↓ move · Enter select · Esc cancel"
    );
    assert_eq!(deleted.next_change(), None);
    let mut failed = picker(true, true);
    failed.status_at = Some(Instant::now() - Duration::from_millis(2100));
    assert_eq!(header(&failed), "Resume  Session deleted");
    let mut kept = picker(false, false);
    kept.status_at = Some(Instant::now() - Duration::from_secs(60));
    assert_eq!(
        (header(&kept), kept.next_change()),
        ("Resume  Session deleted".into(), None)
    );
}

#[test]
fn a_list_waiting_for_rows_ends_once_read_unless_a_deletion_waits() {
    let texts = ["newest", "older"].map(String::from);
    let row = |index: usize, width: usize| text::clip(&texts[index], width);
    let done = Arc::new(AtomicBool::new(false));
    let mut list = Picker::search("Resume", 10, haystacks(&texts), 0, None, "None", row)
        .acting()
        .reading(done.clone());
    assert!(list.read().is_none());
    assert!(list.next_change().unwrap() <= READ_CHECK);
    assert_eq!(list.key(&key("down")), None);
    list.key(&key("ctrl+d"));
    done.store(true, Ordering::Release);
    assert!(list.read().is_none());
    list.key(&key("escape"));
    let spot = list.read().unwrap();
    assert_eq!((spot.position, spot.shown), (1, vec![0, 1]));
}

#[test]
fn a_countdown_chooses_the_recommended_option_unless_stopped() {
    let options = ["/rs:loop", "/rs:steer"].map(|label| Choice {
        label: label.into(),
        description: None,
        value: String::new(),
    });
    let hint = |picker: &Picker| {
        let lines = plain(picker.lines((80, 24)));
        lines[lines.len() - 2].clone()
    };
    let mut picker = Picker::question("Select next step", &options, Some(1))
        .counting_down(Duration::from_secs(3));
    assert_eq!(
        hint(&picker),
        "↑↓ move · Enter select · Esc cancel · auto-selects in 3s"
    );
    assert_eq!(picker.expired(), None);
    assert!(picker.next_change().unwrap() <= Duration::from_millis(1001));
    picker.stop();
    assert_eq!(hint(&picker), HINT);
    assert_eq!((picker.expired(), picker.next_change()), (None, None));

    let ended =
        Picker::question("Select next step", &options, Some(1)).counting_down(Duration::ZERO);
    assert_eq!(ended.expired(), Some(1));
    // Without a recommendation there is nothing to count down to.
    let unrecommended =
        Picker::question("Select next step", &options, None).counting_down(Duration::ZERO);
    assert_eq!(
        (unrecommended.expired(), unrecommended.next_change()),
        (None, None)
    );
}

#[test]
fn a_next_steps_list_chooses_the_model_and_effort_the_step_runs_with() {
    let model = |id: &str, name: Option<&str>, levels: &[&str]| ModelOption {
        id: id.into(),
        name: name.map(str::to_owned),
        provider: None,
        reasoning: !levels.is_empty(),
        levels: Some(levels.iter().map(|level| level.to_string()).collect()),
        window: None,
        output: None,
        images: true,
        rate: None,
    };
    let models = vec![
        model("gpt-6-luna", Some("GPT-6 Luna"), &["none", "low", "high"]),
        model(
            "claude-opus-5-5",
            Some("Claude Opus 5.5"),
            &["low", "medium", "max"],
        ),
        model("claude-haiku-4-5", None, &[]),
    ];
    let options = ["/rs:loop", "/rs:steer"].map(|label| Choice {
        label: label.into(),
        description: None,
        value: String::new(),
    });
    let route = Route::new(models.clone(), 0, Some("none".into()));
    let mut picker = Picker::question("Select next step", &options, Some(1)).routing(route);
    // The lines between the options and the hint.
    let tail = |picker: &Picker| {
        let lines = plain(picker.lines((80, 24)));
        lines[4..lines.len() - 2].to_vec()
    };
    assert_eq!(
        tail(&picker),
        [
            "model: GPT-6 Luna (gpt-6-luna) · ←→ change",
            "effort: off · Shift+Tab cycle"
        ]
    );
    assert_eq!(picker.routed(1), Some(Routed::default()));
    // The next model has the session's effort fitted to its levels; Shift+Tab cycles them.
    assert_eq!(picker.key(&key("right")), None);
    assert_eq!(
        tail(&picker),
        [
            "model: Claude Opus 5.5 (claude-opus-5-5) · ←→ change",
            "effort: low · Shift+Tab cycle"
        ]
    );
    assert_eq!(picker.key(&key("shift+tab")), None);
    assert_eq!(tail(&picker)[1], "effort: medium · Shift+Tab cycle");
    // Left wraps around to the last, which does not reason: nothing to cycle there.
    for key in [key("left"), key("left"), key("shift+tab")] {
        assert_eq!(picker.key(&key), None);
    }
    assert_eq!(
        tail(&picker),
        ["model: claude-haiku-4-5 · ←→ change", "effort: off"]
    );
    for key in [key("right"), key("right")] {
        assert_eq!(picker.key(&key), None);
    }
    assert_eq!(picker.key(&key("enter")), Some(Picked::Row(Some(1))));
    let chosen = Routed {
        model: Some("claude-opus-5-5".into()),
        effort: Some("medium".into()),
        fresh: None,
        edit: false,
    };
    assert_eq!(picker.routed(1), Some(chosen));
    // Back at the session's model, only the effort changes.
    picker.key(&key("left"));
    let effort = Some("medium".to_owned());
    let only_effort = Routed {
        model: None,
        effort,
        fresh: None,
        edit: false,
    };
    assert_eq!(picker.routed(1), Some(only_effort));
    // With one model there is no model line.
    let alone = model("gpt-6-luna", None, &["low", "high"]);
    let route = Route::new(vec![alone], 0, Some("high".into()));
    let mut single = Picker::question("Select next step", &options, None).routing(route);
    assert_eq!(tail(&single), ["effort: high · Shift+Tab cycle"]);
    assert_eq!(single.key(&key("right")), None);
    assert_eq!(single.routed(0), Some(Routed::default()));
    // Other questions have neither.
    let question = Picker::question("Which?", &options, None);
    assert_eq!(question.routed(0), None);
    assert_eq!(plain(question.lines((80, 24))).len(), 6);
}

#[test]
fn tab_flips_the_selected_command_steps_fresh_session() {
    let options = ["0: /rs:loop", "1: /rs:steer", "2: write the notes"].map(|label| Choice {
        label: label.into(),
        description: None,
        value: String::new(),
    });
    let route = Route::new(Vec::new(), 0, None).fresh_sessions(vec![Some(false), Some(true), None]);
    let mut picker = Picker::question("Select next step", &options, Some(1)).routing(route);
    let shown = |picker: &Picker| plain(picker.lines((80, 24)));
    let lines = shown(&picker);
    assert_eq!(
        lines[2..6],
        [
            "  0: /rs:loop",
            "→ 1: /rs:steer (fresh session)",
            "  2: write the notes",
            "session: fresh · Tab change",
        ]
    );
    assert_eq!(picker.routed(1).and_then(|routed| routed.fresh), Some(true));
    assert_eq!(picker.key(&key("tab")), None);
    let lines = shown(&picker);
    assert_eq!(lines[3], "→ 1: /rs:steer");
    assert_eq!(lines[5], "session: this one · Tab change");
    assert_eq!(
        picker.routed(1).and_then(|routed| routed.fresh),
        Some(false)
    );
    // Each row keeps its own; a text step has no session to start, and Tab on it chooses
    // it to edit first, where Enter sends it.
    picker.key(&key("up"));
    picker.key(&key("tab"));
    assert_eq!(shown(&picker)[2], "→ 0: /rs:loop (fresh session)");
    picker.key(&key("down"));
    picker.key(&key("down"));
    let lines = shown(&picker);
    assert_eq!(lines[4], "→ 2: write the notes");
    assert_eq!(lines[5], "session: this one · Tab edit first");
    assert_eq!(picker.key(&key("enter")), Some(Picked::Row(Some(2))));
    assert_eq!(picker.routed(2), Some(Routed::default()));
    assert_eq!(picker.key(&key("tab")), Some(Picked::Row(Some(2))));
    let edit = Routed {
        edit: true,
        ..Routed::default()
    };
    assert_eq!(picker.routed(2), Some(edit));
}

#[test]
fn scoped_models_keys_act_on_the_selected_row_with_the_rows_shown() {
    let texts = ["gpt-6-luna", "gpt-6-terra", "claude-haiku-5-5"].map(String::from);
    let row = |index: usize, width: usize| text::clip(&texts[index], width);
    let picker = || Picker::search("Models", 10, haystacks(&texts), 0, None, "None", row);
    let mut list = picker().scoping();
    let spot = |query: &str, position, shown: &[usize]| Spot {
        query: query.into(),
        position,
        shown: shown.to_vec(),
    };
    let acts = [
        (key("enter"), Act::Toggle),
        (key("ctrl+a"), Act::EnableAll),
        (key("ctrl+x"), Act::ClearAll),
        (key("ctrl+p"), Act::Provider),
        (key("alt+up"), Act::Earlier),
        (key("alt+down"), Act::Later),
        (key("ctrl+s"), Act::Save),
    ];
    for (key, act) in acts {
        let acted = Some(Picked::Act(act, 0, spot("", 0, &[0, 1, 2])));
        assert_eq!(list.key(&key), acted, "{key:?}");
    }
    for key in [Key::Text("gpt".into()), key("down")] {
        assert_eq!(list.key(&key), None);
    }
    let acted = Some(Picked::Act(Act::Toggle, 1, spot("gpt", 1, &[0, 1])));
    assert_eq!(list.key(&key("enter")), acted);
    // Nothing shown, nothing to act on; Escape closes.
    assert_eq!(list.key(&Key::Text("zzz".into())), None);
    assert_eq!(list.key(&key("ctrl+a")), None);
    assert_eq!(list.key(&key("escape")), Some(Picked::Row(None)));
    // Elsewhere Ctrl+A goes to the first row, as Home does, and Enter chooses.
    let mut plain_list = picker();
    plain_list.key(&key("down"));
    assert_eq!(plain_list.key(&key("ctrl+a")), None);
    assert_eq!(plain_list.key(&key("enter")), Some(Picked::Row(Some(0))));
    // A list shown again selects the row acted on, where it is now.
    let again = picker().scoping().on_row(2);
    assert_eq!(plain(again.lines((40, 24)))[5], "› claude-haiku-5-5");
}

#[test]
fn tab_ends_a_tabbing_list_where_it_is_even_with_no_row_shown() {
    let texts = ["gpt-6-luna", "gpt-6-terra", "claude-haiku-5-5"].map(String::from);
    let row = |index: usize, width: usize| text::clip(&texts[index], width);
    let picker = || Picker::search("Models", 10, haystacks(&texts), 0, None, "None", row);
    let tab = key("tab");
    let mut list = picker().tabbing();
    list.key(&Key::Text("gpt".into()));
    list.key(&key("down"));
    let spot = |query: &str, position, shown: Vec<usize>| Spot {
        query: query.into(),
        position,
        shown,
    };
    assert_eq!(
        list.key(&tab),
        Some(Picked::Tab(spot("gpt", 1, vec![0, 1])))
    );
    list.key(&Key::Text("zzz".into()));
    assert_eq!(list.key(&tab), Some(Picked::Tab(spot("gptzzz", 0, vec![]))));
    // Elsewhere Tab is typed into the query, as a space.
    let mut plain_list = picker();
    assert_eq!(plain_list.key(&tab), None);
    assert_eq!(plain_list.key(&key("escape")), Some(Picked::Row(None)));
}

#[test]
fn a_placing_list_ends_with_where_it_was_and_shows_there_again() {
    let texts = ["gpt-6-luna", "gpt-6-terra", "claude-haiku-5-5"].map(String::from);
    let row = |index: usize, width: usize| text::clip(&texts[index], width);
    let picker = || Picker::search("Models", 10, haystacks(&texts), 0, None, "None", row);
    let mut list = picker().placing();
    list.key(&Key::Text("gpt".into()));
    list.key(&key("down"));
    let Some(Picked::Placed(1, spot)) = list.key(&key("enter")) else {
        panic!("not placed");
    };
    assert_eq!((spot.query.as_str(), spot.position), ("gpt", 1));
    let again = picker().at(spot, None).on_row(1);
    let lines = plain(again.lines((40, 24)));
    assert_eq!(lines[2..], ["> gpt ", "  gpt-6-luna", "› gpt-6-terra"]);
    // Cancelling is still cancelling.
    let mut list = picker().placing();
    assert_eq!(list.key(&key("escape")), Some(Picked::Row(None)));
}

#[test]
fn session_keys_rename_and_delete_after_confirming_with_tree_lines_without_a_query() {
    let texts = ["root parser", "fork parser", "other"].map(String::from);
    let row = |index: usize, width: usize| text::clip(&texts[index], width);
    let picker = || {
        Picker::search("Resume", 10, haystacks(&texts), 0, Some(2), "None", row)
            .threaded(vec![String::new(), "   └─ ".into(), String::new()], row)
            .acting()
    };
    let shown = |picker: &Picker| plain(picker.lines((60, 24)));
    let mut list = picker();
    assert_eq!(
        shown(&list)[2..],
        ["› root parser", "     └─ fork parser", "  other ✓"]
    );
    assert_eq!(list.key(&key("down")), None);
    let place = |query: &str, position, shown: &[usize]| Spot {
        query: query.into(),
        position,
        shown: shown.to_vec(),
    };
    assert_eq!(
        list.key(&key("ctrl+r")),
        Some(Picked::Act(Act::Rename, 1, place("", 1, &[0, 1, 2])))
    );
    // Ctrl+D asks first; Escape takes the question back, and other keys wait for an answer.
    assert_eq!(list.key(&key("ctrl+d")), None);
    let asked = shown(&list);
    assert_eq!(
        asked[0],
        "Resume  Delete session? Enter confirm · Esc cancel"
    );
    for key in [key("down"), Key::Text("x".into()), key("ctrl+r")] {
        assert_eq!(list.key(&key), None);
    }
    assert_eq!(list.key(&key("escape")), None);
    assert_eq!(
        shown(&list)[0],
        "Resume  ↑↓ move · Enter select · Esc cancel"
    );
    assert_eq!(shown(&list)[3], "›    └─ fork parser");
    // A query shows the rows without their tree lines; the current row is not deleted.
    for key in [Key::Text("pars".into()), key("down"), key("ctrl+d")] {
        assert_eq!(list.key(&key), None);
    }
    assert_eq!(
        list.key(&key("enter")),
        Some(Picked::Act(Act::Delete, 1, place("pars", 1, &[0, 1])))
    );
    let mut current = picker();
    current.key(&key("up"));
    assert_eq!(current.key(&key("ctrl+d")), None);
    let refused = shown(&current);
    assert!(
        refused[0].ends_with("Cannot delete the currently active session"),
        "{refused:?}"
    );
    assert_eq!(current.key(&key("up")), None);
    assert_eq!(
        shown(&current)[0],
        "Resume  ↑↓ move · Enter select · Esc cancel"
    );
    // Shown again where it was, with what the key did; without `acting` the keys do nothing.
    let again = picker().at(
        place("pars", 5, &[]),
        Some(("Session deleted".into(), false)),
    );
    let lines = shown(&again);
    let unmatched = picker().at(place("zzz", 0, &[]), None);
    assert!(!unmatched.is_empty());
    assert_eq!(shown(&unmatched)[2], "  None");
    assert_eq!(lines[..2], ["Resume  Session deleted", "> pars "]);
    assert_eq!(lines[2..], ["  root parser", "› fork parser"]);
    let mut plain_list = Picker::search("Resume", 10, haystacks(&texts), 0, None, "None", row);
    assert_eq!(plain_list.key(&key("ctrl+r")), None);
    assert_eq!(plain_list.key(&key("ctrl+d")), None);
    assert_eq!(plain_list.key(&key("enter")), Some(Picked::Row(Some(0))));
}

#[test]
fn ctrl_backspace_deletes_a_word_of_the_query_else_the_session() {
    let texts = ["root parser", "fork parser", "other"].map(String::from);
    let row = |index: usize, width: usize| text::clip(&texts[index], width);
    let mut list =
        Picker::search("Resume", 10, haystacks(&texts), 0, Some(2), "None", row).acting();
    let shown = |picker: &Picker| plain(picker.lines((60, 24)));
    for key in [Key::Text("fork  pars".into()), key("ctrl+backspace")] {
        assert_eq!(list.key(&key), None);
    }
    assert_eq!(shown(&list)[1], "> fork   ");
    for key in [key("ctrl+backspace"), key("ctrl+backspace")] {
        assert_eq!(list.key(&key), None);
    }
    assert_eq!(shown(&list)[1], ">  ");
    assert_eq!(list.key(&key("ctrl+backspace")), None);
    assert_eq!(
        shown(&list)[0],
        "Resume  Delete session? Enter confirm · Esc cancel"
    );
    let mut plain_list = Picker::search("Resume", 10, haystacks(&texts), 0, None, "None", row);
    assert_eq!(plain_list.key(&key("ctrl+backspace")), None);
    assert_eq!(plain_list.key(&key("enter")), Some(Picked::Row(Some(0))));
}

#[test]
fn session_view_keys_end_the_list_where_it_is_and_a_query_can_keep_the_rows_order() {
    let texts = ["parser one", "other", "parse"].map(String::from);
    let row = |index: usize, width: usize| text::clip(&texts[index], width);
    let picker = || Picker::search("Resume", 10, haystacks(&texts), 0, None, "None", row);
    let place = |query: &str, position, shown: &[usize]| Spot {
        query: query.into(),
        position,
        shown: shown.to_vec(),
    };
    let mut list = picker().acting();
    list.key(&Key::Text("pars".into()));
    // Best first: `parse` is the shorter match.
    assert_eq!(list.spot(), place("pars", 0, &[2, 0]));
    for (key, toggle) in [
        (key("ctrl+s"), Toggle::Sort),
        (key("ctrl+n"), Toggle::Named),
        (key("ctrl+p"), Toggle::Paths),
    ] {
        let ended = Some(Picked::Toggle(toggle, place("pars", 0, &[2, 0])));
        assert_eq!(list.key(&key), ended);
    }
    // In order, the first row matching comes first.
    let mut ordered = picker().acting().in_order();
    ordered.key(&Key::Text("pars".into()));
    assert_eq!(ordered.spot(), place("pars", 0, &[0, 2]));
    // Elsewhere Ctrl+N moves down and the other keys do nothing.
    let mut plain_list = picker();
    for key in [key("ctrl+n"), key("ctrl+s"), key("ctrl+p")] {
        assert_eq!(plain_list.key(&key), None);
    }
    assert_eq!(plain_list.key(&key("enter")), Some(Picked::Row(Some(1))));
    // A session list without rows shows, saying so, for Ctrl+N to bring them back.
    let none = |_: usize, _: usize| String::new();
    let empty = || Picker::search("Resume", 10, Vec::new(), 0, None, "No named", none);
    assert!(empty().is_empty());
    let mut named = empty().acting();
    assert!(!named.is_empty());
    assert_eq!(plain(named.lines((60, 24)))[2], "  No named");
    assert_eq!(named.key(&key("enter")), None);
    let ended = Some(Picked::Toggle(Toggle::Named, place("", 0, &[])));
    assert_eq!(named.key(&key("ctrl+n")), ended);
}

#[test]
fn left_and_right_step_the_rows_that_step_also_with_a_query() {
    let texts = ["Look  tinted", "Theme  dark", "Banner  card"].map(String::from);
    let row = |index: usize, width: usize| text::clip(&texts[index], width);
    let mut list = Picker::search("Settings", 10, haystacks(&texts), 0, None, "None", row)
        .stepping(vec![true, false, true]);
    let place = |query: &str, position, shown: &[usize]| Spot {
        query: query.to_owned(),
        position,
        shown: shown.to_vec(),
    };
    assert_eq!(
        list.key(&key("left")),
        Some(Picked::Act(Act::Back, 0, place("", 0, &[0, 1, 2])))
    );
    list.key(&key("down"));
    assert_eq!(list.key(&key("right")), None, "the theme opens its list");
    for typed in "card".chars() {
        list.key(&Key::Text(typed.to_string()));
    }
    assert_eq!(
        list.key(&key("right")),
        Some(Picked::Act(Act::Forward, 2, place("card", 0, &[2])))
    );
    list.key(&key("backspace"));
    assert_eq!(list.key(&key("enter")), Some(Picked::Row(Some(2))));
}

#[test]
fn a_step_goes_round_the_ends_and_passes_over_what_is_not_usable() {
    assert_eq!(stepped(Some(0), 3, true, |_| true), Some(2));
    assert_eq!(stepped(Some(2), 3, false, |_| true), Some(0));
    assert_eq!(stepped(Some(0), 5, false, |index| index % 2 == 0), Some(2));
    assert_eq!(stepped(Some(4), 5, false, |index| index != 0), Some(1));
    assert_eq!(stepped(None, 3, false, |_| true), Some(0));
    assert_eq!(stepped(None, 3, true, |_| true), Some(2));
    assert_eq!(stepped(Some(0), 2, true, |index| index == 0), Some(0));
    assert_eq!(stepped(None, 0, true, |_| true), None);
}

#[test]
fn folded_rows_open_and_close_with_right_left_and_enter() {
    let texts = ["chain", "step two", "step one", "alone"].map(String::from);
    let row = |index: usize, width: usize| text::clip(&texts[index], width);
    let folds = [Fold::Open, Fold::In(0), Fold::In(0), Fold::None];
    let picker = || {
        Picker::search("Resume", 10, haystacks(&texts), 0, None, "None", row)
            .acting()
            .folding(folds.to_vec())
    };
    let place = |position, shown: &[usize]| Spot {
        query: String::new(),
        position,
        shown: shown.to_vec(),
    };
    let all = [0, 1, 2, 3];
    let mut list = picker();
    assert_eq!(list.key(&key("right")), None);
    assert_eq!(
        list.key(&key("left")),
        Some(Picked::Act(Act::Fold, 0, place(0, &all)))
    );
    assert_eq!(
        list.key(&key("enter")),
        Some(Picked::Act(Act::Fold, 0, place(0, &all)))
    );
    // A step closes its chain's row; Enter chooses it.
    list.key(&key("down"));
    assert_eq!(
        list.key(&key("left")),
        Some(Picked::Act(Act::Fold, 0, place(1, &all)))
    );
    assert_eq!(list.key(&key("enter")), Some(Picked::Row(Some(1))));
    let mut alone = picker().on_row(3);
    assert_eq!(alone.key(&key("left")), None);
    assert_eq!(alone.key(&key("enter")), Some(Picked::Row(Some(3))));
    let mut closed = Picker::search("Resume", 10, haystacks(&texts), 0, None, "None", row)
        .folding(vec![Fold::Closed, Fold::None, Fold::None, Fold::None]);
    assert_eq!(
        closed.key(&key("ctrl+x")),
        None,
        "only a session list takes Ctrl+X"
    );
    assert_eq!(
        closed.key(&key("right")),
        Some(Picked::Act(Act::Fold, 0, place(0, &all)))
    );
    // With a query typed, Left and Right leave the rows as they are, and Enter still opens.
    closed.key(&Key::Text("chain".into()));
    assert_eq!(closed.key(&key("right")), None);
    let typed = Spot {
        query: "chain".into(),
        position: 0,
        shown: vec![0],
    };
    assert_eq!(
        closed.key(&key("enter")),
        Some(Picked::Act(Act::Fold, 0, typed))
    );
    let mut session = picker();
    assert_eq!(
        session.key(&key("ctrl+x")),
        Some(Picked::Toggle(Toggle::Chains, place(0, &all)))
    );
}

#[test]
fn the_session_list_and_the_tree_put_their_selected_row_on_its_band() {
    let texts = ["root parser", "other"].map(String::from);
    let row = |index: usize, width: usize| text::clip(&texts[index], width);
    let picker = || Picker::search("Resume", 10, haystacks(&texts), 1, None, "None", row);
    let mark = Band::Selected.mark();
    let banded = |lines: Vec<String>| {
        let rows = super::super::selection::rows(&lines);
        let on = |(row, line): (usize, &super::super::selection::Line)| {
            (line.band == Some(Band::Selected)).then_some(row)
        };
        rows.iter().enumerate().filter_map(on).collect::<Vec<_>>()
    };
    assert_eq!(banded(picker().acting().lines((60, 24))), [3]);
    assert_eq!(banded(picker().lines((60, 24))), [] as [usize; 0]);
    // Also while it asks to delete the row.
    let mut list = picker().acting();
    list.key(&key("ctrl+d"));
    let asked = list.lines((60, 24));
    assert!(asked[3].starts_with(mark) && asked[3].contains("other"));
    let view = View::new(super::super::tree::sample(), false, Filter::Default);
    let tree = Picker::tree(view, 4, Some(6)).lines((80, 24));
    assert_eq!(banded(tree.clone()), [6]);
    assert!(text::printable(&tree[6]).starts_with("› │     • assistant"));
}

#[test]
fn the_tree_searches_filters_and_folds_and_returns_the_entry_chosen() {
    let view = View::new(super::super::tree::sample(), false, Filter::Default);
    let mut picker = Picker::tree(view, 4, Some(6));
    let text = |picker: &Picker| plain(picker.lines((80, 24)));
    let keys = "↑↓ move · ←→ page · Ctrl+←→ fold/branch · Enter go back · \
            Shift+S summarize · Shift+P summarize with prompt · Shift+L label · \
            Ctrl+D/T/U/L/A filters (Tab cycle) · Shift+T label time · Esc cancel";
    assert_eq!(tree_hint(), keys);
    assert_eq!(
        text(&picker),
        [
            "Session Tree  ↑↓ move · ←→ page · Ctrl+←→ fold/branch · Enter go back",
            "  Shift+S summarize · Shift+P summarize with prompt · Shift+L label",
            "  Ctrl+D/T/U/L/A filters (Tab cycle) · Shift+T label time · Esc cancel",
            ">  ",
            "  ├⊟ • user: add tests",
            "  │     • [bash: cargo test]",
            "› │     • assistant: tests pass",
            "  └⊟ user: other way",
            "  (6/8)",
        ]
    );
    assert!(picker.takes(&key("ctrl+o")) && picker.takes(&key("ctrl+t")));
    assert_eq!(picker.key(&key("ctrl+u")), None);
    assert_eq!(
        text(&picker)[4..],
        [
            "  • user: fix the bug",
            "› ├─ • user: add tests",
            "  └─ user: other way",
            "  (2/3) [user]"
        ]
    );
    // Through the labeled entries, none here, the selection stays on its entry.
    assert_eq!(picker.key(&key("ctrl+o")), None);
    assert_eq!(
        text(&picker)[3..],
        [">  ", "  No entries found", "  (0/0) [labeled]"]
    );
    assert_eq!(picker.key(&key("enter")), None);
    assert_eq!(picker.key(&key("ctrl+o")), None);
    assert_eq!(text(&picker).last().unwrap(), "  (5/9) [all]");
    assert_eq!(picker.key(&key("ctrl+d")), None);
    for key in ["o", "t", "h"] {
        assert_eq!(picker.key(&Key::Text(key.into())), None);
    }
    assert_eq!(
        text(&picker)[3..],
        ["> oth ", "› user: other way", "  (1/1)"]
    );
    // Escape clears the query, keeping the row; again, it cancels.
    assert_eq!(picker.key(&key("escape")), None);
    assert_eq!(text(&picker)[3], ">  ");
    assert_eq!(picker.key(&key("enter")), Some(Picked::Row(Some(7))));
    assert_eq!(picker.key(&key("alt+left")), None);
    assert_eq!(text(&picker).last().unwrap(), "  (7/7)");
    assert_eq!(picker.key(&key("left")), None);
    assert_eq!(picker.key(&key("enter")), Some(Picked::Row(Some(3))));
    assert_eq!(picker.key(&key("escape")), Some(Picked::Row(None)));
    let mut empty = Picker::tree(
        View::new(super::super::tree::sample(), false, Filter::Default),
        4,
        None,
    );
    for key in ["z", "z"] {
        empty.key(&Key::Text(key.into()));
    }
    assert_eq!(
        text(&empty)[3..],
        ["> zz ", "  No entries found", "  (0/0)"]
    );
    assert_eq!(empty.key(&key("enter")), None);
}

#[test]
fn enter_goes_back_and_shift_s_and_shift_p_go_back_with_a_summary() {
    let view = View::new(super::super::tree::sample(), false, Filter::Default);
    let mut picker = Picker::tree(view, 4, Some(6));
    assert_eq!(picker.key(&key("enter")), Some(Picked::Row(Some(6))));
    let summarize = |text: &str| Some(Picked::Summarize(6, text == "P"));
    assert_eq!(picker.key(&Key::Text("S".into())), summarize("S"));
    assert_eq!(picker.key(&Key::Text("P".into())), summarize("P"));
    let hint = plain(picker.lines((200, 24))).join("\n");
    for part in [
        "Enter go back",
        "Shift+S summarize",
        "Shift+P summarize with prompt",
    ] {
        assert!(hint.contains(part), "{part}: {hint}");
    }
}

#[test]
fn shift_l_asks_to_label_the_entry_and_the_list_shows_it_once_given() {
    let view = View::new(super::super::tree::sample(), false, Filter::Default);
    let mut picker = Picker::tree(view, 4, Some(6));
    let text = |picker: &Picker| plain(picker.lines((80, 24)));
    assert_eq!(picker.key(&Key::Text("L".into())), Some(Picked::Label(6)));
    assert_eq!(picker.tree_label(6), None);
    let label = Label {
        text: "green".into(),
        time: 0,
    };
    picker.relabel(6, Some(Some(label)), None);
    assert_eq!(picker.tree_label(6), Some("green"));
    assert_eq!(text(&picker)[6], "› │     • [green] assistant: tests pass");
    // Ctrl+L shows the labeled entries, and again the others.
    assert_eq!(picker.key(&key("ctrl+l")), None);
    assert_eq!(
        text(&picker)[3..],
        [
            ">  ",
            "› • [green] assistant: tests pass",
            "  (1/1) [labeled]"
        ]
    );
    assert_eq!(picker.key(&Key::Text("T".into())), None);
    assert_eq!(text(&picker)[5], "  (1/1) [labeled] [+label time]");
    assert_eq!(picker.key(&key("ctrl+l")), None);
    assert_eq!(text(&picker)[8], "  (6/8) [+label time]");
    // Taken away while the labeled entries show, the selection goes back to its entry after.
    picker.key(&key("ctrl+l"));
    picker.relabel(6, Some(None), None);
    assert_eq!(text(&picker)[5], "  (0/0) [labeled] [+label time]");
    assert_eq!(picker.key(&Key::Text("L".into())), None);
    picker.key(&key("ctrl+l"));
    assert_eq!(text(&picker)[8], "  (6/8) [+label time]");
    // A label that could not be saved is not shown; why shows until the next key.
    picker.relabel(
        6,
        None,
        Some(("Failed to save the label: full".into(), true)),
    );
    assert_eq!(
        text(&picker)[0],
        "Session Tree  Failed to save the label: full"
    );
    assert_eq!(picker.tree_label(6), None);
    picker.key(&key("up"));
    assert!(text(&picker)[0].starts_with("Session Tree  ↑↓ move"));
    // Lowercase is text, as in Scramjet.
    assert_eq!(picker.key(&Key::Text("l".into())), None);
    assert_eq!(text(&picker)[3], "> l ");
}

#[test]
fn typing_shows_the_matching_rows_best_first() {
    let texts = [
        "fix the parser",
        "write a haiku",
        "parser tests",
        "release notes",
    ]
    .map(String::from);
    let row = |index: usize, width: usize| text::clip(&texts[index], width);
    let mut list = List::searching(haystacks(&texts), 1, 10, "No matching rows");
    let shown = |list: &List| {
        plain(lines(
            ("Pick", HINT, style::MUTED),
            list,
            searched(list),
            None,
            (Some(0), None),
            (50, 24),
            &row,
        ))
    };
    assert_eq!(shown(&list)[1..3], [">  ", "  fix the parser ✓"]);
    assert_eq!(shown(&list)[3], "› write a haiku");
    for key in [Key::Text("pa".into()), Key::Text("rs".into())] {
        assert_eq!(list.key(&key), None);
    }
    assert_eq!(
        shown(&list),
        [
            "Pick  ↑↓ move · Enter select · Esc cancel",
            "> pars ",
            "› parser tests",
            "  fix the parser ✓"
        ]
    );
    assert_eq!(list.key(&key("down")), None);
    assert_eq!(list.key(&key("enter")), Some(Some(0)));
    // Nothing matches: Enter and the arrows do nothing, Escape still cancels.
    assert_eq!(list.key(&Key::Paste("\nzz".into())), None);
    assert_eq!(shown(&list)[1..], ["> pars zz ", "  No matching rows"]);
    for key in [key("enter"), key("up"), key("end")] {
        assert_eq!(list.key(&key), None);
    }
    for _ in 0..3 {
        assert_eq!(list.key(&key("backspace")), None);
    }
    assert_eq!(list.rows, [2, 0]);
    // Without a query every row is back, with the first selection.
    for _ in 0..4 {
        assert_eq!(list.key(&key("backspace")), None);
    }
    assert_eq!((&list.rows[..], list.selected), (&[0, 1, 2, 3][..], 1));
    assert_eq!(list.key(&key("backspace")), None);
    assert_eq!(list.key(&key("escape")), Some(None));
    // A query wider than the line shows its end.
    list.key(&Key::Text("a very long query".into()));
    let narrow = plain(lines(
        ("Pick", HINT, style::MUTED),
        &list,
        searched(&list),
        None,
        (None, None),
        (12, 24),
        &row,
    ));
    assert_eq!(narrow[3], "> ng query ");
}
