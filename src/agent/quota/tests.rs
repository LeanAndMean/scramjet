use super::*;

#[test]
fn chatgpts_headers_give_both_windows() {
    let quota = from_headers(
        &[
            ("x-codex-primary-used-percent", "12.5"),
            ("x-codex-primary-window-minutes", "300"),
            ("x-codex-primary-reset-at", "1704069000"),
            ("x-codex-secondary-used-percent", " 40 "),
            ("x-codex-secondary-window-minutes", "10080"),
        ],
        7,
    )
    .unwrap();
    assert_eq!(quota.observed_at, 7);
    let [primary, secondary] = &quota.windows[..] else {
        panic!("{quota:?}")
    };
    assert_eq!(
        (
            primary.used_percent,
            primary.window_minutes,
            primary.resets_at
        ),
        (12.5, Some(300), Some(1704069000))
    );
    assert_eq!(
        (
            secondary.used_percent,
            secondary.window_minutes,
            secondary.resets_at
        ),
        (40.0, Some(10080), None)
    );
}

#[test]
fn chatgpts_other_limits_follow_its_own_with_its_credits() {
    let quota = from_headers(
        &[
            ("x-codex-bengalfox-primary-used-percent", "80"),
            ("x-codex-bengalfox-primary-window-minutes", "300"),
            ("x-codex-bengalfox-limit-name", "gpt-5.2-codex-sonic"),
            ("x-codex-primary-used-percent", "12.5"),
            ("x-codex-other-primary-used-percent", "0"),
            ("x-codex-other-secondary-used-percent", "3"),
            ("x-codex-credits-has-credits", "true"),
            ("x-codex-credits-unlimited", "False"),
            ("x-codex-credits-balance", " 41.6 "),
        ],
        1,
    )
    .unwrap();
    let limits: Vec<_> = (quota.windows.iter())
        .map(|window| (window.limit.as_deref(), window.used_percent))
        .collect();
    assert_eq!(
        limits,
        [
            (None, 12.5),
            (Some("gpt-5.2-codex-sonic"), 80.0),
            (Some("codex-other"), 3.0),
        ]
    );
    assert_eq!(
        quota.credits,
        Some(Credits {
            unlimited: false,
            balance: Some("41.6".into()),
        })
    );
    // Credits alone are a quota; an account without any shows none.
    let unlimited = [
        ("x-codex-credits-has-credits", "0"),
        ("x-codex-credits-unlimited", "1"),
    ];
    let quota = from_headers(&unlimited, 1).unwrap();
    assert!(quota.windows.is_empty() && quota.credits.unwrap().unlimited);
    let none = [
        ("x-codex-credits-has-credits", "false"),
        ("x-codex-credits-unlimited", "false"),
    ];
    assert_eq!(from_headers(&none, 1), None);
}

#[test]
fn no_or_empty_windows_are_no_quota() {
    assert_eq!(from_headers(&[], 1), None);
    let empty = &[
        ("x-codex-primary-used-percent", "0"),
        ("x-codex-primary-window-minutes", "0"),
        ("x-codex-secondary-used-percent", "NaN"),
    ];
    assert_eq!(from_headers(empty, 1), None);
    let unused = &[
        ("x-codex-primary-used-percent", "0"),
        ("x-codex-primary-window-minutes", "300"),
    ];
    let quota = from_headers(unused, 1).unwrap();
    assert_eq!(quota.windows.len(), 1);
    assert_eq!(quota.windows[0].used_percent, 0.0);
}

#[test]
fn replies_carry_the_quota_chatgpts_or_copilots_headers_report() {
    use super::super::client::{Protocol, Sent, respond};
    use super::super::providers::Route;
    use crate::provider_fixture as fixture;
    let body = fixture::wire(&fixture::text_events("Hi", fixture::known_usage()), false);
    let response = |headers: &str| {
        let mut response = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n{headers}\
                 content-length: {}\r\n\r\n",
            body.len()
        )
        .into_bytes();
        response.extend(&body);
        response
    };
    let codex = response(
        "x-codex-primary-used-percent: 41\r\nx-codex-primary-window-minutes: 300\r\n\
             x-codex-primary-reset-at: 1794030000\r\nx-codex-secondary-used-percent: 7.5\r\n\
             x-codex-secondary-window-minutes: 10080\r\n",
    );
    let copilot = response(
        "x-quota-snapshot-premium_interactions: ent=300&ov=0.0&ovPerm=false&rem=80&\
             rst=2026-12-01T00%3A00%3A00Z\r\n",
    );
    let limit = br#"{"error":{"code":"usage_limit_reached","plan_type":"plus"}}"#;
    let mut refused = format!(
        "HTTP/1.1 429 Too Many Requests\r\ncontent-type: application/json\r\n\
             x-codex-primary-used-percent: 100\r\nx-codex-primary-window-minutes: 300\r\n\
             content-length: {}\r\n\r\n",
        limit.len()
    )
    .into_bytes();
    refused.extend(limit);
    let (endpoint, server) =
        super::super::tests::serve(vec![codex, copilot, response(""), refused]);
    let route = Route {
        provider: "openai-codex".into(),
        tls: false,
        host: endpoint.ip().to_string(),
        port: endpoint.port(),
        authority: endpoint.to_string(),
        path: String::new(),
        headers: Vec::new(),
        commanded: Vec::new(),
        login: None,
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let compat = Default::default();
    let respond = |protocol| {
        let sent = Sent {
            route: &route,
            protocol,
            given: &[],
            headers: &[],
            priced_by: None,
            compat: &compat,
        };
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let body = br#"{"model":"m"}"#.to_vec();
        runtime.block_on(respond(sent, body, &cancel, &mut |_| {}))
    };
    let reply = |protocol| respond(protocol).ok().unwrap();
    let quota = reply(Protocol::Codex).quota.unwrap();
    assert_eq!(
        quota.windows,
        [
            Window {
                used_percent: 41.0,
                window_minutes: Some(300),
                resets_at: Some(1794030000),
                ..Window::default()
            },
            Window {
                used_percent: 7.5,
                window_minutes: Some(10080),
                ..Window::default()
            },
        ]
    );
    assert!(quota.observed_at > 1_700_000_000_000);
    let quota = reply(Protocol::Responses).quota.unwrap();
    assert_eq!(
        quota.windows,
        [Window {
            name: Some("Premium".into()),
            used_percent: 20.0,
            resets_at: Some(1796083200),
            allowed: Some(300),
            ..Window::default()
        }]
    );
    assert_eq!(reply(Protocol::Responses).quota, None);
    let Err(super::super::client::ClientError::Failed(failure)) = respond(Protocol::Codex) else {
        panic!("a refused response is a failure");
    };
    assert!(
        failure.message.contains("usage limit"),
        "{}",
        failure.message
    );
    let windows = failure.quota.unwrap().windows;
    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0].used_percent, 100.0);
    server.join().unwrap();
}

#[test]
fn copilots_headers_give_its_rate_limits_then_its_premium_requests() {
    let quota = from_headers(
        &[
            (
                "x-quota-snapshot-premium_models",
                "ent=300&ov=12.0&ovPerm=true&rem=-4&rst=2026-12-01",
            ),
            ("x-quota-snapshot-premium_interactions", "ent=1&rem=1"),
            (
                "x-usage-ratelimit-session",
                "rem=62.5&rst=2026-11-07T18%3A30%3A00.250%2B01%3A00",
            ),
            ("x-usage-ratelimit-weekly", "ent=-1&rem=100"),
        ],
        9,
    )
    .unwrap();
    assert_eq!(quota.observed_at, 9);
    assert_eq!(
        quota.windows,
        [
            Window {
                name: Some("Session".into()),
                used_percent: 37.5,
                resets_at: Some(1794076200 - 3600),
                ..Window::default()
            },
            Window {
                name: Some("Premium".into()),
                used_percent: 104.0,
                resets_at: Some(1796083200),
                allowed: Some(300),
                over: Some(12.0),
                ..Window::default()
            },
        ]
    );
    // A free plan's chat requests where it has no premium ones; no limit is no window.
    let free = from_headers(
        &[
            ("x-quota-snapshot-premium_interactions", "ent=0&rem=0"),
            ("x-quota-snapshot-chat", "ent=50&rem=90"),
        ],
        1,
    )
    .unwrap();
    assert_eq!(free.windows[0].name.as_deref(), Some("Chat"));
    assert_eq!(free.windows[0].allowed, Some(50));
    let unlimited = &[("x-quota-snapshot-premium_models", "ent=-1&rem=100")];
    assert_eq!(from_headers(unlimited, 1), None);
    assert_eq!(
        from_headers(&[("x-usage-ratelimit-weekly", "ent=5")], 1),
        None
    );
}

#[test]
fn iso_dates_and_times_read_as_utc_seconds() {
    assert_eq!(utc_seconds("1970-01-01"), Some(0));
    assert_eq!(utc_seconds("2026-12-01T00:00:00Z"), Some(1796083200));
    assert_eq!(utc_seconds("2026-12-01 00:00"), Some(1796083200));
    assert_eq!(utc_seconds("2026-12-01T01:00:00.5+01:00"), Some(1796083200));
    assert_eq!(utc_seconds("2026-11-30T19:00:00-0500"), Some(1796083200));
    for wrong in [
        "",
        "1796083200",
        "2026-13-01",
        "2026-12-01T25:00",
        "2026-12-01X",
    ] {
        assert_eq!(utc_seconds(wrong), None, "{wrong}");
    }
    assert_eq!(decoded("a%3Ab+c%zz"), Some("a:b c%zz".into()));
}

#[test]
fn each_provider_keeps_its_latest_quota() {
    let directory = std::env::temp_dir().join(format!("quota-test-{}", std::process::id()));
    let scratch = super::super::tests::ScratchDir::new(directory);
    let path = scratch.0.join("state/quota.json");
    let quota = |at, used| Quota {
        observed_at: at,
        windows: vec![Window {
            used_percent: used,
            window_minutes: Some(300),
            ..Window::default()
        }],
        credits: None,
    };
    record(&path, "openai-codex", &quota(2, 20.0)).unwrap();
    record(&path, "other", &quota(1, 5.0)).unwrap();
    // An earlier response that ends after a later one does not replace it.
    record(&path, "openai-codex", &quota(1, 10.0)).unwrap();
    let mut read = read_from(&std::fs::read(&path).unwrap());
    read.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        read,
        [
            ("openai-codex".to_owned(), quota(2, 20.0)),
            ("other".to_owned(), quota(1, 5.0)),
        ]
    );
    std::fs::write(&path, "not json").unwrap();
    assert_eq!(read_from(&std::fs::read(&path).unwrap()), []);
    record(&path, "openai-codex", &quota(3, 30.0)).unwrap();
    assert_eq!(read_from(&std::fs::read(&path).unwrap()).len(), 1);
}
