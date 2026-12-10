use super::*;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::sync::{Arc, Mutex};

struct Release {
    directory: PathBuf,
    releases: String,
    program: PathBuf,
    requests: Arc<Mutex<Vec<String>>>,
    /// What the server lists, and the release its `latest` names, if any.
    listing: Arc<Mutex<Value>>,
    latest: Arc<Mutex<Option<Value>>>,
}

impl Drop for Release {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

/// A scratch directory holding the program to replace, and a local server listing a draft,
/// an older release and the release of `tag`, whose program prints `says` and whose assets
/// redirect to where their files are, as GitHub's do.
fn release(test: &str, tag: &str, says: &str, sums: impl Fn(&str) -> String) -> Release {
    let directory = std::env::temp_dir().join(format!(
        "scramjet-update-test-{test}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&directory);
    let (stage, assets) = (directory.join("stage"), directory.join("assets"));
    fs::create_dir_all(&stage).unwrap();
    fs::create_dir_all(&assets).unwrap();
    let staged = stage.join(PROGRAM);
    fs::write(&staged, format!("#!/bin/sh\necho {says}\n")).unwrap();
    fs::set_permissions(&staged, fs::Permissions::from_mode(0o755)).unwrap();
    fs::create_dir(stage.join("scramjet-licenses")).unwrap();
    fs::write(stage.join("scramjet-licenses/LICENSE"), "Apache License\n").unwrap();
    let name = archive_name("scramjet", tag.trim_start_matches('v'), "x86_64");
    let made = Command::new("tar")
        .arg("-czf")
        .arg(assets.join(&name))
        .arg("-C")
        .arg(&stage)
        .args(["scramjet-licenses", PROGRAM])
        .status()
        .unwrap();
    assert!(made.success());
    let hash: String = Sha256::digest(fs::read(assets.join(&name)).unwrap())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    fs::write(
        assets.join("SHA256SUMS"),
        sums(&format!("{hash}  {name}\n")),
    )
    .unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let asset = |file: &str| serde_json::json!({"name": file, "browser_download_url": format!("{base}/download/{tag}/{file}")});
    let listing = serde_json::json!([
        {"tag_name": "v99.0.0", "draft": true, "assets": [asset(&name)]},
        {"tag_name": tag, "prerelease": true, "assets": [asset(&name), asset("SHA256SUMS")]},
        {"tag_name": "v0.1.0", "assets": []},
    ]);
    let requests = Arc::new(Mutex::new(Vec::new()));
    let (listing, latest) = (
        Arc::new(Mutex::new(listing)),
        Arc::new(Mutex::new(None::<Value>)),
    );
    let (served, logged) = (assets.clone(), requests.clone());
    let (listed, named) = (listing.clone(), latest.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let request = lines.next().unwrap().unwrap();
            while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
            let path = request.split(' ').nth(1).unwrap().to_owned();
            logged.lock().unwrap().push(path.clone());
            let (status, header, body) = match path.split('/').collect::<Vec<_>>()[..] {
                ["", "releases"] => {
                    let listed = listed.lock().unwrap().to_string();
                    (200, String::new(), listed.into_bytes())
                }
                ["", "releases", "latest"] => match &*named.lock().unwrap() {
                    Some(latest) => (200, String::new(), latest.to_string().into_bytes()),
                    None => (404, String::new(), vec![]),
                },
                ["", "download", _, file] => (302, format!("Location: /assets/{file}\r\n"), vec![]),
                ["", "assets", file] => (200, String::new(), fs::read(served.join(file)).unwrap()),
                _ => (404, String::new(), vec![]),
            };
            let head = format!(
                "HTTP/1.1 {status} X\r\n{header}Content-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    let program = directory.join(PROGRAM);
    fs::write(&program, "old").unwrap();
    Release {
        directory,
        releases: format!("{base}/releases"),
        program,
        requests,
        listing,
        latest,
    }
}

fn requests(release: &Release) -> Vec<String> {
    release.requests.lock().unwrap().clone()
}

fn leftovers(release: &Release) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(&release.directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_newer_release_replaces_the_program_after_its_checks() {
    for (test, tag, running) in [
        ("newer", "v0.10.0", "0.9.3"),
        ("from-0.x", "v2.140.0", "0.140.0"),
        ("later", "v2.141.0", "2.140.0"),
        ("alpha", "v2.0.0-alpha.10", "2.0.0-alpha.9"),
    ] {
        let latest = &tag[1..];
        let release = release(test, tag, latest, str::to_owned);
        let said = replace(
            &release.releases,
            &release.program,
            running,
            "x86_64",
            false,
        )
        .unwrap();
        assert!(
            said.starts_with(&format!("Updated scramjet: {running}..{latest} (")),
            "{said}"
        );
        assert_eq!(
            fs::read_to_string(&release.program).unwrap(),
            format!("#!/bin/sh\necho {latest}\n")
        );
        let mode = fs::metadata(&release.program).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
        let name = archive_name("scramjet", latest, "x86_64");
        assert_eq!(
            requests(&release),
            [
                "/releases".to_owned(),
                "/releases/latest".to_owned(),
                format!("/download/{tag}/SHA256SUMS"),
                "/assets/SHA256SUMS".to_owned(),
                format!("/download/{tag}/{name}"),
                format!("/assets/{name}"),
            ]
        );
        assert_eq!(leftovers(&release), ["assets", PROGRAM, "stage"]);
    }
}

#[test]
fn a_release_list_lagging_behind_latest_takes_latest() {
    let release = release("lagging", "v2.466.0", "2.466.0", str::to_owned);
    let mut listing = release.listing.lock().unwrap();
    let new = listing[1].take();
    *listing = serde_json::json!([{"tag_name": "v2.463.1", "assets": []}]);
    drop(listing);
    let running = "2.463.1";
    let said = replace(
        &release.releases,
        &release.program,
        running,
        "x86_64",
        false,
    );
    assert_eq!(
        said.unwrap(),
        "scramjet 2.463.1 is up to date (newest release v2.463.1)"
    );
    *release.latest.lock().unwrap() = Some(new);
    let said = replace(
        &release.releases,
        &release.program,
        running,
        "x86_64",
        false,
    );
    assert!(
        said.unwrap()
            .starts_with("Updated scramjet: 2.463.1..2.466.0 (")
    );
    // The start's check likewise.
    let file = release.directory.join("state/version.json");
    start_check_in(&file, &release.releases, "2.466.0", 1000, "")
        .1
        .unwrap()
        .join()
        .unwrap();
    let found: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(
        found,
        serde_json::json!({"checked": 1000, "latest": "2.466.0"})
    );
    // An older `latest`, as a prerelease newer than it is not, leaves the list's newest.
    release.listing.lock().unwrap()[0]["tag_name"] = "v2.467.0-rc.1".into();
    let said = replace(
        &release.releases,
        &release.program,
        "2.467.0-rc.1",
        "x86_64",
        false,
    );
    assert_eq!(
        said.unwrap(),
        "scramjet 2.467.0-rc.1 is up to date (newest release v2.467.0-rc.1)"
    );
}

#[test]
fn the_same_or_an_older_release_downloads_nothing() {
    for (test, tag, running) in [
        ("same", "v2.140.0", "2.140.0"),
        ("older", "v2.140.0", "2.141.0"),
        ("final", "v2.0.0-alpha.3", "2.0.0"),
    ] {
        let release = release(test, tag, &tag[1..], str::to_owned);
        let said = replace(
            &release.releases,
            &release.program,
            running,
            "x86_64",
            false,
        )
        .unwrap();
        assert_eq!(
            said,
            format!("scramjet {running} is up to date (newest release {tag})")
        );
        assert_eq!(fs::read_to_string(&release.program).unwrap(), "old");
        assert_eq!(requests(&release), ["/releases", "/releases/latest"]);
    }
}

#[test]
fn force_replaces_the_program_with_the_newest_release_whatever_it_is() {
    for (test, tag, running) in [
        ("forced-same", "v2.140.0", "2.140.0"),
        ("forced-older", "v2.140.0", "2.141.0"),
    ] {
        let release = release(test, tag, &tag[1..], str::to_owned);
        let said = replace(&release.releases, &release.program, running, "x86_64", true).unwrap();
        let latest = &tag[1..];
        assert!(
            said.starts_with(&format!("Updated scramjet: {running}..{latest} (")),
            "{said}"
        );
        assert_eq!(
            fs::read_to_string(&release.program).unwrap(),
            format!("#!/bin/sh\necho {latest}\n")
        );
    }
}

#[test]
fn a_wrong_checksum_or_version_replaces_nothing() {
    let wrong_hash = |line: &str| format!("{}{}", "0".repeat(64), &line[64..]);
    let other_file = |line: &str| line.replace("scramjet-", "other-");
    type Sums<'a> = &'a dyn Fn(&str) -> String;
    let cases: [(&str, &str, Sums, &str); 3] = [
        (
            "hash",
            "0.10.0",
            &wrong_hash,
            "does not match its checksum in SHA256SUMS",
        ),
        (
            "listed",
            "0.10.0",
            &other_file,
            "SHA256SUMS of release v0.10.0 does not list",
        ),
        (
            "says",
            "0.9.0",
            &str::to_owned,
            "the downloaded program says \"0.9.0\" rather than 0.10.0",
        ),
    ];
    for (test, says, sums, problem) in cases {
        let release = release(test, "v0.10.0", says, sums);
        let error = replace(
            &release.releases,
            &release.program,
            "0.9.3",
            "x86_64",
            false,
        )
        .unwrap_err();
        assert!(error.contains(problem), "{test}: {error}");
        assert_eq!(fs::read_to_string(&release.program).unwrap(), "old");
        assert_eq!(leftovers(&release), ["assets", PROGRAM, "stage"]);
    }
}

#[test]
fn a_release_without_this_platform_or_an_unreachable_list_says_so() {
    let release = release("platform", "v0.10.0", "0.10.0", str::to_owned);
    let error = replace(
        &release.releases,
        &release.program,
        "0.9.3",
        "riscv64",
        false,
    )
    .unwrap_err();
    assert_eq!(
        error,
        format!(
            "release v0.10.0 of LeanAndMean/scramjet has no {} for this platform",
            archive_name("scramjet", "0.10.0", "riscv64")
        )
    );
    let gone = release.releases.replace("/releases", "/gone");
    let error = replace(&gone, &release.program, "0.9.3", "x86_64", false).unwrap_err();
    assert_eq!(
        error,
        "LeanAndMean/scramjet's release list answered HTTP 404"
    );
    assert_eq!(fs::read_to_string(&release.program).unwrap(), "old");
}

#[test]
fn the_start_says_what_the_last_daily_check_found() {
    let release = release("start", "v2.142.0", "2.142.0", str::to_owned);
    let file = release.directory.join("state/version.json");
    let read = || serde_json::from_slice::<Value>(&fs::read(&file).unwrap()).unwrap();
    let at = |now: u64, current: &str| {
        start_check_in(
            &file,
            &release.releases,
            current,
            now,
            "`scramjet update self` installs it",
        )
    };
    let (said, check) = at(1000, "2.141.0");
    assert_eq!(said, None);
    check.unwrap().join().unwrap();
    assert_eq!(
        read(),
        serde_json::json!({"checked": 1000, "latest": "2.142.0"})
    );
    let (said, check) = at(1000 + CHECK_EVERY - 1, "2.141.0");
    assert_eq!(
        said.unwrap(),
        "Update available: scramjet 2.142.0 (this is 2.141.0); `scramjet update self` installs it"
    );
    assert!(check.is_none());
    for current in ["2.142.0", "2.143.0", "not a version"] {
        assert_eq!(at(2000, current).0, None, "{current}");
    }
    assert_eq!(requests(&release), ["/releases", "/releases/latest"]);
    let gone = release.releases.replace("/releases", "/gone");
    let (said, check) = start_check_in(&file, &gone, "2.141.0", 1000 + CHECK_EVERY, "");
    assert!(said.is_some());
    check.unwrap().join().unwrap();
    assert_eq!(
        read(),
        serde_json::json!({
            "checked": 1000 + CHECK_EVERY,
            "latest": "2.142.0",
            "error": "LeanAndMean/scramjet's release list answered HTTP 404",
        })
    );
    let (_, check) = at(500, "2.141.0");
    assert!(check.is_some(), "a clock set back checks again");
    check.unwrap().join().unwrap();
    fs::write(&file, "{not json").unwrap();
    let (said, check) = at(600, "2.141.0");
    assert_eq!(said, None);
    check.unwrap().join().unwrap();
    assert_eq!(read()["latest"], "2.142.0");
}

#[test]
fn gh_missing_says_to_install_it() {
    let missing = download(Path::new("/nonexistent/gh"), "o/r", "v1", "a.tar.gz");
    assert!(
        (missing.unwrap_err())
            .contains("install it (https://cli.github.com), then run `gh auth login`")
    );
}

#[cfg(unix)]
#[test]
fn gh_failing_says_why_and_the_step_that_fixes_it() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new().unwrap();
    // Each `gh`: what `release view`, `api user` and `api repos/o/r` print and exit with.
    let gh = |name: &str, release: &str, user: &str, repository: &str| {
        let path = scratch.0.join(name);
        let script = format!(
            "#!/bin/sh\ncase \"$1 $2\" in\n'release view') {release};;\n'api user') {user};;\n\
                 'api repos/o/r') {repository};;\nesac\nexit 9\n"
        );
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        // Another test's fork can hold the script open for writing for a moment.
        loop {
            let error = download(&path, "o/r", "v1", "a.tar.gz").unwrap_err();
            if !error.contains("os error 26") {
                break error;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };
    let not_signed_in = "`gh` is not signed in to GitHub: run `gh auth login`, with an \
                             account that can read o/r";
    let no_login = "echo 'To get started with GitHub CLI, please run:  gh auth login' >&2; exit 4";
    assert_eq!(gh("none", no_login, "exit 9", "exit 9"), not_signed_in);
    let bad = "echo 'gh: Bad credentials (HTTP 401)' >&2; exit 1";
    let failed = "echo 'non-200 OK status code: 404 Not Found' >&2; exit 1";
    assert_eq!(gh("expired", failed, bad, "exit 9"), not_signed_in);
    let me = "echo me; exit 0";
    let unread = "echo 'gh: Not Found (HTTP 404)' >&2; exit 1";
    assert_eq!(
        gh("other", failed, me, unread),
        "`gh` is signed in as me, who cannot read o/r: run `gh auth login` with an account \
             that can, or ask its owners for access"
    );
    let untagged = "echo 'release not found' >&2; exit 1";
    assert_eq!(
        gh("untagged", untagged, me, "exit 0"),
        "gh release view failed: release not found"
    );
    assert_eq!(
        gh("silent", "exit 1", me, "exit 0"),
        "gh release view failed (exit status: 1)"
    );
}

#[test]
fn the_newest_is_by_version_drafts_left_out() {
    let newest = |tags: serde_json::Value| newest(&tags).map(|(version, _)| version.to_string());
    let tags = serde_json::json!([
        {"tag_name": "v2.0.0-alpha.9"},
        {"tag_name": "v2.0.0-alpha.10", "prerelease": true},
        {"tag_name": "v0.117.0"},
        {"tag_name": "v3.0.0", "draft": true},
        {"tag_name": "not-a-version"},
    ]);
    assert_eq!(newest(tags).unwrap(), "2.0.0-alpha.10");
    let tags =
        serde_json::json!([{"tag_name": "v2.140.0"}, {"tag_name": "v2.99.1", "prerelease": true}]);
    assert_eq!(newest(tags).unwrap(), "2.140.0");
    assert_eq!(newest(serde_json::json!([])), None);
}
