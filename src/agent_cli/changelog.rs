//! What changed in each version, from the `CHANGELOG.md` built in: `/changelog`, and What's new
//! at the first start after the version changed, as Scramjet's.
use super::report::{ReportView, Tab};

const CHANGELOG: &str = include_str!("../../CHANGELOG.md");

/// A released version's section.
#[derive(Debug, PartialEq)]
struct Version<'a> {
    number: [u64; 3],
    /// Its heading without `## `: `0.123.0 — Title`.
    heading: &'a str,
    /// The part (a `# ` heading and its text) this version is the first of, as `# scramjet-rs`.
    part: Option<&'a str>,
    /// The whole section, its heading included.
    text: &'a str,
}

/// The built-in changelog's released versions, newest first, without its own heading and the
/// section of what is not released yet.
pub(super) fn released() -> &'static str {
    released_in(CHANGELOG)
}

fn released_in(changelog: &str) -> &str {
    let start = (changelog.match_indices("\n## ").map(|(at, _)| at + 1))
        .find(|&at| changelog[at + 3..].starts_with(|c: char| c.is_ascii_digit()));
    start.map_or("", |at| changelog[at..].trim_end())
}

fn versions(changelog: &str) -> Vec<Version<'_>> {
    let released = released_in(changelog);
    let starts: Vec<usize> = std::iter::once(0)
        .chain(
            (released.match_indices('\n').map(|(at, _)| at + 1)).filter(|&at| {
                released[at..].starts_with("## ") || released[at..].starts_with("# ")
            }),
        )
        .collect();
    let ends = starts.iter().skip(1).copied().chain([released.len()]);
    let mut part = None;
    let mut versions = Vec::new();
    for (&start, end) in starts.iter().zip(ends) {
        let text = released[start..end].trim_end();
        if text.starts_with("# ") {
            part = Some(text);
            continue;
        }
        let Some(heading) = text
            .lines()
            .next()
            .and_then(|line| line.strip_prefix("## "))
        else {
            continue;
        };
        let number = heading.split_whitespace().next().unwrap_or_default();
        if number.starts_with(|c: char| c.is_ascii_digit()) {
            versions.push(Version {
                number: parsed(number),
                heading,
                part: part.take(),
                text,
            });
        }
    }
    versions
}

/// `0.123.0` as its three numbers, a missing or unreadable one 0, as Scramjet reads them.
fn parsed(version: &str) -> [u64; 3] {
    let mut parts = version.split('.').map(|part| part.parse().unwrap_or(0));
    [(); 3].map(|()| parts.next().unwrap_or(0))
}

/// A view of `versions`: each whole, or with `collapse` its title line first.
fn view(title: &str, versions: &[Version], collapse: bool) -> ReportView {
    let mut summary = String::new();
    let mut details = String::new();
    for version in versions {
        if let Some(part) = version.part {
            let name = part
                .lines()
                .next()
                .unwrap_or_default()
                .trim_start_matches("# ");
            summary.push_str(&format!("\n\n**{name}**\n"));
            details.push_str(&format!("\n\n{part}"));
        }
        let item = match version.heading.split_once(' ') {
            Some((number, rest)) => format!("- **{number}** {}", rest.trim()),
            None => format!("- **{}**", version.heading),
        };
        summary.push_str(&format!("\n{item}"));
        details.push_str(&format!("\n\n{}", version.text));
    }
    let tabs = vec![Tab {
        name: title.to_owned(),
        summary: summary.trim().to_owned(),
        details: details.trim().to_owned(),
    }];
    ReportView::new(title, "titles", tabs, 0, !collapse).markdown()
}

/// `/changelog` on the full screen: every released version.
pub(super) fn whole(collapse: bool) -> ReportView {
    view("Changelog", &versions(CHANGELOG), collapse)
}

/// What's new since `last`, the version last run: the versions after it, if any.
pub(super) fn whats_new(last: &str, collapse: bool) -> Option<ReportView> {
    newer(CHANGELOG, last).map(|versions| view("What's new", &versions, collapse))
}

fn newer<'a>(changelog: &'a str, last: &str) -> Option<Vec<Version<'a>>> {
    let last = parsed(last);
    let newer: Vec<Version> = (versions(changelog).into_iter())
        .filter(|version| version.number > last)
        .collect();
    (!newer.is_empty()).then_some(newer)
}

#[cfg(test)]
mod tests;
