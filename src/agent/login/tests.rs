use super::*;
use crate::agent::tests::ScratchDir;
use serde_json::json;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

fn scratch(name: &str) -> ScratchDir {
    let path = std::env::temp_dir().join(format!("scramjet-{name}-{}", std::process::id()));
    ScratchDir::new(path)
}

#[test]
fn credentials_are_saved_for_their_owner_only_and_removed_by_provider() {
    let scratch = scratch("login-store");
    let path = scratch.0.join("config/scramjet-rs/auth.json");
    update::<_, String>(&path, false, |saved| {
        saved.insert(
            "github-copilot".into(),
            json!({"type": "oauth", "access": "a"}),
        );
        saved.insert("other".into(), json!({"type": "oauth", "access": "b"}));
        Ok(())
    })
    .unwrap();
    #[cfg(unix)]
    {
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().unwrap()), 0o700);
    }
    assert_eq!(saved(&path).unwrap().len(), 2);
    let removed = update::<_, String>(&path, false, |saved| Ok(saved.remove("other").is_some()));
    let removed = removed.unwrap();
    assert!(removed);
    let saved = saved(&path).unwrap();
    assert_eq!(
        Value::Object(saved),
        json!({"github-copilot": {"type": "oauth", "access": "a"}})
    );
    // Only the file and its lock are left: it is written in place.
    let mut names: Vec<String> = (std::fs::read_dir(path.parent().unwrap()).unwrap())
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["auth.json", "auth.json.lock"]);
}

/// Runs in a mount namespace of its own, where `SCRAMJET_TEST_FULL_DIR` is a tmpfs that this
/// test fills; outside, it starts itself there, and passes where that cannot be done.
#[test]
fn a_full_disk_keeps_the_saved_logins_and_holds_a_renewed_token_until_there_is_room() {
    const NAME: &str = "agent::login::tests::\
            a_full_disk_keeps_the_saved_logins_and_holds_a_renewed_token_until_there_is_room";
    let Some(directory) = std::env::var_os("SCRAMJET_TEST_FULL_DIR") else {
        let scratch = scratch("login-full");
        std::fs::create_dir_all(&scratch.0).unwrap();
        let script = r#"mount -t tmpfs -o size=64k tmpfs "$1" || exit 77
                SCRAMJET_TEST_FULL_DIR="$1" exec "$2" --exact "$3" --nocapture"#;
        let status = std::process::Command::new("unshare")
            .args(["-r", "-m", "sh", "-c", script, "sh"])
            .arg(&scratch.0)
            .arg(std::env::current_exe().unwrap())
            .arg(NAME)
            .status();
        match status.map(|status| status.code()) {
            Ok(Some(0)) => {}
            Ok(Some(101)) => panic!("the test failed on a full tmpfs"),
            other => eprintln!("skipped: no tmpfs of its own ({other:?})"),
        }
        return;
    };
    let directory = PathBuf::from(directory);
    let path = directory.join("auth.json");
    let expired = json!({"type": "oauth", "refresh": "gho", "access": "old", "expires": 0});
    save(&path, "github-copilot", expired).unwrap();
    let before = std::fs::read_to_string(&path).unwrap();
    let mut fill = std::fs::File::create(directory.join("fill")).unwrap();
    while fill.write_all(&[0; 4096]).is_ok() {}
    // Larger than the page the file has, so that it needs room the disk does not have.
    let access = "new".repeat(3000);
    let bought = json!({"access": access, "expires": now_ms() + 60_000.0});
    let token = access_with(&path, "github-copilot", "GitHub Copilot", |_| {
        Ok(bought.clone())
    });
    assert_eq!(token.unwrap(), access);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    assert_eq!(saved(&path).unwrap()["github-copilot"]["access"], access);
    let token = access_with(
        &path,
        "github-copilot",
        "GitHub Copilot",
        |_| unreachable!(),
    );
    assert_eq!(token.unwrap(), access);
    // A login is not held: it says it was not saved.
    let other = json!({"type": "api_key", "key": "k".repeat(5000)});
    let failed = save(&path, "other", other).unwrap_err();
    assert!(failed.contains("No space left on device"), "{failed}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    drop(fill);
    std::fs::remove_file(directory.join("fill")).unwrap();
    let saved = saved(&path).unwrap();
    assert_eq!(saved["github-copilot"]["access"], access);
    assert!(saved.get("other").is_none());
    let file: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(file["github-copilot"]["access"], access);
    assert_eq!(file["github-copilot"]["refresh"], "gho");
    assert!(held(&path).is_empty());
}

#[test]
fn an_expired_token_is_refreshed_once_and_saved_with_what_the_login_keeps() {
    let scratch = scratch("login-refresh");
    let path = scratch.0.join("auth.json");
    let expired = json!({"type": "oauth", "refresh": "gho", "access": "old",
        "expires": now_ms() - 1.0, "enterpriseUrl": "company.ghe.com"});
    save(&path, "github-copilot", expired).unwrap();
    let bought = json!({"type": "oauth", "refresh": "gho", "access": "new",
        "expires": now_ms() + 60_000.0});
    let mut refreshes = 0;
    let mut refresh = |credential: &Value| {
        refreshes += 1;
        assert_eq!(credential["refresh"], "gho");
        Ok(bought.clone())
    };
    let token = access_with(&path, "github-copilot", "GitHub Copilot", &mut refresh).unwrap();
    assert_eq!(token, "new");
    let credential = &saved(&path).unwrap()["github-copilot"];
    assert_eq!(credential["access"], "new");
    assert_eq!(credential["enterpriseUrl"], "company.ghe.com");
    // Fresh now, it is used as it is.
    let token = access_with(&path, "github-copilot", "GitHub Copilot", &mut refresh).unwrap();
    assert_eq!((token.as_str(), refreshes), ("new", 1));
    let failed = access_with(&path, "other", "other", |_| unreachable!()).unwrap_err();
    assert_eq!(failed.message, "not logged in to other (/login)");
    assert!(!failed.transient);
    // A refresh that fails leaves the login as it was, and says whether to try again.
    let expired = json!({"type": "oauth", "refresh": "gho", "access": "old", "expires": 0});
    save(&path, "github-copilot", expired.clone()).unwrap();
    for transient in [false, true] {
        let failure = Failure::new("HTTP 5xx or 401", transient);
        let failed =
            access_with(&path, "github-copilot", "GitHub Copilot", |_| Err(failure)).unwrap_err();
        assert_eq!(
            (failed.message.as_str(), failed.transient),
            ("HTTP 5xx or 401", transient)
        );
        assert_eq!(saved(&path).unwrap()["github-copilot"], expired);
    }
}

#[test]
fn a_renewal_that_asking_again_may_cure_fails_transiently() {
    let fetched = |status, body: &str| {
        let body = body.as_bytes().to_vec();
        Ok(Fetched {
            status,
            body,
            location: None,
            etag: None,
            challenge: None,
            secrets: Vec::new(),
        })
    };
    for (status, transient) in [(408, true), (429, true), (500, true), (503, true)]
        .into_iter()
        .chain([(400, false), (401, false), (403, false), (404, false)])
    {
        let failed = renewal(
            fetched(status, r#"{"error":"invalid_grant"}"#),
            "The endpoint",
        );
        let failed = failed.unwrap_err();
        assert_eq!(failed.transient, transient, "{status}");
        let said = format!("The endpoint answered HTTP {status}: {{\"error\":\"invalid_grant\"}}");
        assert_eq!(failed.message, said);
    }
    let unanswered = Failure::new("x gave no answer within 30s", true);
    let unanswered = renewal(Err(unanswered), "The endpoint");
    assert!(unanswered.unwrap_err().transient);
    assert!(
        !renewal(fetched(200, "<html>"), "The endpoint")
            .unwrap_err()
            .transient
    );
    let answered = renewal(fetched(200, r#"{"token":"t"}"#), "The endpoint").unwrap();
    assert_eq!(answered["token"], "t");
}

#[test]
#[cfg_attr(windows, ignore = "needs the sandbox, which Windows lacks")]
fn a_sandbox_running_while_a_login_is_saved_still_sees_the_file_empty() {
    use crate::agent::sandbox;
    let scratch = scratch("login-hidden");
    let path = scratch.0.join("config/auth.json");
    make(&path);
    let hidden = sandbox::Hidden::under(&scratch.0, vec![path.clone()]);
    let script = format!(
        "cat {0}; : > ready; while [ ! -e go ]; do sleep 0.02; done; cat {0}; echo end",
        path.display()
    );
    let running = sandbox::hiding(&scratch.0, &script, &hidden)
        .unwrap()
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let started = std::time::Instant::now();
    while !scratch.0.join("ready").exists() {
        assert!(
            started.elapsed().as_secs() < 10,
            "the sandbox did not start"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let credential = json!({"type": "oauth", "access": "SECRET"});
    save(&path, "github-copilot", credential).unwrap();
    std::fs::write(scratch.0.join("go"), "").unwrap();
    let output = running.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), "end\n");
    assert_eq!(saved(&path).unwrap()["github-copilot"]["access"], "SECRET");
}

#[test]
fn the_file_is_made_without_logins_and_kept_for_its_owner() {
    let scratch = scratch("login-made");
    let path = scratch.0.join("config/auth.json");
    make(&path);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{}\n");
    #[cfg(unix)]
    {
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&path), mode(path.parent().unwrap())), (0o600, 0o700));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        save(&path, "github-copilot", json!({"type": "oauth"})).unwrap();
        assert_eq!(mode(&path), 0o600);
    }
    #[cfg(not(unix))]
    save(&path, "github-copilot", json!({"type": "oauth"})).unwrap();
    make(&path);
    assert_eq!(logged_in(&path).unwrap(), ["github-copilot"]);
    // Empty, as a sandbox shows it, it holds no logins.
    std::fs::write(&path, "").unwrap();
    assert!(saved(&path).unwrap().is_empty());
}

#[test]
fn api_keys_are_saved_trimmed_and_refused_when_they_cannot_be_sent() {
    let scratch = scratch("login-keys");
    let path = scratch.0.join("auth.json");
    save(
        &path,
        "github-copilot",
        json!({"type": "oauth", "access": "a"}),
    )
    .unwrap();
    let server = ["https://openrouter.ai:443".to_owned()];
    save_key(&path, "openrouter", "  sk-or-v1-abc\n", &server).unwrap();
    let saved = saved(&path).unwrap();
    assert_eq!(
        saved["openrouter"],
        json!({"type": "api_key", "key": "sk-or-v1-abc", "origins": server})
    );
    let only = Some(("sk-or-v1-abc", vec!["https://openrouter.ai:443"]));
    assert_eq!(key(&saved, "openrouter"), only);
    assert_eq!(key(&saved, "github-copilot"), None);
    assert_eq!(saved_keys(&path).unwrap(), ["openrouter"]);
    assert_eq!(logged_in(&path).unwrap(), ["github-copilot", "openrouter"]);
    for (refused, why) in [
        ("  ", "the key is empty"),
        ("sk-or\nv1", "without spaces"),
        ("sk or", "without spaces"),
        ("sk-é", "without spaces"),
    ] {
        let error = save_key(&path, "openrouter", refused, &server).unwrap_err();
        assert!(error.contains(why), "{refused:?}: {error}");
    }
    // Over plain http only to this machine, and only to a server the entry names.
    for (servers, why) in [
        (
            &["https://a:443", "http://10.0.0.5:80"][..],
            "at http://10.0.0.5:80, which",
        ),
        (
            &["http://localhost.example:80"],
            "at http://localhost.example:80",
        ),
        (&[], "names no server (baseUrl)"),
    ] {
        let servers: Vec<String> = servers.iter().map(|s| s.to_string()).collect();
        let error = save_key(&path, "openrouter", "sk", &servers).unwrap_err();
        assert!(error.contains(why), "{servers:?}: {error}");
    }
    let local = [
        "http://localhost:80",
        "http://127.0.0.2:8",
        "http://[::1]:9",
    ];
    let local: Vec<String> = local.iter().map(|s| s.to_string()).collect();
    save_key(&path, "local", "sk", &local).unwrap();
    assert_eq!(key(&super::saved(&path).unwrap(), "openrouter"), only);
    // A command that prints the key, as typed.
    save_key(&path, "local", " !pass show local key\n", &local).unwrap();
    let saved = super::saved(&path).unwrap();
    assert_eq!(key(&saved, "local").unwrap().0, "!pass show local key");
    let logins = Logins {
        auth: path.clone(),
        lists: scratch.0.join("logins"),
    };
    assert!(logout(&logins, "openrouter").unwrap());
    assert_eq!(saved_keys(&path).unwrap(), ["local"]);
    // A name from a models.json file is not a file's: removing its key removes nothing else.
    std::fs::create_dir_all(&logins.lists).unwrap();
    let outside = scratch.0.join("models.json");
    std::fs::write(&outside, "{}").unwrap();
    save_key(&path, "../models", "sk", &server).unwrap();
    assert!(logout(&logins, "../models").unwrap());
    assert!(outside.exists());
}

#[test]
fn a_file_that_cannot_be_read_is_left_as_it_is() {
    let scratch = scratch("login-broken");
    let path = scratch.0.join("auth.json");
    std::fs::write(&path, "{not json").unwrap();
    let changed = update::<_, String>(&path, false, |saved| {
        saved.insert("github-copilot".into(), json!({}));
        Ok(())
    });
    assert!(changed.unwrap_err().contains("auth.json"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{not json");
    assert!(saved(&scratch.0.join("missing.json")).unwrap().is_empty());
}
