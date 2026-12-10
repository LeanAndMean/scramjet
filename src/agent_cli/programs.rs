//! A git package's programs from its releases, so that its users need no compiler. A
//! `models.json` in the package may say `"release": {"repository": "OWNER/REPO", "program":
//! "PATH"}`: `install` and `update` then take, from the GitHub release of the clone's newest
//! `vX.Y.Z` tag, `NAME-X.Y.Z-ARCH-OS.tar.gz` (NAME is PATH's file name), check it against the
//! release's `SHA256SUMS` and unpack its NAME (`NAME.exe` on Windows) to PATH, from the
//! `models.json`'s directory. The download goes through `gh`, as `update self`'s.
use super::{packages, update};
use scramjet::agent::sets_in;
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

/// In the clone's `.git`: one `TAG PATH` line per program downloaded.
const STAMP: &str = "scramjet-rs-programs";

struct Wanted {
    repository: String,
    /// As written in the `models.json`, from the package's top.
    shown: String,
    path: PathBuf,
}

/// What the package cloned in `directory` downloaded, and what it could not.
pub(super) fn fetch(directory: &Path) -> (Vec<String>, Vec<String>) {
    let gh = scramjet::os::program("gh", None);
    fetch_with(&gh, directory, std::env::consts::ARCH)
}

/// The programs the package cloned in `directory` takes from a release but does not have.
pub(super) fn missing(directory: &Path) -> Vec<String> {
    (sets_in(directory).iter())
        .filter_map(|set| wanted(set, directory).ok().flatten())
        .filter(|program| !with_extension(&program.path).is_file())
        .map(|program| program.shown)
        .collect()
}

/// A package's programs to download before a login through one of them.
pub(super) struct BeforeLogin {
    package: String,
    clone: PathBuf,
}

impl BeforeLogin {
    /// For a login through a program that runs in `directory`, when the package bringing it
    /// lacks a program it takes from its release.
    pub(super) fn needed(settings: &super::settings::Settings, directory: &Path) -> Option<Self> {
        let root = settings.clones().ok()?;
        let package = (settings.packages.iter())
            .find(|package| directory.starts_with(package.clone_directory(root)))?;
        let clone = package.clone_directory(root);
        (!missing(&clone).is_empty()).then(|| Self {
            package: package.written.clone(),
            clone,
        })
    }

    /// Downloads them, `say` hearing so; why it could not.
    pub(super) fn download(self, say: impl FnOnce(String)) -> Result<(), String> {
        let package = &self.package;
        say(format!("Downloading {package}'s program from its release…"));
        match fetch(&self.clone).1 {
            failed if failed.is_empty() => Ok(()),
            failed => Err(format!(
                "{package}'s program has not been downloaded from its release, and could not be \
                 now: {}",
                failed.join("; ")
            )),
        }
    }
}

fn fetch_with(gh: &Path, directory: &Path, arch: &str) -> (Vec<String>, Vec<String>) {
    let (mut done, mut failed) = (Vec::new(), Vec::new());
    let wanted: Vec<Wanted> = sets_in(directory)
        .iter()
        .filter_map(|set| {
            wanted(set, directory)
                .map_err(|why| failed.push(why))
                .ok()?
        })
        .collect();
    if wanted.is_empty() {
        return (done, failed);
    }
    let tag = match packages::newest_tag(directory) {
        Ok(Some(tag)) => tag,
        Ok(None) => {
            for program in &wanted {
                failed.push(format!(
                    "{}: no vX.Y.Z tag in the clone's history, so no release to take it from; \
                     build it from the package's source",
                    program.shown
                ));
            }
            return (done, failed);
        }
        Err(why) => {
            failed.push(why);
            return (done, failed);
        }
    };
    let stamp = directory.join(".git").join(STAMP);
    let mut stamped: Vec<String> = fs::read_to_string(&stamp)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect();
    let mut changed = false;
    for program in &wanted {
        let line = format!("{tag} {}", program.shown);
        let file = with_extension(&program.path);
        if file.is_file() && stamped.contains(&line) {
            continue;
        }
        match download(gh, program, &tag, arch, &file) {
            Ok(()) => {
                done.push(format!(
                    "Downloaded {} from release {tag} of {}",
                    program.shown, program.repository
                ));
                let shown = format!(" {}", program.shown);
                stamped.retain(|known| !known.ends_with(&shown));
                stamped.push(line);
                changed = true;
            }
            Err(why) => failed.push(format!("{}: {why}", program.shown)),
        }
    }
    if changed && let Err(error) = fs::write(&stamp, stamped.join("\n") + "\n") {
        failed.push(format!("{}: {error}", stamp.display()));
    }
    (done, failed)
}

/// The program the `models.json` in `set` takes from a release, if it names one.
fn wanted(set: &Path, package: &Path) -> Result<Option<Wanted>, String> {
    let file = set.join("models.json");
    let Ok(text) = fs::read(&file) else {
        return Ok(None);
    };
    let shown_file = file.strip_prefix(package).unwrap_or(&file).display();
    let Ok(document) = serde_json::from_slice::<serde_json::Value>(&text) else {
        return Ok(None);
    };
    let Some(release) = document.get("release") else {
        return Ok(None);
    };
    let wrong = || {
        format!(
            "{shown_file}: release must be {{\"repository\": \"OWNER/REPO\", \"program\": \
             \"PATH\"}}, PATH relative and inside the package"
        )
    };
    let text = |key: &str| release.get(key).and_then(|value| value.as_str());
    let (Some(repository), Some(program)) = (text("repository"), text("program")) else {
        return Err(wrong());
    };
    let part = |part: &str| {
        !part.is_empty()
            && !part.starts_with(['-', '.'])
            && (part.chars()).all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    let named =
        matches!(repository.split_once('/'), Some((owner, name)) if part(owner) && part(name));
    let relative = Path::new(program);
    let inside = !program.is_empty()
        && relative
            .components()
            .all(|component| matches!(component, Component::Normal(_)));
    if !named || !inside {
        return Err(wrong());
    }
    let path = set.join(relative);
    Ok(Some(Wanted {
        repository: repository.to_owned(),
        shown: path
            .strip_prefix(package)
            .unwrap_or(&path)
            .display()
            .to_string(),
        path,
    }))
}

fn with_extension(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    path.with_file_name(scramjet::os::program_file(&name))
}

fn download(gh: &Path, program: &Wanted, tag: &str, arch: &str, file: &Path) -> Result<(), String> {
    let name = program
        .path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let version = tag.strip_prefix('v').unwrap_or(tag);
    let archive_name = update::archive_name(&name, version, arch);
    let archive = update::download(gh, &program.repository, tag, &archive_name)?;
    let inner = scramjet::os::program_file(&name);
    let bytes = update::unpacked(&archive, &inner)
        .ok_or_else(|| format!("{archive_name} holds no {inner}"))?;
    let parent = file.parent().unwrap_or(file);
    fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    let new = file.with_file_name(format!(".{inner}.new-{}", std::process::id()));
    let _ = fs::remove_file(&new);
    let written = update::write_program(&new, &bytes)
        .and_then(|()| fs::rename(&new, file))
        .map_err(|error| format!("cannot write {}: {error}", file.display()));
    if written.is_err() {
        let _ = fs::remove_file(&new);
    }
    written
}

#[cfg(all(test, unix))]
mod tests;
