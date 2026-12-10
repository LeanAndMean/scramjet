//! What `/resume` lists of each project's session files, kept in the state directory by each
//! file's size and modification time, so that only the files changed since are read again. An
//! index that cannot be read is rebuilt; an entry is used only while its file's size and time
//! are those it was read at.
use super::SessionInfo;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::Metadata;
use std::io;
use std::path::{Path, PathBuf};

const VERSION: u32 = 2;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Index {
    version: u32,
    /// By file name.
    files: HashMap<String, Indexed>,
    #[serde(skip)]
    changed: bool,
}

#[derive(Serialize, Deserialize)]
struct Indexed {
    size: u64,
    info: SessionInfo,
}

/// The index of the sessions in `directory`, kept for a project's directory in the state
/// directory only: `--session-dir`'s and unsaved runs' are read whole each time.
pub(super) fn file(directory: &Path) -> Option<PathBuf> {
    let projects = super::projects_directory().ok()?;
    if directory.parent()? != projects {
        return None;
    }
    let name = directory.file_name()?.to_str()?;
    let state = projects.parent()?;
    Some(state.join("session-cache").join(format!("{name}.json")))
}

impl Index {
    pub(super) fn load(file: &Path) -> Self {
        let index = std::fs::read(file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Index>(&bytes).ok());
        index
            .filter(|index| index.version == VERSION)
            .unwrap_or_default()
    }

    /// What it holds of the file `path` while its size and time are `metadata`'s.
    pub(super) fn get(&self, path: &Path, metadata: &Metadata) -> Option<SessionInfo> {
        let indexed = self.files.get(path.file_name()?.to_str()?)?;
        let fresh = indexed.size == metadata.len()
            && metadata.modified().ok() == Some(indexed.info.modified)
            && indexed.info.path == path;
        fresh.then(|| indexed.info.clone())
    }

    /// Keeps `info`, read from a file of `size` bytes.
    pub(super) fn put(&mut self, info: &SessionInfo, size: u64) {
        let Some(name) = info.path.file_name().and_then(|name| name.to_str()) else {
            return;
        };
        let info = info.clone();
        self.files.insert(name.to_owned(), Indexed { size, info });
        self.changed = true;
    }

    /// Forgets the files not among `names`, deleted since.
    pub(super) fn keep_only(&mut self, names: &[&str]) {
        let before = self.files.len();
        self.files.retain(|name, _| names.contains(&name.as_str()));
        self.changed |= self.files.len() != before;
    }

    /// Writes it to `file` if it changed since it was loaded, private, whole or not at all.
    pub(super) fn save(&mut self, file: &Path) -> io::Result<()> {
        if !self.changed {
            return Ok(());
        }
        self.version = VERSION;
        let directory = file.parent().unwrap_or(Path::new("."));
        crate::os::private_directory(std::fs::DirBuilder::new().recursive(true))
            .create(directory)?;
        let name = file
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("index");
        // A list read on a thread of its own may save while another is saved.
        static SAVES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let save = SAVES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let id = std::process::id();
        let temporary = directory.join(format!(".{name}.{id}.{save}.tmp"));
        let written = crate::os::private_file(
            std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true),
        )
        .open(&temporary)
        .and_then(|output| {
            let mut output = io::BufWriter::new(output);
            serde_json::to_writer(&mut output, self)?;
            io::Write::flush(&mut output)
        })
        .and_then(|()| std::fs::rename(&temporary, file));
        if written.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        self.changed = false;
        written
    }
}

#[cfg(test)]
mod tests;
