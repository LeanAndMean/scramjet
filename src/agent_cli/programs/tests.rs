use super::*;
use sha2::{Digest, Sha256};
use std::{os::unix::fs::PermissionsExt, process::Command};

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sh(directory: &Path, script: &str) {
    let status = Command::new("sh")
        .args(["-c", script])
        .current_dir(directory)
        .status()
        .unwrap();
    assert!(status.success(), "{script}");
}

/// A clone holding a `models.json` with `release`, tagged `v0.2.2`, a release of it whose
/// archive holds a program printing `hello`, and a `gh` serving it; `sums` makes its
/// `SHA256SUMS` from the right one.
fn package(test: &str, release: &str, sums: fn(&str) -> String) -> (Scratch, PathBuf) {
    let scratch = std::env::temp_dir().join(format!(
        "scramjet-rs-programs-{test}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&scratch);
    let (clone, stage, assets) = (
        scratch.join("clone"),
        scratch.join("stage"),
        scratch.join("assets"),
    );
    for directory in [&clone, &stage, &assets] {
        fs::create_dir_all(directory).unwrap();
    }
    fs::write(
        clone.join("models.json"),
        format!(r#"{{"providersCommand": ["bin/tool", "providers"], "release": {release}}}"#),
    )
    .unwrap();
    sh(
        &clone,
        "git init -q && git add . && git -c user.name=t -c user.email=t@t commit -qm one \
             && git tag v0.2.2 && git -c user.name=t -c user.email=t@t commit -qm two \
             --allow-empty",
    );
    fs::write(stage.join("tool"), "#!/bin/sh\necho hello\n").unwrap();
    let name = update::archive_name("tool", "0.2.2", "x86_64");
    sh(
        &stage,
        &format!("tar -czf '{}/{name}' tool", assets.display()),
    );
    let hash: String = Sha256::digest(fs::read(assets.join(&name)).unwrap())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    fs::write(
        assets.join("SHA256SUMS"),
        sums(&format!("{hash}  {name}\n")),
    )
    .unwrap();
    let gh = scratch.join("gh");
    fs::write(
        &gh,
        format!(
            "#!/bin/sh\necho \"$*\" >> '{calls}'\ncase \"$*\" in\n\
                 *assets*) ls '{assets}' ;;\n\
                 'release download'*) while [ $# -gt 0 ]; do [ \"$1\" = --dir ] && cp '{assets}'/* \"$2\"; shift; done ;;\n\
                 esac\n",
            calls = scratch.join("calls").display(),
            assets = assets.display(),
        ),
    )
    .unwrap();
    fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
    (Scratch(scratch), clone)
}

const RELEASE: &str = r#"{"repository": "owner/tool", "program": "bin/tool"}"#;

fn calls(scratch: &Scratch) -> String {
    fs::read_to_string(scratch.0.join("calls")).unwrap_or_default()
}

#[test]
fn the_newest_tags_release_brings_the_program_once() {
    let (scratch, clone) = package("once", RELEASE, str::to_owned);
    let gh = scratch.0.join("gh");
    assert_eq!(missing(&clone), ["bin/tool"]);
    let (done, failed) = fetch_with(&gh, &clone, "x86_64");
    assert_eq!(
        (done, failed),
        (
            vec!["Downloaded bin/tool from release v0.2.2 of owner/tool".to_owned()],
            vec![]
        )
    );
    assert!(missing(&clone).is_empty());
    let program = clone.join("bin/tool");
    // Another test's child forked during the write holds the file open for a moment.
    let output = (0..100)
        .find_map(|_| match Command::new(&program).output() {
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(10));
                None
            }
            output => Some(output.unwrap()),
        })
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), "hello\n");
    assert_eq!(
        fs::metadata(&program).unwrap().permissions().mode() & 0o777,
        0o755
    );
    assert_eq!(
        fs::read_to_string(clone.join(".git").join(STAMP)).unwrap(),
        "v0.2.2 bin/tool\n"
    );
    assert!(calls(&scratch).contains(&format!(
        "release download v0.2.2 --repo owner/tool --pattern tool-0.2.2-x86_64-{}.tar.gz",
        std::env::consts::OS
    )));

    fs::remove_file(scratch.0.join("calls")).unwrap();
    assert_eq!(fetch_with(&gh, &clone, "x86_64"), (vec![], vec![]));
    assert_eq!(calls(&scratch), "");

    sh(&clone, "git tag v0.3.0");
    let (done, failed) = fetch_with(&gh, &clone, "x86_64");
    assert_eq!(
        failed,
        ["bin/tool: release v0.3.0 of owner/tool has no \
             tool-0.3.0-x86_64-linux.tar.gz for this platform"
            .replace("linux", std::env::consts::OS)]
    );
    assert!(done.is_empty());
    assert!(program.is_file());
}

#[test]
fn a_wrong_checksum_another_platform_or_no_tag_brings_nothing() {
    let wrong_hash = |line: &str| format!("{}{}", "0".repeat(64), &line[64..]);
    let (scratch, clone) = package("hash", RELEASE, wrong_hash);
    let gh = scratch.0.join("gh");
    let (_, failed) = fetch_with(&gh, &clone, "x86_64");
    assert_eq!(failed.len(), 1);
    assert!(
        failed[0].contains("does not match its checksum"),
        "{failed:?}"
    );
    let (_, failed) = fetch_with(&gh, &clone, "aarch64");
    assert!(
        failed[0].contains("has no tool-0.2.2-aarch64-"),
        "{failed:?}"
    );
    sh(&clone, "git tag -d v0.2.2 >/dev/null");
    let (_, failed) = fetch_with(&gh, &clone, "x86_64");
    assert_eq!(
        failed,
        [
            "bin/tool: no vX.Y.Z tag in the clone's history, so no release to take it from; \
              build it from the package's source"
        ]
    );
    assert!(!clone.join("bin").exists());
    assert!(!clone.join(".git").join(STAMP).exists());
}

#[test]
fn a_release_entry_must_name_a_repository_and_a_path_inside() {
    for release in [
        r#"{"repository": "owner/tool", "program": "../tool"}"#,
        r#"{"repository": "owner/tool", "program": "/bin/tool"}"#,
        r#"{"repository": "owner/tool", "program": ""}"#,
        r#"{"repository": "--repo=x/y", "program": "tool"}"#,
        r#"{"repository": "owner", "program": "tool"}"#,
        r#""owner/tool""#,
    ] {
        let (scratch, clone) = package("wrong", release, str::to_owned);
        let (done, failed) = fetch_with(&scratch.0.join("gh"), &clone, "x86_64");
        assert!(done.is_empty(), "{release}");
        assert_eq!(
            failed,
            [
                "models.json: release must be {\"repository\": \"OWNER/REPO\", \"program\": \
                  \"PATH\"}, PATH relative and inside the package"
            ],
            "{release}"
        );
        assert_eq!(calls(&scratch), "", "{release}");
    }
}
