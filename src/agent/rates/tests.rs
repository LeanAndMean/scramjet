use super::*;
use crate::agent::tests::ScratchDir;
use crate::http::responses::ProviderUsage;
use std::time::Duration;

fn reply(output: Option<u64>, millis: u64) -> Reply {
    Reply {
        usage: Some(ProviderUsage {
            input_tokens: None,
            output_tokens: output,
            total_tokens: None,
            cached_input_tokens: None,
            cache_write_tokens: None,
            cache_write_long_tokens: None,
            reasoning_tokens: None,
        }),
        elapsed: Duration::from_millis(millis),
        ..Reply::default()
    }
}

#[test]
fn each_models_median_rate_is_kept_across_sessions() {
    let scratch = ScratchDir::new(
        std::env::temp_dir().join(format!("scramjet-rates-{}", std::process::id())),
    );
    let path = scratch.0.join("state/output-rates.json");
    assert_eq!(Rates::read(Some(&path)).median("a"), None);
    for (tokens, millis) in [(100, 1000), (300, 1000), (200, 1000)] {
        record(&path, "a", &reply(Some(tokens), millis)).unwrap();
    }
    record(&path, "b", &reply(Some(50), 2000)).unwrap();
    // Replies without output tokens or without known usage say nothing about the rate.
    record(&path, "b", &reply(Some(0), 2000)).unwrap();
    record(&path, "b", &reply(None, 2000)).unwrap();
    let rates = Rates::read(Some(&path));
    assert_eq!(rates.median("a"), Some(200.0));
    assert_eq!(rates.median("b"), Some(25.0));
    assert_eq!(rates.median("c"), None);
    record(&path, "a", &reply(Some(400), 1000)).unwrap();
    // An even count's median is the mean of the middle two.
    assert_eq!(Rates::read(Some(&path)).median("a"), Some(250.0));
    // No temporary file stays behind.
    let names: Vec<_> = std::fs::read_dir(scratch.0.join("state"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    // A file that is not one is replaced.
    std::fs::write(&path, "not json").unwrap();
    assert_eq!(Rates::read(Some(&path)).median("a"), None);
    record(&path, "a", &reply(Some(30), 1000)).unwrap();
    assert_eq!(Rates::read(Some(&path)).median("a"), Some(30.0));
}

#[test]
fn each_model_keeps_its_last_twenty_replies() {
    let sample = |model: &str, at| Sample {
        model: model.into(),
        output_tokens: at + 1,
        duration_ms: 1000.0,
        observed_at: at,
    };
    let mut samples: Vec<_> = (0..30).map(|at| sample("a", at)).collect();
    samples.push(sample("b", 5));
    samples.reverse();
    let kept = kept(samples);
    assert_eq!(kept.len(), PER_MODEL + 1);
    assert_eq!(kept[0], sample("b", 5));
    assert_eq!(kept[1], sample("a", 10));
    assert_eq!(kept.last(), Some(&sample("a", 29)));
}
