//! What the program carries with it, as Scramjet 1's npm package carries its `scramjet` set and
//! README: the `scramjet` command set (`/scramjet:troubleshoot`, the command-authoring agents and
//! skill) and the README its instructions point to, with the guides it links. A build run from
//! its checkout uses the checkout's files; a release, which has none, writes its own under
//! `$XDG_DATA_HOME/scramjet/builtin` and uses those.
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The checkout this program was built from.
const CHECKOUT: &str = env!("CARGO_MANIFEST_DIR");

macro_rules! set_files {
    ($($path:literal),* $(,)?) => {
        &[$(($path, include_str!(concat!("../../sets/scramjet/", $path)))),*]
    };
}

/// The `scramjet` set's files, by their paths in the set.
const SET: &[(&str, &str)] = set_files![
    "set.yaml",
    "commands/bug.md",
    "commands/troubleshoot.md",
    "agents/command-architect.md",
    "agents/command-failure-analyst.md",
    "agents/command-reviewer.md",
    "agents/command-set-explorer.md",
    "agents/explore.md",
    "agents/general-purpose.md",
    "agents/independent-command-assessor.md",
    "agents/instruction-semantics-analyzer.md",
    "skills/reading-past-sessions/SKILL.md",
    "skills/setting-up-command-sets/SKILL.md",
    "skills/writing-scramjet-commands/SKILL.md",
];

macro_rules! doc_files {
    ($($path:literal),* $(,)?) => {
        &[$(($path, include_str!(concat!("../../", $path)))),*]
    };
}

/// The README and the documents it links for users, by their paths in the checkout.
const DOCS: &[(&str, &str)] = doc_files![
    "README.md",
    "SECURITY.md",
    "docs/TERMINALS.md",
    "docs/guide/acp.md",
    "docs/guide/command-sets.md",
    "docs/guide/compatibility.md",
    "docs/guide/concepts.md",
    "docs/guide/configuration.md",
    "docs/guide/getting-started.md",
    "docs/guide/install.md",
    "docs/guide/migration.md",
    "docs/guide/privacy.md",
    "docs/guide/providers.md",
    "docs/guide/sessions.md",
    "docs/guide/settings.md",
    "docs/guide/troubleshooting.md",
];

/// Where a release writes what it carries.
fn written() -> Option<PathBuf> {
    let data = crate::os::base_directory("XDG_DATA_HOME", ".local/share")?;
    Some(data.join("scramjet").join("builtin"))
}

/// The documents a read is of, by their paths in the checkout (`docs/guide/install.md`), when
/// `path` is the checkout's copy of one or the one a release writes.
pub(super) fn document(path: &Path) -> Option<&'static str> {
    let roots = [Some(PathBuf::from(CHECKOUT)), written()];
    DOCS.iter().map(|(relative, _)| *relative).find(|relative| {
        (roots.iter().flatten()).any(|root| path == crate::os::join(root, relative))
    })
}

/// The README for the instructions: the checkout's when it is there, else the one written for
/// this version with its documents; `None` when neither can be had.
pub(super) fn readme() -> Option<PathBuf> {
    let checkout = crate::os::join(Path::new(CHECKOUT), "README.md");
    if checkout.is_file() {
        return Some(checkout);
    }
    let root = written()?;
    write_documents(&root).ok()?;
    Some(root.join("README.md"))
}

/// Writes the documents under `root`, removing the guides of an older version, but not the
/// `scramjet` set beside them.
fn write_documents(root: &Path) -> io::Result<()> {
    write(root, DOCS, false)?;
    let kept: Vec<PathBuf> = (DOCS.iter())
        .map(|(relative, _)| crate::os::join(root, relative))
        .collect();
    remove_others(&root.join("docs"), &kept);
    Ok(())
}

/// The directory of the `scramjet` set, or why there is none.
pub(super) fn set() -> Result<PathBuf, String> {
    let checkout = crate::os::join(Path::new(CHECKOUT), "sets/scramjet");
    if checkout.join("set.yaml").is_file() {
        return Ok(checkout);
    }
    let root = written()
        .ok_or("neither XDG_DATA_HOME nor HOME is set")?
        .join("scramjet");
    write(&root, SET, true).map_err(|error| format!("{}: {error}", root.display()))?;
    Ok(root)
}

/// Writes `files` under `root` where they differ, each through a file renamed over it, so that
/// another process reads it whole; with `prune`, removes the other files there, those of an
/// older version.
fn write(root: &Path, files: &[(&str, &str)], prune: bool) -> io::Result<()> {
    for (relative, content) in files {
        let path = crate::os::join(root, relative);
        if fs::read(&path).is_ok_and(|known| known == content.as_bytes()) {
            continue;
        }
        let directory = path.parent().unwrap_or(root);
        fs::create_dir_all(directory)?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let temporary = directory.join(format!(".{name}.{}.tmp", std::process::id()));
        fs::write(&temporary, content)?;
        if let Err(error) = fs::rename(&temporary, &path) {
            let _ = fs::remove_file(&temporary);
            return Err(error);
        }
    }
    if prune {
        let kept: Vec<PathBuf> = (files.iter())
            .map(|(relative, _)| crate::os::join(root, relative))
            .collect();
        remove_others(root, &kept);
    }
    Ok(())
}

/// Removes the files under `directory` not in `kept`, leaving hidden ones (another process's
/// file being written) and links alone.
fn remove_others(directory: &Path, kept: &[PathBuf]) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => remove_others(&path, kept),
            Ok(kind) if kind.is_file() && !kept.contains(&path) => {
                let _ = fs::remove_file(&path);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
