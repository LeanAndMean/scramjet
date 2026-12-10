use super::*;
use scramjet::agent::context::Category;

fn breakdown(reported: bool, window: Option<u64>) -> Breakdown {
    Breakdown {
        model: "claude-haiku-5-5".to_owned(),
        window,
        used: 30_000,
        reported,
        reserve: window.map(|_| 16_384),
        categories: vec![
            Category {
                name: "System prompt",
                tokens: 4_000,
                items: vec![
                    ("Opening".into(), 1_500),
                    ("Scramjet's directives".into(), 2_500),
                ],
            },
            Category {
                name: "Messages",
                tokens: 26_000,
                items: vec![("Prompts and summaries".into(), 26_000)],
            },
        ],
    }
}

#[test]
fn the_report_shows_each_part_s_share_of_the_window_then_free_space_and_the_reserve() {
    assert_eq!(
        report(&breakdown(true, Some(200_000)), false),
        "claude-haiku-5-5: 30k of 200k tokens (15.0%)
Estimated: each part's size from its text, scaled to the 30,000 tokens the last response reported.

  System prompt       4.0k    2.0%
  Messages             26k   13.0%
  Free space          154k   76.8%
  Compaction reserve   16k    8.2%
"
    );
    let details = report(&breakdown(false, Some(200_000)), true);
    assert!(details.contains("no response has reported"), "{details}");
    assert!(
        details.contains("\n    Scramjet's directives  2.5k    1.2%\n"),
        "{details}"
    );
    let unknown = report(&breakdown(true, None), true);
    assert!(unknown.starts_with("claude-haiku-5-5: 30k tokens; its window is not known\n"));
    assert!(
        unknown.contains("\n  Messages                  26k\n"),
        "{unknown}"
    );
    assert!(!unknown.contains("Free space"));
}
