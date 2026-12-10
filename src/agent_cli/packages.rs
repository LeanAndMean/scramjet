//! Packages from git hosting, as Scramjet installs them: `git:github.com/user/repo[@ref]`,
//! `git:git@github.com:user/repo` and `https://`, `ssh://`, `git://` or `file://` URLs, cloned
//! by the `git` program, with the user's SSH configuration and credential helpers, into
//! `$XDG_DATA_HOME/scramjet/git/<host>/<path>`. A ref pins a package: `update` leaves it.
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// A package's git source.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Source {
    /// As the user and the settings wrote it.
    pub written: String,
    /// What `git clone` is given.
    repository: String,
    host: String,
    /// The repository's path on its host without `.git`, each part checked, so that its clone
    /// stays inside the directory of clones.
    path: String,
    /// The branch, tag or commit it is pinned to.
    pub reference: Option<String>,
}

impl Source {
    /// `text` as a git source, or why it is not a valid one; `None` when it is not meant as
    /// one, as a directory is not: without `git:`, only a URL is.
    pub fn parse(text: &str) -> Option<Result<Self, String>> {
        let written = text.trim();
        if written.starts_with("npm:") {
            return Some(Err(format!(
                "{written}: an npm package, which only Scramjet 1 installs"
            )));
        }
        let (prefixed, url) = match written.strip_prefix("git:") {
            Some(rest) if !rest.starts_with("//") => (true, rest.trim()),
            _ => (false, written),
        };
        if !prefixed && !url.contains("://") {
            return None;
        }
        Some(Self::read(written, url).map_err(|why| format!("{written}: {why}")))
    }

    fn read(written: &str, url: &str) -> Result<Self, String> {
        const FORMS: &str =
            "not a repository: git:HOST/USER/REPO, git:git@HOST:USER/REPO or a git URL";
        let (repository, host, path, reference) = if let Some((scheme, rest)) =
            url.split_once("://")
        {
            if !["https", "http", "ssh", "git", "file"].contains(&&*scheme.to_ascii_lowercase()) {
                return Err("git URLs start https://, http://, ssh://, git:// or file://".into());
            }
            let (authority, rest) = rest.split_once('/').unwrap_or((rest, ""));
            let (path, reference) = split_reference(rest)?;
            let host = authority
                .rsplit_once('@')
                .map_or(authority, |(_, host)| host);
            let host = host.split(':').next().unwrap_or_default();
            let host = match host.is_empty() && scheme.eq_ignore_ascii_case("file") {
                true => "localhost",
                false => host,
            };
            (
                format!("{scheme}://{authority}/{path}"),
                host,
                path,
                reference,
            )
        } else if let Some((host, rest)) = url.strip_prefix("git@").and_then(|r| r.split_once(':'))
        {
            let (path, reference) = split_reference(rest)?;
            (format!("git@{host}:{path}"), host, path, reference)
        } else {
            let (host, rest) = url.split_once('/').ok_or(FORMS)?;
            if !host.contains('.') && host != "localhost" {
                return Err(FORMS.into());
            }
            let (path, reference) = split_reference(rest)?;
            (format!("https://{host}/{path}"), host, path, reference)
        };
        let path = path.trim_matches('/');
        let path = path.strip_suffix(".git").unwrap_or(path);
        // Windows takes `\` as a separator too.
        let parts: Vec<&str> = path.split(['/', '\\']).collect();
        let wrong = |part: &str| part.is_empty() || part == "." || part == "..";
        if wrong(host) || host.contains('/') || parts.len() < 2 || parts.iter().any(|p| wrong(p)) {
            return Err(FORMS.into());
        }
        Ok(Self {
            written: written.to_owned(),
            repository,
            host: host.to_owned(),
            path: path.to_owned(),
            reference,
        })
    }

    /// `git:<host>/<path>`: the repository whatever its form and ref, as Scramjet tells
    /// packages apart.
    pub fn identity(&self) -> String {
        format!("git:{}/{}", self.host, self.path)
    }

    /// Its clone under `root`, the directory of clones.
    pub fn clone_directory(&self, root: &Path) -> PathBuf {
        let mut directory = root.join(&self.host);
        // Without a drive's colon (`file:///C:/repo`), from which Windows would start again.
        directory.extend(self.path.split('/').map(|part| part.replace(':', "")));
        directory
    }
}

/// `path` and the ref after its first `@`.
fn split_reference(path: &str) -> Result<(&str, Option<String>), String> {
    let Some((path, reference)) = path.split_once('@') else {
        return Ok((path, None));
    };
    if reference.is_empty() || reference.starts_with('-') {
        return Err(format!("{reference:?} is not a branch, tag or commit"));
    }
    Ok((path, Some(reference.to_owned())))
}

/// Where packages are cloned: `$XDG_DATA_HOME/scramjet/git`, by default
/// `~/.local/share/scramjet/git`.
pub(super) fn clones() -> Option<PathBuf> {
    let data = scramjet::os::base_directory("XDG_DATA_HOME", ".local/share")?;
    Some(data.join("scramjet").join("git"))
}

/// Clones `source` into `directory`, which must not exist, at its ref. The clone is made beside
/// it and renamed into place once checked out, so a clone cut short is never taken as complete;
/// nothing of it is left when that fails. Git shows its progress.
pub(super) fn clone(source: &Source, directory: &Path, root: &Path) -> Result<(), String> {
    if directory.exists() {
        return Err(format!("{} exists already", directory.display()));
    }
    let parent = directory.parent().unwrap_or(directory);
    fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    let mut name = std::ffi::OsString::from(".");
    name.push(directory.file_name().unwrap_or_default());
    name.push(".partial");
    let partial = parent.join(name);
    if partial.exists() {
        fs::remove_dir_all(&partial).map_err(|error| format!("{}: {error}", partial.display()))?;
    }
    let mut command = git(None);
    command.args(["clone", "--", &source.repository]);
    let cloned = run(command.arg(&partial), "clone")
        .and_then(|_| match &source.reference {
            Some(reference) => checkout(&partial, reference),
            None => Ok(()),
        })
        .and_then(|()| {
            fs::rename(&partial, directory)
                .map_err(|error| format!("{}: {error}", directory.display()))
        });
    if cloned.is_err() {
        let _ = fs::remove_dir_all(&partial);
        prune(parent, root);
    }
    cloned
}

/// Deletes the clone in `directory` when it holds nothing but `.git`, as a clone cut short
/// before its checkout leaves it (versions before 2.303.3 cloned in place); whether it did.
pub(super) fn clear_interrupted(directory: &Path, root: &Path) -> Result<bool, String> {
    if !is_clone(directory) {
        return Ok(false);
    }
    let Ok(entries) = fs::read_dir(directory) else {
        return Ok(false);
    };
    let only_git = entries
        .filter_map(Result::ok)
        .all(|entry| entry.file_name() == ".git");
    if only_git {
        delete(directory, root)?;
    }
    Ok(only_git)
}

/// Checks out `reference` in the clone in `directory`.
pub(super) fn checkout(directory: &Path, reference: &str) -> Result<(), String> {
    let mut command = git(Some(directory));
    command.args(["-c", "advice.detachedHead=false", "checkout", "--quiet"]);
    run(command.args([reference, "--"]), "checkout").map(drop)
}

/// Whether `directory` is a clone of its own, not only inside one, so git is not run on the
/// repository around it.
pub(super) fn is_clone(directory: &Path) -> bool {
    directory.join(".git").exists()
}

/// Pulls the clone in `directory` when it can be fast-forwarded, keeping changes made in it.
/// Its commit before and after.
pub(super) fn pull(directory: &Path) -> Result<(String, String), String> {
    if !is_clone(directory) {
        return Err(format!(
            "{} is not a clone; left as it is",
            directory.display()
        ));
    }
    let head = || {
        run(
            git(Some(directory)).args(["rev-parse", "--short", "HEAD"]),
            "rev-parse",
        )
    };
    let before = head()?;
    run(
        git(Some(directory)).args(["pull", "--quiet", "--ff-only"]),
        "pull",
    )?;
    Ok((before, head()?))
}

/// The clone's newest `vX.Y.Z` tag that its checked-out commit holds, if any.
pub(super) fn newest_tag(directory: &Path) -> Result<Option<String>, String> {
    let mut command = git(Some(directory));
    command.args(["tag", "--merged", "HEAD", "--list", "v[0-9]*"]);
    let tags = run(command.arg("--sort=-version:refname"), "tag")?;
    Ok(tags.lines().next().map(str::to_owned))
}

/// Deletes the clone in `directory`, then the directories it leaves empty, up to `root`, the
/// directory of clones. Only a git clone inside `root` is deleted.
pub(super) fn delete(directory: &Path, root: &Path) -> Result<(), String> {
    let shown = directory.display();
    let inside = match (fs::canonicalize(root), fs::canonicalize(directory)) {
        (_, Err(error)) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        (Ok(root), Ok(clone)) => clone.starts_with(&root) && clone != root,
        _ => false,
    };
    if !inside || !is_clone(directory) {
        return Err(format!(
            "{shown} is not a clone in {}; left as it is",
            root.display()
        ));
    }
    fs::remove_dir_all(directory).map_err(|error| format!("{shown}: {error}"))?;
    prune(directory.parent().unwrap_or(root), root);
    Ok(())
}

/// Removes `directory` and its parents while they are empty and inside `root`.
fn prune(directory: &Path, root: &Path) {
    let mut directory = directory;
    while directory.starts_with(root) && directory != root && fs::remove_dir(directory).is_ok() {
        directory = directory.parent().unwrap_or(root);
    }
}

/// `git`, run in `directory`, with the terminal for prompts and messages: Git for Windows
/// prompts through a script reading `/dev/tty` when its stderr is not the console.
fn git(directory: Option<&Path>) -> Command {
    let mut command = Command::new("git");
    if let Some(directory) = directory {
        command.arg("-C").arg(directory);
    }
    command.stdin(Stdio::inherit()).stderr(Stdio::inherit());
    command
}

/// What `command` printed, trimmed; `git <what>` failing when it does, with git's exit status,
/// which tells a git that printed nothing, interrupted or crashed, from one that refused, and
/// its version: an old Git for Windows's HTTPS helper crashes on newer CPUs without a word.
fn run(command: &mut Command, what: &str) -> Result<String, String> {
    match command.stdout(Stdio::piped()).output() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Err(format!(
            "git is not installed; packages from git need it: {GET_GIT}"
        )),
        Err(error) => Err(format!("git: {error}")),
        Ok(output) if !output.status.success() => Err(failed(what, &output.status, version())),
        Ok(output) => Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned()),
    }
}

fn version() -> Option<String> {
    let output = Command::new("git")
        .arg("--version")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let version = text.trim().strip_prefix("git version ")?;
    (output.status.success() && !version.is_empty()).then(|| version.to_owned())
}

/// Below this, git is old enough that updating it is the first thing to try.
const OLD_GIT: (u32, u32) = (2, 20);

/// Where to get a newer git.
const GET_GIT: &str = if cfg!(windows) {
    "install the newest Git for Windows from https://git-scm.com/downloads/win"
} else if cfg!(target_os = "macos") {
    "run xcode-select --install, or brew install git"
} else {
    "install a current git with the system's package manager"
};

fn failed(what: &str, status: &impl std::fmt::Display, version: Option<String>) -> String {
    let Some(version) = version else {
        return format!("git {what} failed ({status})");
    };
    let mut numbers = version.split('.').map(|part| part.parse::<u32>().ok());
    let old = match (numbers.next().flatten(), numbers.next().flatten()) {
        (Some(major), Some(minor)) => (major, minor) < OLD_GIT,
        _ => false,
    };
    if old {
        return format!("git {what} failed ({status}); git {version} is too old: {GET_GIT}");
    }
    format!("git {what} failed ({status}; git {version})")
}

#[cfg(test)]
mod tests;
