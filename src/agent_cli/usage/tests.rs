use super::*;
use crate::agent_cli::keys::{Code, Key, Press};
use crate::agent_cli::report::Took;
use scramjet::agent::usage::Summary;

fn response(at: u64, model: &str, cost: Option<f64>, session: usize) -> Response {
    Response {
        at,
        model: model.to_owned(),
        input: 100,
        output: 50,
        cache_read: 300,
        cache_write: 0,
        cost,
        first_output_ms: Some(1500),
        duration_ms: Some(2000),
        session,
    }
}

const NOW: u64 = 1_794_000_000_000;

fn history() -> History {
    let now = NOW;
    History {
        responses: vec![
            response(now - 40 * DAY, "a/old", Some(9.0), 0),
            response(now - 3 * DAY, "a/one", Some(1.0), 0),
            Response {
                first_output_ms: Some(3500),
                duration_ms: Some(1000),
                ..response(now - 1000, "a/one", Some(2.0), 1)
            },
            Response {
                first_output_ms: None,
                duration_ms: None,
                ..response(now - 500, "sub", None, 1)
            },
        ],
        files: vec!["/s/p/1.jsonl".into(), "/s/p/2.jsonl".into()],
        summaries: vec![
            Summary {
                root: Some("/home/me/scramjet-rs".into()),
                title: Some("/rs:loop".into()),
            },
            Summary::default(),
        ],
        unreadable: Vec::new(),
        quotas: Vec::new(),
    }
}

fn plain(text: &str) -> String {
    super::super::text::plain(&style::themed(text, false))
}

#[test]
fn the_details_add_up_sessions_days_and_models() {
    let (now, history) = (NOW, history());
    let report = details(
        &history,
        Path::new("/s"),
        Path::new("/s/p/2.jsonl"),
        "b/new",
        now,
        None,
    );
    let report = plain(&report);
    let lines: Vec<&str> = report.lines().map(str::trim_end).collect();
    let day = |back: u64| date(now - back * DAY, now);
    assert_eq!(
        lines[..11],
        [
            "Usage · All · details",
            "",
            "                Requests    Input   Output  Cached       Cost",
            "This session           2      800      100     75%    $2.00+?",
            "Last hour              2      800      100     75%    $2.00+?",
            "Last 5 hours           2      800      100     75%    $2.00+?",
            "Today                  2      800      100     75%    $2.00+?",
            "Last 7 days            3     1.2k      150     75%    $3.00+?",
            "Last 30 days           3     1.2k      150     75%    $3.00+?",
            "All                    4     1.6k      200     75%   $12.00+?",
            "",
        ]
    );
    assert_eq!(lines[11], "Last 14 days");
    assert_eq!(
        lines[12],
        format!("{:<8}      $1.00         1 {}", day(3), "█".repeat(10))
    );
    assert_eq!(
        lines[13],
        format!("{:<8}    $2.00+?         2 {}", day(0), "█".repeat(20))
    );
    let providers = (lines.iter())
        .position(|line| *line == "Providers, last 30 days")
        .unwrap();
    assert_eq!(lines[15], "Last 12 weeks, from Mondays");
    assert_eq!(
        lines[providers - 2],
        "Bars: cost by provider: █ a  ▓ unknown"
    );
    assert_eq!(
        lines[providers..],
        [
            "Providers, last 30 days",
            "Provider  Requests    Input   Output  Cached       Cost",
            "b                0        0        0       -      $0.00",
            "a                2      800      100     75%      $3.00",
            "unknown          1      400       50     75%         $?",
            "",
            "Models, last 30 days",
            "Model  Requests    Input   Output  Cached       Cost",
            "a/one         2      800      100     75%      $3.00",
            "sub           1      400       50     75%         $?",
            "",
            "Speed, last 30 days",
            "Model   Timed First output     p90         Rate         p10",
            "a/one       2         1.5s    3.5s      25tok/s     25tok/s",
            "",
            "Sessions by tokens, last 30 days",
            "Tokens          Sessions       Cost",
            &format!("Under 10k              2    $3.00+? {}", "█".repeat(20)),
            "",
            "Costliest sessions, last 30 days",
            "Started   Requests   Tokens       Cost  Project           Session",
            &format!(
                "{:<8}         2      900    $2.00+?  ?                 (no prompt) (this one)",
                day(0)
            ),
            &format!(
                "{:<8}         1      450      $1.00  scramjet-rs       /rs:loop",
                day(40)
            ),
            "",
            lines[lines.len() - 1],
        ]
    );
    assert!(
        lines[lines.len() - 1].starts_with("From 2 session files in /s, since "),
        "{}",
        lines[lines.len() - 1]
    );
}

#[test]
fn sessions_are_counted_by_their_tokens_from_the_smallest_size_to_the_largest() {
    let session = |tokens: u64, cost: Option<f64>| {
        let response = Response {
            input: tokens,
            output: 0,
            cache_read: 0,
            ..response(NOW, "a/m", cost, 0)
        };
        Totals::of([&response].into_iter())
    };
    let sessions: Vec<(String, Totals)> = [
        (20_000, Some(0.5)),
        (99_999, Some(1.0)),
        (100_000, None),
        (5_000_000, Some(4.0)),
        (40_000, Some(0.25)),
        (60_000, Some(0.25)),
        (70_000, Some(0.25)),
        (80_000, Some(0.25)),
        (90_000, Some(0.25)),
        (95_000, Some(0.25)),
        (96_000, Some(0.25)),
        (97_000, Some(0.25)),
        (98_000, Some(0.25)),
        (98_500, Some(0.25)),
        (98_600, Some(0.25)),
        (98_700, Some(0.25)),
        (98_800, Some(0.25)),
        (98_900, Some(0.25)),
        (98_950, Some(0.25)),
        (98_990, Some(0.25)),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (tokens, cost))| (index.to_string(), session(tokens, cost)))
    .collect();
    let text = plain(&sizes(&sessions));
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    assert_eq!(
        lines,
        [
            "Tokens          Sessions       Cost",
            &format!("10k to 100k           18      $5.50 {}", "█".repeat(20)),
            "100k to 1M             1         $? █",
            "1M to 10M              1      $4.00 █",
        ]
    );

    let one = [("0".to_owned(), session(10_000_000, Some(1.0)))];
    let text = plain(&sizes(&one));
    assert!(
        text.ends_with("10M and more           1      $1.00 ████████████████████\n"),
        "{text}"
    );
}

#[test]
fn dates_count_days_from_1970_and_weeks_from_mondays() {
    assert_eq!(civil_days(1970, 1, 1), 0);
    assert_eq!(civil_days(2026, 11, 7), 20_764);
    assert_eq!(civil_date(20_764), (2026, 11, 7));
    assert_eq!(civil_date(civil_days(2000, 2, 29)), (2000, 2, 29));
    assert_eq!(civil_date(-1), (1969, 12, 31));
    assert_eq!(monday(4), 4);
    assert_eq!(monday(10), 4);
    assert_eq!(monday(3), -3);
    assert_eq!(civil_date(monday(20_764)), (2026, 11, 2));
}

#[test]
fn bars_split_by_model_and_count_tokens_where_nothing_is_priced() {
    let today = local_day(NOW).unwrap();
    let week_ago = NOW - 7 * DAY;
    let mut responses: Vec<Response> = (1..=5)
        .map(|cost| response(NOW, &format!("a/m{cost}"), Some(cost as f64), 0))
        .collect();
    responses.push(response(week_ago, "a/m5", Some(15.0), 0));
    let all: Vec<&Response> = responses.iter().collect();
    let text = plain(&charts(&all, NOW, false));
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    let earlier = day_label(local_day(week_ago).unwrap(), NOW);
    let this_week = day_label(monday(today), NOW);
    let last_week = day_label(monday(local_day(week_ago).unwrap()), NOW);
    let split = "█".repeat(7) + &"▓".repeat(5) + &"▒".repeat(4) + &"░".repeat(4);
    assert_eq!(
        lines,
        [
            "",
            "Last 14 days",
            &format!("{earlier:<8}     $15.00         1 {}", "█".repeat(20)),
            &format!("{:<8}     $15.00         5 {split}", day_label(today, NOW)),
            "",
            "Last 12 weeks, from Mondays",
            &format!("{last_week:<8}     $15.00         1 {}", "█".repeat(20)),
            &format!("{this_week:<8}     $15.00         5 {split}"),
            "Bars: cost by model: █ a/m5  ▓ a/m4  ▒ a/m3  ░ others",
        ]
    );

    let unpriced = [
        response(NOW, "c/big", None, 0),
        Response {
            input: 0,
            cache_read: 0,
            output: 150,
            ..response(NOW, "c/small", None, 0)
        },
    ];
    let all: Vec<&Response> = unpriced.iter().collect();
    let text = plain(&charts(&all, NOW, false));
    let half = "█".repeat(15) + &"▓".repeat(5);
    assert!(text.contains(&format!("$?         2 {half}\n")), "{text}");
    assert!(
        text.ends_with("Bars: tokens by model: █ c/big  ▓ c/small\n"),
        "{text}"
    );
}

#[test]
fn a_providers_details_count_only_its_responses() {
    let (now, history) = (NOW, history());
    let current = Path::new("/s/p/2.jsonl");
    let report = details(&history, Path::new("/s"), current, "a/one", now, Some("a"));
    let report = plain(&report);
    let lines: Vec<&str> = report.lines().map(str::trim_end).collect();
    assert_eq!(
        lines[..10],
        [
            "Usage · a · details",
            "",
            "                Requests    Input   Output  Cached       Cost",
            "This session           1      400       50     75%      $2.00",
            "Last hour              1      400       50     75%      $2.00",
            "Last 5 hours           1      400       50     75%      $2.00",
            "Today                  1      400       50     75%      $2.00",
            "Last 7 days            2      800      100     75%      $3.00",
            "Last 30 days           2      800      100     75%      $3.00",
            "All                    3     1.2k      150     75%     $12.00",
        ]
    );
    assert!(!report.contains("Providers"), "{report}");
    assert!(
        report.contains("Models, last 30 days\nModel  Requests"),
        "{report}"
    );
    assert!(!report.contains("\nsub "), "{report}");
    assert!(
        !report.contains("The current provider comes first"),
        "{report}"
    );
}

fn lines(text: &str) -> Vec<String> {
    let text = plain(text);
    text.lines()
        .map(|line| line.trim_end().to_owned())
        .collect()
}

#[test]
fn the_summary_says_what_was_spent_and_what_drove_it() {
    let (now, mut history) = (NOW, history());
    let current = Path::new("/s/p/2.jsonl");
    let three_days = now - 3 * DAY;
    let this_week = local_day(three_days).unwrap() >= monday(local_day(now).unwrap());
    let week = |with: &str, without: &str| match this_week {
        true => with.to_owned(),
        false => without.to_owned(),
    };
    assert_eq!(
        lines(&summary(&history, current, "b/new", now, None)),
        [
            "Usage · All".to_owned(),
            String::new(),
            format!(
                "  Today $2.00+?   This week {}   Last 30 days $3.00+?   (down 67% on the 30 before)",
                week("$3.00+?", "$2.00+?")
            ),
            String::new(),
            "  Most of it went to   one  $3.00 (100%)".to_owned(),
            "  Costliest session    (no prompt) this session, $2.00+?".to_owned(),
        ]
    );
    // Another session costlier, from another project.
    history
        .responses
        .push(response(three_days, "a/one", Some(5.0), 0));
    let a = lines(&summary(&history, current, "a/one", now, Some("a")));
    assert_eq!(a[0], "Usage · a");
    assert_eq!(
        a[2],
        format!(
            "  Today $2.00   This week {}   Last 30 days $8.00   (down 11% on the 30 before)",
            week("$8.00", "$2.00")
        )
    );
    assert_eq!(a[4], "  All of it went to    one  $8.00 (100%)");
    assert_eq!(
        a[5],
        format!(
            "  Costliest session    \"/rs:loop\" in scramjet-rs {}, $6.00",
            day_said(three_days, now)
        )
    );
    // Nothing priced: tokens.
    assert_eq!(
        lines(&summary(&history, current, "b/new", now, Some("unknown")))[2..],
        [
            "  Today 450 tokens   This week 450 tokens   Last 30 days 450 tokens",
            "",
            "  All of it went to    sub  450 tokens (100%)",
            "  Costliest session    (no prompt) this session, 450 tokens",
        ]
    );
    assert_eq!(
        lines(&summary(&history, current, "b/new", now, Some("b"))),
        ["Usage · b", "", "  No responses saved yet."]
    );
    assert_eq!(day_said(now, now), "today");
    assert_eq!(day_said(now - DAY, now), "yesterday");
    assert!(day_said(three_days, now).starts_with("on "));
}

#[test]
fn each_quota_window_is_a_bar_with_its_reset_and_pace() {
    let (now, mut history) = (NOW, history());
    let window = |used, minutes, resets_at| Window {
        used_percent: used,
        window_minutes: Some(minutes),
        resets_at,
        ..Window::default()
    };
    let in_two_hours = (now / 1000 + 2 * 3600) as i64;
    let quota = |windows| Quota {
        observed_at: now - 60_000,
        windows,
        credits: None,
    };
    let premium = Window {
        name: Some("Premium".into()),
        used_percent: 104.0,
        allowed: Some(300),
        over: Some(12.0),
        ..Window::default()
    };
    history.quotas = vec![
        (
            "a".into(),
            quota(vec![
                window(41.0, 300, Some(in_two_hours)),
                window(7.5, 10080, Some((now / 1000 - 60) as i64)),
            ]),
        ),
        ("b".into(), quota(vec![window(100.0, 43200, None)])),
        ("c".into(), quota(vec![premium])),
    ];
    let current = Path::new("/s/p/2.jsonl");
    let text = |history: &History, only| lines(&summary(history, current, "b/new", now, only));
    let bar = |filled: usize| "█".repeat(filled) + &"░".repeat(QUOTA_BAR - filled);
    let reset = clock((now / 1000 - 60) * 1000, now);
    let a = text(&history, Some("a"));
    assert_eq!(
        a[..5],
        [
            "Usage · a".to_owned(),
            String::new(),
            format!(
                "  5-hour    {}   41%   resets in 2h · on pace to last until it resets",
                bar(7)
            ),
            format!("  Weekly    {}    8%   reset since {reset}", bar(1)),
            String::new(),
        ]
    );
    // Every provider's, each named, the current one first.
    let all = text(&history, None).join("\n");
    let b = all.find(&format!("  b\n  Monthly   {}  100%\n", bar(18)));
    let a = all.find("  a\n  5-hour");
    assert!(b.is_some_and(|b| a.is_some_and(|a| b < a)), "{all}");
    assert!(!text(&history, Some("unknown")).join("\n").contains('█'));
    let c = text(&history, Some("c"));
    assert_eq!(
        c[2],
        format!("  Premium   {}  100% (300 of 300, 12 over)", bar(18))
    );
    // A model's own limit, named after the bar; credits; a quota seen a while ago says when.
    history.quotas = vec![(
        "c".into(),
        Quota {
            observed_at: now - 20 * 60_000,
            credits: Some(Credits {
                unlimited: false,
                balance: Some("41.6".into()),
            }),
            ..quota(vec![
                window(41.0, 300, None),
                Window {
                    limit: Some("gpt-sonic".into()),
                    ..window(80.0, 300, None)
                },
            ])
        },
    )];
    let seen = clock(now - 20 * 60_000, now);
    let rows = [
        format!("  5-hour    {}   41%", bar(7)),
        format!("  5-hour    {}   80%   gpt-sonic", bar(14)),
        "  Credits   42 credits".to_owned(),
    ];
    assert_eq!(
        text(&history, Some("c"))[2..6],
        [&[format!("  as of {seen}")], &rows[..]].concat()
    );
    // `/status` shows the current model's provider's, with the same rows.
    let status = status_quota(&history.quotas, "c/gpt-sonic", now).unwrap();
    assert_eq!(
        lines(&status),
        [&[format!("Quota, as of {seen}")], &rows[..]].concat()
    );
    assert_eq!(status_quota(&history.quotas, "b/new", now), None);
    assert_eq!(status_quota(&history.quotas, "unsaved", now), None);
    let unlimited = Credits {
        unlimited: true,
        balance: None,
    };
    assert_eq!(credits_text(&unlimited), "Unlimited");
    let hidden = Credits {
        unlimited: false,
        balance: Some("0".into()),
    };
    assert_eq!(credits_text(&hidden), "Available");
}

#[test]
fn resets_are_said_in_hours_within_a_day_then_by_weekday_then_by_date() {
    let now = NOW;
    assert_eq!(until(now + 42 * 60_000, now), "in 42m");
    assert_eq!(until(now + 130 * 60_000 - 500, now), "in 2h 10m");
    assert_eq!(until(now + 5 * HOUR, now), "in 5h");
    let in_two_days = until(now + 2 * DAY, now);
    assert!(
        WEEKDAYS.iter().any(|day| in_two_days.starts_with(day)),
        "{in_two_days}"
    );
    assert_eq!(until(now + 20 * DAY, now), date(now + 20 * DAY, now));
    assert_eq!(window_label(Some(300)), "5-hour");
    assert_eq!(window_label(Some(10080)), "Weekly");
    assert_eq!(window_label(Some(90)), "90-minute");
    assert_eq!(span("Weekly"), "the week");
    assert_eq!(span("Premium"), "the month");
}

#[test]
fn a_window_used_faster_than_it_lasts_says_when_it_runs_out() {
    let (now, mut history) = (NOW, history());
    let seconds = |ms: u64| Some((ms / 1000) as i64);
    // Three hours of five gone, 80% used: at that pace 100% after 3h45m.
    let fast = Window {
        used_percent: 80.0,
        window_minutes: Some(300),
        resets_at: seconds(now + 2 * 3_600_000),
        ..Window::default()
    };
    let out = now + 45 * 60_000;
    assert_eq!(pace(&fast, now), Some(Pace::RunsOut(out)));
    let slow = Window {
        used_percent: 50.0,
        ..fast.clone()
    };
    assert_eq!(pace(&slow, now), Some(Pace::Lasts));
    let unused = Window {
        used_percent: 0.0,
        ..fast.clone()
    };
    assert_eq!(pace(&unused, now), Some(Pace::Lasts));
    let early = Window {
        resets_at: seconds(now + 299 * 60_000),
        ..fast.clone()
    };
    assert_eq!(pace(&early, now), None, "a minute is too little");
    let unknown = Window {
        window_minutes: None,
        ..fast.clone()
    };
    assert_eq!(pace(&unknown, now), None);
    let full = Window {
        used_percent: 100.0,
        ..fast.clone()
    };
    assert_eq!(pace(&full, now), None);
    // Copilot's monthly requests start on the first day of the month before their reset.
    let monthly = |reset: (i32, i32, i32)| Window {
        name: Some("Premium".into()),
        resets_at: Some(civil_days(reset.0, reset.1, reset.2) * 86_400),
        ..Window::default()
    };
    let start = |reset| window_start(&monthly(reset)).map(|ms| civil_date(ms / 86_400_000));
    assert_eq!(start((2026, 12, 1)), Some((2026, 11, 1)));
    assert_eq!(start((2027, 1, 1)), Some((2026, 12, 1)));
    assert_eq!(start((2026, 3, 31)), Some((2026, 2, 28)));
    let weekly = Window {
        name: Some("Weekly".into()),
        resets_at: Some(700_000),
        ..Window::default()
    };
    assert_eq!(window_start(&weekly), Some((700_000 - 7 * 86_400) * 1000));
    // The row says it, unless that time has passed since the response that reported it.
    let quota = |observed_at| Quota {
        observed_at,
        windows: vec![fast.clone()],
        credits: None,
    };
    let current = Path::new("/s/p/2.jsonl");
    let row = |history: &History| {
        let text = summary(history, current, "b/new", now, Some("a"));
        lines(&text)
            .into_iter()
            .find(|line| line.contains("5-hour"))
            .unwrap_or_default()
    };
    history.quotas = vec![("a".into(), quota(now))];
    assert!(
        row(&history).ends_with("resets in 2h · runs out in 45m at this pace"),
        "{}",
        row(&history)
    );
    history.quotas = vec![("a".into(), quota(now - 50 * 60_000))];
    assert!(row(&history).ends_with("resets in 2h"), "{}", row(&history));
}

#[test]
fn the_view_opens_on_the_current_provider_and_tabs_through_the_others() {
    let (now, history) = (NOW, history());
    let current = Path::new("/s/p/2.jsonl");
    let mut view = view(&history, Path::new("/s"), current, "b/new", now, false);
    let names: Vec<&str> = view.tabs.iter().map(|tab| tab.name.as_str()).collect();
    assert_eq!(names, ["All", "b", "a", "unknown"]);
    assert_eq!(
        lines(view.report()),
        ["Usage · b", "", "  No responses saved yet."]
    );
    let tabs = |view: &ReportView| plain(&view.lines(80)[1]);
    let keys = |view: &ReportView| plain(&view.lines(80)[0]);
    assert_eq!(tabs(&view), " All   b   a   unknown ");
    assert!(
        keys(&view).starts_with("Usage  d details · "),
        "{}",
        keys(&view)
    );
    let tab = Key::Press(Press::new(Code::Tab, 0));
    let left = Key::Press(Press::new(Code::Left, 0));
    let details = Key::Text("d".into());
    let shown = |view: &ReportView| lines(view.report())[0].clone();
    assert_eq!(view.key(&tab), Took::Moved);
    assert_eq!(shown(&view), "Usage · a");
    assert_eq!(view.key(&details), Took::Moved);
    assert_eq!(shown(&view), "Usage · a · details");
    assert!(
        keys(&view).starts_with("Usage  d summary · "),
        "{}",
        keys(&view)
    );
    assert_eq!(view.key(&left), Took::Moved);
    assert_eq!(view.key(&left), Took::Moved);
    assert_eq!(shown(&view), "Usage · All · details");
    assert_eq!(view.key(&left), Took::Moved);
    assert_eq!(shown(&view), "Usage · unknown · details");
    assert_eq!(view.key(&details), Took::Moved);
    assert_eq!(shown(&view), "Usage · unknown");
    assert_eq!(view.key(&Key::Text("x".into())), Took::Nothing);
    let escape = Key::Press(Press::new(Code::Escape, 0));
    assert_eq!(view.key(&escape), Took::Closed);
    let opened = super::view(&history, Path::new("/s"), current, "b/new", now, true);
    assert_eq!(shown(&opened), "Usage · b · details");
}
