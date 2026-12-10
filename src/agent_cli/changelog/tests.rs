use super::*;

const CHANGELOG: &str = "# Changelog\n\nIntro.\n\n## Unreleased\n\n### Added\n\n- c\n\n\
                             ## 1.10.0 — Three\n\n- c\n\n## 1.9.1 — Two\n\n- b\n\n\
                             ## 1.2.0 — One\n\n- a\n";

#[test]
fn release_notes_start_at_the_first_released_version() {
    let changelog = "# Changelog\n\nIntro.\n\n## Unreleased\n\n## 1.2.0 — Two\n\n\
                         - b\n\n## 1.1.0 — One\n\n- a\n";
    assert_eq!(
        released_in(changelog),
        "## 1.2.0 — Two\n\n- b\n\n## 1.1.0 — One\n\n- a"
    );
    assert_eq!(released_in("# Changelog\n\n## Unreleased\n"), "");
    let version = format!("## {} — ", env!("CARGO_PKG_VERSION"));
    assert!(released().starts_with(&version), "{}", &released()[..80]);
}

#[test]
fn whats_new_holds_the_versions_after_the_last_one_run_compared_as_numbers() {
    let headings = |last| {
        newer(CHANGELOG, last).map(|versions| {
            (versions.into_iter())
                .map(|version| version.heading)
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(
        headings("1.2.0").unwrap(),
        ["1.10.0 — Three", "1.9.1 — Two"]
    );
    assert_eq!(headings("1.9.1").unwrap(), ["1.10.0 — Three"]);
    assert_eq!(headings("1.10.0"), None);
    assert_eq!(headings("2.0.0"), None);
    assert_eq!(headings("nonsense").unwrap().len(), 3);
    let shown = view("What's new", &newer(CHANGELOG, "1.2.0").unwrap(), false);
    assert_eq!(
        shown.report(),
        "## 1.10.0 — Three\n\n- c\n\n## 1.9.1 — Two\n\n- b"
    );
    let collapsed = view("What's new", &newer(CHANGELOG, "1.2.0").unwrap(), true);
    assert_eq!(
        collapsed.report(),
        "- **1.10.0** — Three\n- **1.9.1** — Two"
    );
}

#[test]
fn a_part_heading_goes_with_the_first_version_under_it() {
    let changelog = "# Changelog\n\n## Unreleased\n\n## 2.0.0 — Two\n\n- b\n\n\
                         # Old\n\nBefore 2.0.\n\n## 1.1.0 — One\n\n- a\n\n## 1.0.0 — Zero\n";
    let versions = versions(changelog);
    let parts: Vec<_> = versions.iter().map(|version| version.part).collect();
    assert_eq!(parts, [None, Some("# Old\n\nBefore 2.0."), None]);
    assert_eq!(versions[0].text, "## 2.0.0 — Two\n\n- b");
    let shown = view("Changelog", &versions, false);
    assert_eq!(
        shown.report(),
        "## 2.0.0 — Two\n\n- b\n\n# Old\n\nBefore 2.0.\n\n## 1.1.0 — One\n\n- a\n\n\
             ## 1.0.0 — Zero"
    );
    let collapsed = view("Changelog", &versions, true);
    assert_eq!(
        collapsed.report(),
        "- **2.0.0** — Two\n\n**Old**\n\n- **1.1.0** — One\n- **1.0.0** — Zero"
    );
    let newer = newer(changelog, "1.1.0").unwrap();
    assert_eq!(
        view("What's new", &newer, false).report(),
        "## 2.0.0 — Two\n\n- b"
    );
}

#[test]
fn the_built_in_changelog_reads_as_versions_newest_first() {
    let versions = versions(super::CHANGELOG);
    assert_eq!(versions[0].number, parsed(env!("CARGO_PKG_VERSION")));
    assert!(versions.len() > 100);
    assert!(
        versions
            .windows(2)
            .all(|pair| pair[0].number > pair[1].number)
    );
    assert!(
        versions
            .iter()
            .all(|version| version.text.starts_with("## "))
    );
    let old = versions
        .iter()
        .find(|version| version.number[0] == 0)
        .unwrap();
    assert!(old.part.unwrap().starts_with("# scramjet-rs\n"));
    assert_eq!(
        versions
            .iter()
            .filter(|version| version.part.is_some())
            .count(),
        1
    );
}
