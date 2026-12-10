use super::*;

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_failure_names_gits_version_and_an_old_one_asks_for_an_update() {
    let status = "exit code: 128";
    assert_eq!(
        failed("clone", &status, Some("2.10.0.windows.1".into())),
        format!("git clone failed (exit code: 128); git 2.10.0.windows.1 is too old: {GET_GIT}")
    );
    assert_eq!(
        failed("clone", &status, Some("2.56.0".into())),
        "git clone failed (exit code: 128; git 2.56.0)"
    );
    assert_eq!(
        failed("clone", &status, Some("2.39.5 (Apple Git-154)".into())),
        "git clone failed (exit code: 128; git 2.39.5 (Apple Git-154))"
    );
    assert_eq!(
        failed("clone", &status, None),
        "git clone failed (exit code: 128)"
    );
}

fn parsed(text: &str) -> (String, String, String, Option<String>) {
    let source = Source::parse(text).unwrap().unwrap();
    assert_eq!(source.written, text.trim());
    (
        source.repository,
        source.host,
        source.path,
        source.reference,
    )
}

#[test]
fn sources_are_read_as_scramjet_reads_them() {
    let owned = |r: &str, h: &str, p: &str, at: Option<&str>| {
        (r.into(), h.into(), p.into(), at.map(str::to_owned))
    };
    assert_eq!(
        parsed("git:github.com/LeanAndMean/scramjet"),
        owned(
            "https://github.com/LeanAndMean/scramjet",
            "github.com",
            "LeanAndMean/scramjet",
            None
        )
    );
    assert_eq!(
        parsed(" git:github.com/user/repo@v1 "),
        owned(
            "https://github.com/user/repo",
            "github.com",
            "user/repo",
            Some("v1")
        )
    );
    assert_eq!(
        parsed("git:git@github.com:user/repo.git@main"),
        owned(
            "git@github.com:user/repo.git",
            "github.com",
            "user/repo",
            Some("main")
        )
    );
    assert_eq!(
        parsed("https://github.com/user/repo.git"),
        owned(
            "https://github.com/user/repo.git",
            "github.com",
            "user/repo",
            None
        )
    );
    assert_eq!(
        parsed("ssh://git@host.example:2222/group/sub/repo@abc123"),
        owned(
            "ssh://git@host.example:2222/group/sub/repo",
            "host.example",
            "group/sub/repo",
            Some("abc123")
        )
    );
    assert_eq!(
        parsed("git://host.example/user/repo"),
        owned(
            "git://host.example/user/repo",
            "host.example",
            "user/repo",
            None
        )
    );
    assert_eq!(
        parsed("file:///srv/git/repo.git"),
        owned(
            "file:///srv/git/repo.git",
            "localhost",
            "srv/git/repo",
            None
        )
    );
    assert_eq!(
        Source::parse("git:github.com/user/repo@v1")
            .unwrap()
            .unwrap()
            .identity(),
        "git:github.com/user/repo"
    );
    assert_eq!(
        Source::parse("git:git@github.com:user/repo")
            .unwrap()
            .unwrap()
            .clone_directory(Path::new("/clones")),
        Path::new("/clones/github.com/user/repo")
    );
    assert_eq!(
        Source::parse("file:///C:/repos/kit")
            .unwrap()
            .unwrap()
            .clone_directory(Path::new("/clones")),
        Path::new("/clones/localhost/C/repos/kit")
    );
    assert!(
        Source::parse("git:host.example/user\\..\\..\\x/repo")
            .is_some_and(|parsed| parsed.is_err())
    );
}

#[test]
fn only_clones_inside_the_directory_of_clones_are_deleted() {
    let scratch = std::env::temp_dir().join(format!("scramjet-packages-{}", std::process::id()));
    let _ = fs::remove_dir_all(&scratch);
    let _guard = Scratch(scratch.clone());
    let root = scratch.join("git");
    let made = |path: &str| {
        let path = scratch.join(path);
        fs::create_dir_all(&path).unwrap();
        path
    };
    let (clone, kept) = (
        made("git/host/user/repo/.git"),
        made("git/host/user/kept/.git"),
    );
    delete(clone.parent().unwrap(), &root).unwrap();
    assert!(!scratch.join("git/host/user/repo").exists());
    assert!(kept.exists());
    delete(kept.parent().unwrap(), &root).unwrap();
    assert_eq!(fs::read_dir(&root).unwrap().count(), 0);

    let outside = made("outside/.git");
    made("git/host/user");
    let plain = made("git/host/user/plain");
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut refused = vec![plain.clone(), root.clone(), scratch.join("outside")];
    #[cfg(unix)]
    {
        let link = root.join("host/user/link");
        std::os::unix::fs::symlink(outside.parent().unwrap(), &link).unwrap();
        refused.push(link);
    }
    for directory in &refused {
        assert_eq!(
            delete(directory, &root),
            Err(format!(
                "{} is not a clone in {}; left as it is",
                directory.display(),
                root.display()
            ))
        );
    }
    assert!(outside.exists() && plain.exists());
    assert_eq!(delete(&root.join("host/user/missing"), &root), Ok(()));
}

#[test]
fn directories_are_not_sources_and_wrong_ones_say_why() {
    for directory in [
        "~/repos/scramjet",
        "./sets",
        "/srv/git/repo.git",
        "github.com/u/r",
    ] {
        assert_eq!(Source::parse(directory), None, "{directory}");
    }
    let forms = "not a repository: git:HOST/USER/REPO, git:git@HOST:USER/REPO or a git URL";
    for (text, why) in [
        ("git:user/repo", forms),
        ("git:github.com/repo", forms),
        ("git:github.com/user/../../etc", forms),
        ("https://github.com/user/./repo", forms),
        ("https://../user/repo", forms),
        ("file:///repo", forms),
        (
            "npm:@scope/pi-tool",
            "an npm package, which only Scramjet 1 installs",
        ),
        (
            "ftp://host/user/repo",
            "git URLs start https://, http://, ssh://, git:// or file://",
        ),
        (
            "git:github.com/user/repo@",
            "\"\" is not a branch, tag or commit",
        ),
        (
            "git:github.com/user/repo@--upload-pack=x",
            "\"--upload-pack=x\" is not a branch, tag or commit",
        ),
    ] {
        assert_eq!(
            Source::parse(text),
            Some(Err(format!("{text}: {why}"))),
            "{text}"
        );
    }
}
