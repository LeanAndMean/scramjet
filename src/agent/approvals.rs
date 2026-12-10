//! The project agents the user approved running, remembered across sessions as the SHA-256 of
//! each agent file's text when they said yes, in `$XDG_STATE_HOME/scramjet/approved-agents.json`
//! (`{"<agent file>": "<sha256>"}`). An agent file added or changed since is asked about again.

use super::subagent::Definition;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::{
    io,
    path::{Path, PathBuf},
};

/// Where approvals are kept.
pub(super) fn path() -> Option<PathBuf> {
    let state = super::session::records_directory().ok()?;
    Some(state.join("approved-agents.json"))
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
        self.0.get(&key(agent)).and_then(Value::as_str) == Some(agent.digest.as_str())
    }

    /// Whether `agent`'s file was approved, as it is now or before a change.
    pub fn known(&self, agent: &Definition) -> bool {
        self.0.contains_key(&key(agent))
    }
}

/// Records `agents` as approved as they are now, keeping the other approvals in `path`.
pub(super) fn remember(path: &Path, agents: &[&Definition]) -> io::Result<()> {
    let Approvals(mut files) = Approvals::read(Some(path));
    for agent in agents {
        files.insert(key(agent), Value::String(agent.digest.clone()));
    }
    write(path, files)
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

fn key(agent: &Definition) -> String {
    agent.path.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests;
