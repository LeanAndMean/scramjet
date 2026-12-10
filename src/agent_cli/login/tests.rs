use super::*;
use scramjet::agent::Providers;
use serde_json::json;
use std::cell::Cell;
use std::path::PathBuf;

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_saved_key_says_whether_it_is_a_key_a_variable_or_a_command() {
    let (what, unset) = saved_as("OpenRouter", "sk-or-v1-abc");
    assert_eq!((what.as_str(), unset), ("the API key for OpenRouter", None));
    let (what, unset) = saved_as("OpenRouter", "!pass show openrouter");
    assert_eq!(what, "OpenRouter's API key, as a command that prints it,");
    assert_eq!(unset, None);
    let (what, unset) = saved_as("OpenRouter", "PATH");
    assert_eq!(
        (what.as_str(), unset),
        ("OpenRouter's API key, as the variable PATH,", None)
    );
    let (what, unset) = saved_as("OpenRouter", "SCRAMJET_NEVER_SET_KEY");
    assert_eq!(what, "the API key for OpenRouter");
    assert!(
        unset
            .unwrap()
            .starts_with("no variable SCRAMJET_NEVER_SET_KEY is set here")
    );
    // A key in capitals, without the underscore a variable's name has, gets no warning.
    assert_eq!(saved_as("Gemini", "ABCDEF0123").1, None);
}

fn kept(listings: &[Listing]) -> Kept {
    let listings = listings.to_vec();
    Kept {
        listings,
        ..Kept::default()
    }
}

fn now_ms() -> f64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.unwrap().as_millis() as f64
}

/// Saves a Copilot list of `ids`, read `minutes` ago.
fn list(logins: &login::Logins, minutes: f64, ids: &[&str]) {
    let models: Vec<Value> = (ids.iter())
        .map(|id| {
            json!({"id": id, "supported_endpoints": ["/responses"],
                "capabilities": {"type": "chat", "supports": {"tool_calls": true}}})
        })
        .collect();
    let list = json!({"fetched": now_ms() - minutes * 60_000.0, "data": models});
    std::fs::create_dir_all(&logins.lists).unwrap();
    let path = logins.lists.join("github-copilot.json");
    std::fs::write(path, list.to_string()).unwrap();
}

#[test]
fn the_lists_providers_give_themselves_are_kept_current_too() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-rs-relist-given-{}", std::process::id())),
    );
    let logins = login::Logins {
        auth: scratch.0.join("auth.json"),
        lists: scratch.0.join("logins"),
    };
    std::fs::create_dir_all(scratch.0.join("models")).unwrap();
    let file = scratch.0.join("models.json");
    let entry = json!({"baseUrl": "http://127.0.0.1:9/v1", "api": "openai-completions"});
    std::fs::write(&file, json!({"providers": {"local": entry}}).to_string()).unwrap();
    let saved = |minutes: f64, ids: &[&str]| {
        let data: Vec<Value> = ids.iter().map(|id| json!({"id": id})).collect();
        let list = json!({"url": "http://127.0.0.1:9/v1/models", "data": data,
            "fetched": now_ms() - minutes * 60_000.0});
        std::fs::write(scratch.0.join("models/local.json"), list.to_string()).unwrap();
    };
    saved(1.0, &["a"]);
    let providers = Providers::read(vec![file.clone()], Some(logins.clone()));
    let listings = providers.listings().to_vec();
    assert_eq!(
        listings.iter().map(Listing::offered).collect::<Vec<_>>(),
        [Ok(1)]
    );
    let mut lists = Lists::new(&logins, &kept(&listings));
    let start = Instant::now();
    let never = |_: &Source| -> Result<Option<String>, String> { panic!("read again while fresh") };
    assert_eq!(lists.look(&logins, &kept(&listings), start, never), None);
    // Old enough, it is read again, and what changed is said.
    saved(16.0, &["a"]);
    let relisted = |source: &Source| {
        assert!(matches!(source, Source::Provider(listing) if listing.provider() == "local"));
        saved(0.0, &["a", "b"]);
        Ok(None)
    };
    let said = lists.look(&logins, &kept(&listings), start, relisted);
    assert_eq!(said, Some(vec!["local now offers b (/model)".to_owned()]));
    // Gone from the files, its models go.
    assert_eq!(
        lists.look(&logins, &Kept::default(), start, never),
        Some(vec![])
    );
    // One the providers could not read just now, which they said, waits before it is tried
    // again, and its trouble is not said twice.
    std::fs::remove_file(scratch.0.join("models/local.json")).unwrap();
    let unread = Providers::read(vec![file], Some(logins.clone()));
    let listings = unread.listings().to_vec();
    assert!(listings[0].offered().is_err());
    assert_eq!(lists.look(&logins, &kept(&listings), start, never), None);
    let failing = |_: &Source| Err("offline".to_owned());
    let later = start + RELIST_AFTER;
    assert_eq!(lists.look(&logins, &kept(&listings), later, failing), None);
    let read = |_: &Source| {
        saved(0.0, &["c"]);
        Ok(None)
    };
    let said = lists.look(&logins, &kept(&listings), later + RELIST_AFTER, read);
    assert_eq!(said, Some(vec!["local now offers c (/model)".to_owned()]));
    // A long list is cut short.
    let ids = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"];
    assert_eq!(few(&ids), "a, b, c, d, e, f, g, h, i, j and 2 more");
    assert_eq!(few(&ids[..11]), ids[..11].join(", "));
}

#[test]
fn model_catalogs_are_kept_current_too() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-rs-relist-catalog-{}", std::process::id())),
    );
    let logins = login::Logins {
        auth: scratch.0.join("auth.json"),
        lists: scratch.0.join("logins"),
    };
    let directory = scratch.0.join("catalogs");
    std::fs::create_dir_all(&directory).unwrap();
    // Never read: nothing listens there.
    let url = "http://127.0.0.1:9/c";
    let saved = |minutes: f64, ids: &[&str]| {
        let models: serde_json::Map<String, Value> = (ids.iter())
            .map(|id| (id.to_string(), json!({"id": id, "tool_call": true})))
            .collect();
        let body = json!({"proxy": {"npm": "@ai-sdk/openai", "api": "http://127.0.0.1:9/v1",
            "models": models}});
        let copy = json!({"url": url, "body": body.to_string(),
            "fetched": now_ms() - minutes * 60_000.0});
        let file = directory.join("http%3A%2F%2F127%2E0%2E0%2E1%3A9%2Fc.json");
        std::fs::write(file, copy.to_string()).unwrap();
    };
    saved(1.0, &["a"]);
    let sources = scramjet::agent::Sources {
        files: Vec::new(),
        catalogs: vec![url.to_owned()],
    };
    let providers = Providers::read(sources, Some(logins.clone()));
    assert_eq!(providers.catalogs()[0].offered(), Ok(1));
    let kept = Kept::of(&providers);
    let mut lists = Lists::new(&logins, &kept);
    let start = Instant::now();
    let never = |_: &Source| -> Result<Option<String>, String> { panic!("read again while fresh") };
    assert_eq!(lists.look(&logins, &kept, start, never), None);
    saved(16.0, &["a"]);
    let relisted = |source: &Source| {
        assert_eq!(source.key(), format!("catalog {url}"));
        saved(0.0, &["a", "b"]);
        Ok(None)
    };
    let said = lists.look(&logins, &kept, start, relisted);
    assert_eq!(
        said,
        Some(vec![format!(
            "The model catalog {url} now offers proxy/b (/model)"
        )])
    );
    saved(16.0, &["a", "b"]);
    let failing = |_: &Source| Err("offline".to_owned());
    assert_eq!(
        lists.look(&logins, &kept, start, failing),
        Some(vec![format!(
            "Warning: The model catalog {url}'s models could not be read again, so those it \
                 listed before are offered: offline"
        )])
    );
}

#[test]
fn the_lists_of_packages_logins_are_kept_current_while_logged_in() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("scramjet-rs-relist-program-{}", std::process::id())),
    );
    let logins = login::Logins {
        auth: scratch.0.join("auth.json"),
        lists: scratch.0.join("logins"),
    };
    std::fs::create_dir_all(&logins.lists).unwrap();
    let file = scratch.0.join("models.json");
    let declared = json!({"logins": {"acme": {"name": "Acme", "command": ["./login"]}}});
    std::fs::write(&file, declared.to_string()).unwrap();
    let saved = |minutes: f64, ids: &[&str]| {
        let models: Vec<Value> = ids.iter().map(|id| json!({"id": id})).collect();
        let entry = json!({"baseUrl": "http://127.0.0.1:9/v1", "api": "openai-responses",
            "models": models});
        let list = json!({"fetched": now_ms() - minutes * 60_000.0, "provider": entry});
        std::fs::write(logins.lists.join("acme.json"), list.to_string()).unwrap();
    };
    std::fs::write(&logins.auth, r#"{"acme": {"type": "oauth"}}"#).unwrap();
    saved(1.0, &["a"]);
    let providers = Providers::read(vec![file], Some(logins.clone()));
    let kept = Kept::of(&providers);
    assert_eq!(kept.programs.len(), 1);
    let mut lists = Lists::new(&logins, &kept);
    let start = Instant::now();
    let never = |_: &Source| -> Result<Option<String>, String> { panic!("read again while fresh") };
    assert_eq!(lists.look(&logins, &kept, start, never), None);
    saved(16.0, &["a"]);
    let relisted = |source: &Source| {
        assert!(matches!(source, Source::Program(program) if program.provider == "acme"));
        saved(0.0, &["a", "b"]);
        Ok(Some("one source is stale".to_owned()))
    };
    assert_eq!(
        lists.look(&logins, &kept, start, relisted),
        Some(vec![
            "Warning: one source is stale".to_owned(),
            "Acme now offers b (/model)".to_owned(),
        ])
    );
    // Gone from the files, or logged out of, its models go.
    assert_eq!(
        lists.look(&logins, &Kept::default(), start, never),
        Some(vec![])
    );
    assert_eq!(lists.look(&logins, &kept, start, never), Some(vec![]));
    std::fs::write(&logins.auth, "{}").unwrap();
    assert_eq!(lists.look(&logins, &kept, start, never), Some(vec![]));
    assert!(lists.models.is_empty());
}

#[test]
fn lists_are_read_again_as_they_age_and_changes_and_trouble_are_said_once() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("scramjet-rs-relist-{}", std::process::id())));
    let logins = login::Logins {
        auth: scratch.0.join("auth.json"),
        lists: scratch.0.join("logins"),
    };
    std::fs::create_dir_all(&scratch.0).unwrap();
    let credential = r#"{"github-copilot": {"type": "oauth", "access": "a", "expires": 0}}"#;
    std::fs::write(&logins.auth, credential).unwrap();
    list(&logins, 1.0, &["a", "b"]);
    let mut lists = Lists::new(&logins, &Kept::default());
    let start = Instant::now();
    let never = |_: &Source| -> Result<Option<String>, String> { panic!("read again while fresh") };
    assert_eq!(lists.look(&logins, &Kept::default(), start, never), None);
    // Old enough, it is read again, and what it offers now and no longer is said.
    list(&logins, 16.0, &["a", "b"]);
    let relisted = |source: &Source| {
        assert_eq!(source.key(), "github-copilot");
        list(&logins, 0.0, &["a", "c"]);
        Ok(None)
    };
    assert_eq!(
        lists.look(&logins, &Kept::default(), start, relisted),
        Some(vec![
            "GitHub Copilot now offers c (/model)".to_owned(),
            "GitHub Copilot no longer offers b".to_owned(),
        ])
    );
    // Another process read it: taken up, nothing said.
    list(&logins, 0.0, &["a", "c", "d"]);
    assert_eq!(
        lists.look(&logins, &Kept::default(), start, never),
        Some(vec![])
    );
    // Trouble is said once, the list kept, and tried again only after a while.
    list(&logins, 16.0, &["a", "c", "d"]);
    let tries = Cell::new(0);
    let failing = |_: &Source| {
        tries.set(tries.get() + 1);
        Err("offline".to_owned())
    };
    assert_eq!(
        lists.look(&logins, &Kept::default(), start, failing),
        Some(vec![
            "Warning: GitHub Copilot's models could not be read again, so those it listed \
                 before are offered: offline"
                .to_owned()
        ])
    );
    assert_eq!(lists.look(&logins, &Kept::default(), start, failing), None);
    let later = start + RELIST_AFTER;
    assert_eq!(lists.look(&logins, &Kept::default(), later, failing), None);
    assert_eq!(tries.get(), 2);
    // Read well, a later trouble is said again.
    let unchanged = |_: &Source| {
        list(&logins, 0.0, &["a", "c", "d"]);
        Ok(None)
    };
    assert_eq!(
        lists.look(&logins, &Kept::default(), later + RELIST_AFTER, unchanged),
        None
    );
    list(&logins, 16.0, &["a", "c", "d"]);
    let warned = |_: &Source| Ok(Some("npm is out of reach".to_owned()));
    let said = lists.look(&logins, &Kept::default(), later + RELIST_AFTER, warned);
    assert_eq!(said, Some(vec!["Warning: npm is out of reach".to_owned()]));
    // Logged out, its models are gone.
    std::fs::write(&logins.auth, "{}").unwrap();
    assert_eq!(
        lists.look(&logins, &Kept::default(), later, never),
        Some(vec![])
    );
    assert!(lists.models.is_empty());
}
