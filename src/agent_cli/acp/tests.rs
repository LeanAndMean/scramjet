use super::*;

#[test]
fn the_log_drops_its_oldest_messages_past_its_limit_and_says_so() {
    let (out, mut log) = (Out::default(), Log::new(true));
    for n in 0..5 {
        log.notify(&out, "test", json!({"text": "x".repeat(100), "n": n}));
        // Room for two messages.
        log.limit = 2 * log.held[0].2;
    }
    let held: Vec<u64> = log.held.iter().map(|(seq, ..)| *seq).collect();
    assert_eq!(held, [4, 5]);
    assert_eq!(
        log.held[0].1["params"]["_meta"]["io.github.leanandmean.scramjet"]["seq"],
        4
    );
    assert_eq!(log.events(3)["complete"], true);
    assert_eq!(log.events(2)["complete"], false);
    assert_eq!(log.events(4)["events"].as_array().unwrap().len(), 1);
    log.turn_starts();
    assert_eq!(log.events(5)["complete"], true);
    assert_eq!(log.events(4)["complete"], false);
}

#[test]
fn a_listed_session_says_where_its_title_came_from_how_it_ended_and_its_forks_parent() {
    let mut session = scramjet::agent::SessionInfo {
        path: PathBuf::from("/s/2-1.jsonl"),
        first_prompt: Some("Fix it\nplease".into()),
        text: String::new(),
        name: Some("Parser work".into()),
        item_count: 7,
        summary: Some("Fixed the parser.".into()),
        outcome: Some("All tests pass.".into()),
        modified: std::time::UNIX_EPOCH,
        parent: Some(PathBuf::from("/s/1-1.jsonl")),
        continues: None,
        root: Some(PathBuf::from("/work")),
    };
    let listed = listed_session(&session).unwrap();
    assert_eq!(listed["title"], "Parser work");
    assert_eq!(
        listed["_meta"]["io.github.leanandmean.scramjet"],
        json!({"path": "/s/2-1.jsonl", "named": true, "itemCount": 7,
            "outcome": "All tests pass.", "summary": "Fixed the parser.", "forkedFrom": "1-1"})
    );
    (session.name, session.summary, session.outcome) = (None, None, None);
    (session.parent, session.continues) = (None, Some(PathBuf::from("/s/1-1.jsonl")));
    let listed = listed_session(&session).unwrap();
    assert_eq!(listed["title"], "Fix it");
    assert_eq!(
        listed["_meta"]["io.github.leanandmean.scramjet"],
        json!({"path": "/s/2-1.jsonl", "named": false, "itemCount": 7, "parentSession": "1-1"})
    );
}
