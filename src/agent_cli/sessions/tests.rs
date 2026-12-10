use super::*;
use std::path::PathBuf;

#[test]
fn resume_lines_cut_the_prompt_and_keep_its_count_and_age() {
    let ages = [
        0, 59, 60, 3599, 3600, 86399, 86400, 604800, 2592000, 31536000,
    ];
    let labels: Vec<_> = ages
        .map(|secs| age_label(Duration::from_secs(secs)))
        .to_vec();
    assert_eq!(
        labels,
        [
            "now", "now", "1m", "59m", "1h", "23h", "1d", "1w", "1mo", "1y"
        ]
    );
    let session = SessionInfo {
        path: PathBuf::new(),
        first_prompt: Some("Fix\tthe parser\nthen run the tests".into()),
        text: String::new(),
        name: None,
        item_count: 12,
        summary: None,
        outcome: None,
        modified: std::time::SystemTime::now() - Duration::from_secs(7200),
        parent: None,
        continues: None,
        root: None,
    };
    assert_eq!(
        session_line(&session, 30, None, false, false, None),
        "Fix the parser… (12 items, 2h)"
    );
    assert_eq!(
        session_line(&session, 80, None, false, false, None),
        "Fix the parser then run the tests (12 items, 2h)"
    );
    let named = SessionInfo {
        path: PathBuf::new(),
        first_prompt: session.first_prompt.clone(),
        text: String::new(),
        name: Some("Parser\nwork".into()),
        item_count: 12,
        summary: None,
        outcome: None,
        modified: session.modified,
        parent: None,
        continues: None,
        root: None,
    };
    let line = session_line(&named, 80, Some(style::SESSION_NAMED), false, false, None);
    assert_eq!(
        line,
        format!(
            "{}Parser work{} (12 items, 2h)",
            style::SESSION_NAMED,
            style::RESET
        )
    );
    let empty = SessionInfo {
        first_prompt: None,
        item_count: 1,
        ..session
    };
    assert_eq!(
        session_line(&empty, 80, None, false, false, None),
        "(no messages) (1 item, 2h)"
    );
    // The path after them, its start cut where the prompt would get fewer than 10 columns.
    let filed = SessionInfo {
        path: PathBuf::from("/nonexistent/sessions/project/1793-1.jsonl"),
        first_prompt: named.first_prompt,
        text: String::new(),
        name: None,
        item_count: 12,
        summary: None,
        outcome: None,
        modified: named.modified,
        parent: None,
        continues: None,
        root: None,
    };
    assert_eq!(
        session_line(&filed, 100, None, true, false, None),
        "Fix the parser then run the tests (12 items, 2h) /nonexistent/sessions/project/1793-1.jsonl"
    );
    assert_eq!(
        session_line(&filed, 50, None, true, false, None),
        "Fix the p… (12 items, 2h) …ns/project/1793-1.jsonl"
    );
    // Every folder's list names each session's project before the path.
    let elsewhere = SessionInfo {
        root: Some(PathBuf::from("/work/other")),
        ..filed
    };
    assert_eq!(
        session_line(&elsewhere, 100, None, false, true, None),
        "Fix the parser then run the tests (12 items, 2h) /work/other"
    );
    assert_eq!(
        session_line(&elsewhere, 60, None, true, true, None),
        "Fix the p… (12 items, 2h) /work/other …/project/1793-1.jsonl"
    );
}

#[test]
fn forks_are_threaded_under_the_sessions_they_came_from() {
    let path = |name: &str| PathBuf::from(format!("/nonexistent/{name}.jsonl"));
    // Newest first: X and Y name each other, and G's parent is not listed.
    let sessions = [
        ("A", None),
        ("B", Some("D")),
        ("C", Some("A")),
        ("D", None),
        ("E", Some("B")),
        ("F", Some("A")),
        ("G", Some("gone")),
        ("X", Some("Y")),
        ("Y", Some("X")),
    ]
    .map(|(name, parent)| SessionInfo {
        path: path(name),
        first_prompt: None,
        text: String::new(),
        name: Some(name.into()),
        item_count: 1,
        summary: None,
        outcome: None,
        modified: std::time::SystemTime::now(),
        parent: parent.map(path),
        continues: None,
        root: None,
    });
    let rows: Vec<String> = (listed(sessions.into(), Sort::Threaded, Chains::Flat, &[])
        .into_iter())
    .map(|row| format!("{}{}", row.tree, row.session.name.unwrap()))
    .collect();
    assert_eq!(
        rows,
        [
            "A",
            "   ├─ C",
            "   └─ F",
            "D",
            "   └─ B",
            "      └─ E",
            "G",
            "X",
            "   └─ Y"
        ]
    );
    // Deeper levels continue the line of a parent with siblings after it.
    let deep = [
        ("R", None),
        ("P", Some("R")),
        ("Q", Some("R")),
        ("K", Some("P")),
    ]
    .map(|(name, parent)| SessionInfo {
        path: path(name),
        first_prompt: None,
        text: String::new(),
        name: Some(name.into()),
        item_count: 1,
        summary: None,
        outcome: None,
        modified: std::time::SystemTime::now(),
        parent: parent.map(path),
        continues: None,
        root: None,
    });
    let rows: Vec<String> = (listed(deep.into(), Sort::Threaded, Chains::Flat, &[]).into_iter())
        .map(|row| format!("{}{}", row.tree, row.session.name.unwrap()))
        .collect();
    assert_eq!(rows, ["R", "   ├─ P", "   │  └─ K", "   └─ Q"]);
}

#[test]
fn chains_show_flat_threaded_or_folded_each_step_by_its_summary() {
    let path = |name: &str| PathBuf::from(format!("/nonexistent/{name}.jsonl"));
    // Newest first: C1, C2 and C3 are a chain, F a fork of C1; C1 never completed.
    let sessions = || {
        [
            ("C3", None, Some("C2")),
            ("X", None, None),
            ("C2", None, Some("C1")),
            ("F", Some("C1"), None),
            ("C1", None, None),
            ("Y", None, None),
        ]
        .map(
            |(name, parent, continues): (&str, Option<&str>, Option<&str>)| {
                let chained = name.starts_with('C');
                SessionInfo {
                    path: path(name),
                    first_prompt: Some(if chained { "/rs:loop" } else { name }.to_owned()),
                    text: name.to_owned(),
                    name: None,
                    item_count: 1,
                    summary: (chained && name != "C1").then(|| format!("{name} done")),
                    outcome: None,
                    modified: std::time::SystemTime::now(),
                    parent: parent.map(path),
                    continues: continues.map(path),
                    root: None,
                }
            },
        )
        .to_vec()
    };
    let rows = |sort, chains, open: &[PathBuf]| -> Vec<(String, select::Fold)> {
        (listed(sessions(), sort, chains, open).into_iter())
            .map(|row| {
                let line = session_line(&row.session, 80, None, false, false, row.chain.as_deref());
                let line = line
                    .replace(", 1 item, now)", ")")
                    .replace(" (1 item, now)", "");
                (format!("{}{line}", row.tree), row.fold)
            })
            .collect()
    };
    let lines = |rows: Vec<(String, select::Fold)>| -> Vec<String> {
        rows.into_iter().map(|(line, _)| line).collect()
    };
    assert_eq!(
        lines(rows(Sort::Threaded, Chains::Flat, &[])),
        [
            "C3 done (chain 3/3)",
            "X",
            "C2 done (chain 2/3)",
            "/rs:loop (chain 1/3)",
            "   └─ F",
            "Y"
        ]
    );
    // A threaded chain is where its newest step is.
    assert_eq!(
        lines(rows(Sort::Threaded, Chains::Threaded, &[])),
        [
            "/rs:loop (chain 1/3)",
            "   ├─ C2 done (chain 2/3)",
            "   │  └─ C3 done (chain 3/3)",
            "   └─ F",
            "X",
            "Y"
        ]
    );
    // Folded: the chain's row is its newest step, the forks of its steps under it.
    use select::Fold;
    assert_eq!(
        rows(Sort::Threaded, Chains::Folded, &[]),
        [
            ("C3 done (chain of 3)".to_owned(), Fold::Closed),
            ("   └─ F".to_owned(), Fold::None),
            ("X".to_owned(), Fold::None),
            ("Y".to_owned(), Fold::None),
        ]
    );
    assert_eq!(
        rows(Sort::Threaded, Chains::Folded, &[path("C1")]),
        [
            ("C3 done (chain of 3)".to_owned(), Fold::Open),
            ("   ├─ C3 done (chain 3/3)".to_owned(), Fold::In(0)),
            ("   ├─ C2 done (chain 2/3)".to_owned(), Fold::In(0)),
            ("   └─ /rs:loop (chain 1/3)".to_owned(), Fold::In(0)),
            ("      └─ F".to_owned(), Fold::None),
            ("X".to_owned(), Fold::None),
            ("Y".to_owned(), Fold::None),
        ]
    );
    // Other orders keep only the chains' lines.
    assert_eq!(
        lines(rows(Sort::Recent, Chains::Folded, &[path("C1")])),
        [
            "C3 done (chain of 3)",
            "   ├─ C3 done (chain 3/3)",
            "   ├─ C2 done (chain 2/3)",
            "   └─ /rs:loop (chain 1/3)",
            "X",
            "F",
            "Y"
        ]
    );
    assert_eq!(
        lines(rows(Sort::Recent, Chains::Flat, &[])),
        [
            "C3 done (chain 3/3)",
            "X",
            "C2 done (chain 2/3)",
            "F",
            "/rs:loop (chain 1/3)",
            "Y"
        ]
    );
    // A chain's row is found by any step's text, and holds the current session when closed.
    let folded = listed(sessions(), Sort::Threaded, Chains::Folded, &[]);
    assert!(folded[0].holds(|path| path.ends_with("C1.jsonl")));
    assert_eq!(folded[0].key(), (path("C1"), true));
    let texts = searched(&folded);
    use crate::agent_cli::fuzzy::{filter, parse};
    assert_eq!(filter(&parse("C2"), &texts), [0]);
    let opened = listed(sessions(), Sort::Threaded, Chains::Folded, &[path("C1")]);
    assert!(!opened[0].holds(|path| path.ends_with("C1.jsonl")));
    assert!(opened[3].holds(|path| path.ends_with("C1.jsonl")));
}

#[test]
fn sessions_matching_equally_are_found_newest_first() {
    let now = std::time::SystemTime::now();
    let session = |name: &str, parent: Option<&str>, age: u64| SessionInfo {
        path: PathBuf::from(format!("/nonexistent/{name}.jsonl")),
        first_prompt: None,
        text: "fix the parser".into(),
        name: None,
        item_count: 1,
        summary: None,
        outcome: None,
        modified: now - Duration::from_secs(age),
        parent: parent.map(|parent| PathBuf::from(format!("/nonexistent/{parent}.jsonl"))),
        continues: None,
        root: None,
    };
    // The fork, the newest, is threaded under its parent but found before it.
    let sessions = listed(
        vec![
            session("aaaa", None, 10),
            session("bbbb", None, 20),
            session("cccc", Some("bbbb"), 5),
        ],
        Sort::Threaded,
        Chains::Flat,
        &[],
    );
    let ids = |rows: Vec<usize>| -> Vec<String> {
        (rows.into_iter())
            .map(|at| {
                sessions[at]
                    .session
                    .path
                    .file_stem()
                    .unwrap()
                    .display()
                    .to_string()
            })
            .collect()
    };
    let texts = searched(&sessions);
    assert_eq!(ids((0..3).collect()), ["aaaa", "bbbb", "cccc"]);
    use crate::agent_cli::fuzzy::{filter, parse};
    let found = filter(&parse("parser"), &texts);
    assert_eq!(ids(found), ["cccc", "aaaa", "bbbb"]);
}
