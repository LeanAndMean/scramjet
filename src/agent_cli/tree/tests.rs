use super::*;

fn entry(line: usize, parent: Option<usize>, text: &str, active: bool) -> TreeEntry {
    TreeEntry {
        line,
        parent,
        item: TreeItem::Prompt(text.into()),
        active,
        label: None,
    }
}

fn texts(view: &View) -> Vec<String> {
    view.rows().iter().map(|(_, text)| text.clone()).collect()
}

fn shown(tree: SessionTree) -> Vec<String> {
    texts(&View::new(tree, false, Filter::Default))
}

#[test]
fn branches_indent_under_connectors_with_the_active_one_first() {
    // a → b → {c → d → {e, f}, g → h}, with the leaf at e.
    let tree = SessionTree {
        entries: vec![
            entry(1, None, "a", true),
            entry(2, Some(1), "b", true),
            entry(3, Some(2), "g", false),
            entry(4, Some(3), "h", false),
            entry(5, Some(2), "c", true),
            entry(6, Some(5), "d", true),
            entry(7, Some(6), "f", false),
            entry(8, Some(6), "e", true),
        ],
        current: Some(8),
    };
    let view = View::new(tree, false, Filter::Default);
    assert_eq!(
        texts(&view),
        [
            "• user: a",
            "• user: b",
            "├⊟ • user: c",
            "│     • user: d",
            "│     ├─ • user: e",
            "│     └─ user: f",
            "└⊟ user: g",
            "      user: h",
        ]
    );
    assert_eq!(view.row_of(view.current()), 4);
    assert_eq!(view.rows()[4].0, 7);
}

#[test]
fn filters_and_a_query_choose_the_entries_hanging_each_from_its_nearest_shown_ancestor() {
    let mut view = View::new(sample(), false, Filter::Default);
    let default = [
        "• user: fix the bug",
        "• [read: src/a.rs]",
        "• assistant: done",
        "├⊟ • user: add tests",
        "│     • [bash: cargo test]",
        "│     • assistant: tests pass",
        "└⊟ user: other way",
        "      assistant: ok",
    ];
    assert_eq!(texts(&view), default);
    assert_eq!((view.row_of(view.current()), view.status()), (5, "".into()));
    view.toggle(Filter::UserOnly);
    assert_eq!(
        texts(&view),
        [
            "• user: fix the bug",
            "├─ • user: add tests",
            "└─ user: other way"
        ]
    );
    // The current entry is hidden: its nearest shown ancestor stands for it.
    assert_eq!(
        (view.row_of(view.current()), view.status()),
        (1, " [user]".into())
    );
    view.toggle(Filter::UserOnly);
    assert_eq!(texts(&view), default);
    view.toggle(Filter::NoTools);
    assert_eq!(
        texts(&view),
        [
            "• user: fix the bug",
            "• assistant: done",
            "├⊟ • user: add tests",
            "│     • assistant: tests pass",
            "└⊟ user: other way",
            "      assistant: ok",
        ]
    );
    view.cycle(true);
    assert_eq!(view.status(), " [user]");
    view.cycle(true);
    assert_eq!(view.status(), " [labeled]");
    assert!(texts(&view).is_empty());
    view.cycle(true);
    assert_eq!(view.status(), " [all]");
    assert_eq!(texts(&view)[..2], ["• [model: a]", "• user: fix the bug"]);
    view.cycle(true);
    assert_eq!(texts(&view), default);
    view.cycle(false);
    assert_eq!(view.status(), " [all]");
    view.toggle(Filter::Default);
    // Every word, in any case, in what each entry says or is.
    view.set_query("TEST".into());
    assert_eq!(
        texts(&view),
        [
            "• user: add tests",
            "• [bash: cargo test]",
            "• assistant: tests pass"
        ]
    );
    view.set_query("assistant way".into());
    assert!(texts(&view).is_empty());
    assert_eq!(view.row_of(None), 0);
    view.set_query("user way".into());
    assert_eq!(texts(&view), ["user: other way"]);
}

#[test]
fn labels_show_before_their_entries_which_their_filter_and_a_query_choose() {
    let label = |text: &str, time| {
        Some(Label {
            text: text.into(),
            time,
        })
    };
    let mut tree = sample();
    tree.entries[4].label = label("checkpoint", 0);
    let mut view = View::new(tree, false, Filter::Labeled);
    assert_eq!(texts(&view), ["• [checkpoint] user: add tests"]);
    assert_eq!(
        (view.status(), view.label(4)),
        (" [labeled]".into(), Some("checkpoint"))
    );
    view.set_label(7, label("other\nway", 0));
    assert_eq!(
        texts(&view),
        [
            "• [checkpoint] user: add tests",
            "[other way] user: other way"
        ]
    );
    view.set_label(4, None);
    assert_eq!(texts(&view), ["[other way] user: other way"]);
    assert_eq!(view.label(4), None);
    // A query looks in labels too.
    view.toggle(Filter::Labeled);
    view.set_query("OTHER WAY".into());
    assert_eq!(texts(&view), ["[other way] user: other way"]);
    view.set_query("other assistant".into());
    assert!(texts(&view).is_empty());
    // Shift+T shows when each was given.
    view.set_query(String::new());
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    view.set_label(7, label("now", now.unwrap().as_millis() as u64));
    view.toggle_times();
    assert_eq!(view.status(), " [+label time]");
    let row = &texts(&view)[6];
    let time = row.strip_prefix("└⊟ [now] ").unwrap();
    let (clock, rest) = time.split_at(6);
    assert_eq!(rest, "user: other way");
    assert!(clock.as_bytes()[2] == b':' && clock.ends_with(' '), "{row}");
    view.toggle_times();
    assert_eq!(texts(&view)[6], "└⊟ [now] user: other way");
}

#[test]
fn a_label_s_time_is_the_time_today_else_with_the_day_and_another_year() {
    let now = (2026, 11, 4, 18, 30);
    assert_eq!(clock_at((2026, 11, 4, 9, 5), now), "09:05");
    assert_eq!(clock_at((2026, 3, 14, 23, 59), now), "3/14 23:59");
    assert_eq!(clock_at((2005, 12, 31, 0, 0), now), "05/12/31 00:00");
    assert!(local(0).is_some());
}

#[test]
fn a_branch_folds_and_the_keys_jump_between_branch_starts() {
    let mut view = View::new(sample(), false, Filter::Default);
    // From a branch's last entry up to where it starts, then down to the next branch.
    assert_eq!(view.fold_or_up(5), 3);
    assert_eq!(view.unfold_or_down(0), 3);
    assert_eq!(view.unfold_or_down(4), 5);
    assert_eq!(view.fold_or_up(3), 3);
    assert_eq!(
        texts(&view),
        [
            "• user: fix the bug",
            "• [read: src/a.rs]",
            "• assistant: done",
            "├⊞ • user: add tests",
            "└⊟ user: other way",
            "      assistant: ok",
        ]
    );
    // A folded branch is not folded again: the key goes up, here to the root.
    assert_eq!(view.fold_or_up(3), 0);
    assert_eq!(view.unfold_or_down(3), 3);
    assert_eq!(texts(&view).len(), 8);
    assert_eq!(view.fold_or_up(0), 0);
    assert_eq!(texts(&view), ["⊞ • user: fix the bug"]);
    // A filter or a query unfolds every branch.
    view.toggle(Filter::NoTools);
    assert_eq!(texts(&view).len(), 6);
}

#[test]
fn a_chain_stays_in_one_column_and_several_roots_have_no_connector() {
    let chain = SessionTree {
        entries: vec![entry(1, None, "a", true), entry(2, Some(1), "b", true)],
        current: Some(2),
    };
    assert_eq!(shown(chain), ["• user: a", "• user: b"]);
    let roots = SessionTree {
        entries: vec![
            entry(1, None, "old", false),
            entry(2, Some(1), "reply", false),
            entry(4, None, "new", true),
        ],
        current: Some(4),
    };
    assert_eq!(shown(roots), ["• user: new", "user: old", "   user: reply"]);
}

#[test]
fn rows_are_colored_as_scramjets_tree() {
    let item = |line, parent, item, active| TreeEntry {
        line,
        parent,
        item,
        active,
        label: None,
    };
    let mut labeled = item(2, Some(1), TreeItem::Reply("b".into()), true);
    labeled.label = Some(Label {
        text: "x".into(),
        time: 0,
    });
    let tree = SessionTree {
        entries: vec![
            item(1, None, TreeItem::Prompt("a".into()), true),
            labeled,
            item(3, Some(1), TreeItem::Stopped(Some("boom".into())), false),
            item(4, Some(2), TreeItem::BranchSummary("went".into()), true),
            item(5, Some(4), TreeItem::Compaction(Some(2000)), true),
            item(6, Some(5), TreeItem::Model("m".into()), true),
        ],
        current: Some(6),
    };
    let shown = texts(&View::new(tree, true, Filter::Default));
    let (lines, path, error) = ("\x1b[2m", "\x1b[36m• \x1b[0m", "\x1b[31mboom\x1b[0m");
    let (assistant, end) = ("\x1b[32massistant: \x1b[0m", "\x1b[0m");
    assert_eq!(
        shown,
        [
            format!("{path}\x1b[36muser: {end}a"),
            format!("{lines}├⊟ {end}{path}\x1b[33m[x] {end}{assistant}b"),
            format!("{lines}│     {end}{path}\x1b[33m[branch summary]: {end}went"),
            format!("{lines}│     {end}{path}\x1b[36m[compaction: 2k tokens]{end}"),
            format!("{lines}│     {end}{path}{lines}[model: m]{end}"),
            format!("{lines}└─ {end}{assistant}{error}"),
        ]
    );
}

#[test]
fn labels_are_one_line_and_long_commands_shortened() {
    let plain = |_: Style, text: &str| text.to_owned();
    let label = |item| label(&item, &plain);
    assert_eq!(
        label(TreeItem::Reply("two\nlines".into())),
        "assistant: two lines"
    );
    assert_eq!(
        label(TreeItem::Tool("read".into(), "src/a.rs:3-4".into())),
        "[read: src/a.rs:3-4]"
    );
    assert_eq!(
        label(TreeItem::Tool(
            "bash".into(),
            format!("echo {}\nls", "x".repeat(60))
        )),
        format!("[bash: echo {}...]", "x".repeat(45))
    );
    assert_eq!(
        label(TreeItem::Compaction(Some(52_600))),
        "[compaction: 53k tokens]"
    );
    assert_eq!(label(TreeItem::Compaction(None)), "[compaction]");
    assert_eq!(
        label(TreeItem::BranchSummary("Went\nthere".into())),
        "[branch summary]: Went there"
    );
    assert_eq!(label(TreeItem::Command("ls".into())), "[bash]: ls");
    assert_eq!(label(TreeItem::Stopped(None)), "assistant: (aborted)");
    assert_eq!(
        label(TreeItem::Stopped(Some(format!(
            "provider:\n{}",
            "x".repeat(90)
        )))),
        format!("assistant: provider: {}", "x".repeat(70))
    );
    assert_eq!(
        label(TreeItem::Prompt("a\u{202e}b".into())),
        "user: a\\u{202e}b"
    );
}
