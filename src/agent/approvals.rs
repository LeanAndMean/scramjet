//! The project agents and project hooks the user approved running, remembered across sessions
//! as the SHA-256 of each file's text when they said yes, in
//! `$XDG_STATE_HOME/scramjet/approved-agents.json` and `approved-hooks.json` beside it
//! (`{"<file>": "<sha256>"}`). A file added or changed since is asked about again.

use super::subagent::Definition;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::{
    io,
    path::{Path, PathBuf},
};

/// Where approvals of project agents are kept.
pub(super) fn path() -> Option<PathBuf> {
    let state = super::session::records_directory().ok()?;
    Some(state.join("approved-agents.json"))
}

/// Where approvals of project hooks are kept, beside `agents`, those of project agents.
pub(super) fn hooks_path(agents: &Path) -> PathBuf {
    agents.with_file_name("approved-hooks.json")
}

/// The SHA-256 of an agent file's text, as approvals record it.
pub(super) fn digest(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

/// The approvals of a file; none when there is none or it cannot be read, so that every
/// project agent is asked about again.
pub(super) struct Approvals(Map<String, Value>);

impl Approvals {
    pub fn read(path: Option<&Path>) -> Self {
        let text = path.and_then(|path| std::fs::read_to_string(path).ok());
        match text.and_then(|text| serde_json::from_str(&text).ok()) {
            Some(Value::Object(files)) => Self(files),
            _ => Self(Map::new()),
        }
    }

    /// Whether `agent`'s file is approved as it is now.
    pub fn approved(&self, agent: &Definition) -> bool {
        self.file_approved(&agent.path, &agent.digest)
    }

    /// Whether `agent`'s file was approved, as it is now or before a change.
    pub fn known(&self, agent: &Definition) -> bool {
        self.file_known(&agent.path)
    }

    /// Whether `file`, whose text has `digest`, is approved as it is now.
    pub fn file_approved(&self, file: &Path, digest: &str) -> bool {
        self.0.get(&key(file)).and_then(Value::as_str) == Some(digest)
    }

    /// Whether `file` was approved, as it is now or before a change.
    pub fn file_known(&self, file: &Path) -> bool {
        self.0.contains_key(&key(file))
    }
}

/// Records `agents` as approved as they are now, keeping the other approvals in `path`.
pub(super) fn remember(path: &Path, agents: &[&Definition]) -> io::Result<()> {
    let files: Vec<(&Path, &str)> = (agents.iter())
        .map(|agent| (agent.path.as_path(), agent.digest.as_str()))
        .collect();
    remember_files(path, &files)
}

/// Records each file with the digest of its text as approved, keeping the other approvals in
/// `path`.
pub(super) fn remember_files(path: &Path, approved: &[(&Path, &str)]) -> io::Result<()> {
    let Approvals(mut files) = Approvals::read(Some(path));
    for (file, digest) in approved {
        files.insert(key(file), Value::String((*digest).to_owned()));
    }
    write(path, files)
}

/// Forgets the approvals of `forgotten`, keeping the others in `path`; how many there were.
pub(super) fn forget_files(path: &Path, forgotten: &[&Path]) -> io::Result<usize> {
    let Approvals(mut files) = Approvals::read(Some(path));
    let before = files.len();
    files.retain(|file, _| !forgotten.iter().any(|gone| key(gone) == *file));
    let count = before - files.len();
    if count > 0 {
        write(path, files)?;
    }
    Ok(count)
}

/// Forgets the approvals of the agent files in `directory`, keeping the others in `path`; how
/// many there were.
pub(super) fn forget(path: &Path, directory: &Path) -> io::Result<usize> {
    let Approvals(mut files) = Approvals::read(Some(path));
    let before = files.len();
    files.retain(|file, _| !Path::new(file).starts_with(directory));
    let forgotten = before - files.len();
    if forgotten > 0 {
        write(path, files)?;
    }
    Ok(forgotten)
}

fn write(path: &Path, files: Map<String, Value>) -> io::Result<()> {
    let text = serde_json::to_string_pretty(&Value::Object(files)).map_err(io::Error::other)?;
    super::tools::write_replacing(path, &(text + "\n"))
}

fn key(file: &Path) -> String {
    file.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests;
