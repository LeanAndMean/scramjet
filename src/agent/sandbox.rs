//! The read-only sandbox that subagents' commands run in: bubblewrap with the whole
//! filesystem mounted read-only, a private `/tmp` kept for the agent's commands, no network, and
//! the user's credential stores hidden; the main agent's commands in it too under `--sandbox`,
//! with the project writable in `workspace-write` and the network as `sandbox.network` says; and
//! otherwise the main agent's commands with only the credential stores hidden. On macOS the
//! same through Seatbelt (`seatbelt`). On Windows, subagents' commands run at the low integrity
//! level (`os::low_integrity`), which keeps them from changing the user's files on local disks
//! but hides nothing, and the rest is refused.

#[cfg(unix)]
mod seatbelt;

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[cfg(target_os = "macos")]
pub(super) const PROGRAM: &str = seatbelt::PROGRAM;
#[cfg(windows)]
pub(super) const PROGRAM: &str = "the low-integrity helper";
#[cfg(not(any(target_os = "macos", windows)))]
pub(super) const PROGRAM: &str = "bwrap";

/// `sandbox.launcher`: the program started with bubblewrap's arguments in its place.
static LAUNCHER: std::sync::RwLock<Option<PathBuf>> = std::sync::RwLock::new(None);

/// Sets the program started with bubblewrap's arguments (`None`: `bwrap`, found on `PATH`), such
/// as a wrapper that runs it differently where its own `pivot_root` fails.
pub fn set_launcher(launcher: Option<PathBuf>) {
    *LAUNCHER.write().unwrap_or_else(|e| e.into_inner()) = launcher;
}

#[cfg(unix)]
fn launcher() -> PathBuf {
    let launcher = LAUNCHER.read().unwrap_or_else(|e| e.into_inner());
    launcher.clone().unwrap_or_else(|| PathBuf::from(PROGRAM))
}

/// What a sandboxed command cannot run on this system, for the agent's instructions: Seatbelt
/// refuses setuid programs, `ps` among them, and lists no other process to `pgrep` or `pkill`.
pub(super) const UNRUNNABLE: &str = match cfg!(target_os = "macos") {
    true => {
        " `ps`, `pgrep` and `pkill` do not work in the sandbox: stop a command's own background \
jobs with `kill $!` or `kill $(jobs -p)`."
    }
    false => "",
};

/// Where a sandboxed command can write whatever the mode: bubblewrap mounts a private `/tmp`,
/// while Seatbelt leaves the system's temporary directories open (`seatbelt::temporary`).
pub(super) const TEMPORARY: &str = match cfg!(target_os = "macos") {
    true => {
        "/tmp, /var/tmp and $TMPDIR, which are shared with other programs and kept after the command"
    }
    false => "a private /tmp, kept from one command to the next and shared with the file tools",
};

/// Why `--sandbox` is refused on Windows, where scramjet-rs has only subagents' read-only one.
#[cfg(windows)]
const UNAVAILABLE: &str = "Scramjet has no sandbox for the main agent on Windows yet";

/// Why a command whose credential stores are to be hidden does not run on Windows. The main
/// agent's run there with nothing hidden instead (`tools::HIDES_COMMANDS`).
#[cfg(windows)]
const NOT_HIDDEN: &str = "Scramjet has no sandbox on Windows yet, so it cannot run commands \
    with the credential stores hidden, as the hideCredentials setting asks for this turn";

/// Credential stores in the home directory that subagents, and the main agent when its
/// credentials are hidden, do not see, after an agent printed `~/.scramjet/agent/auth.json` to
/// its provider: common ones, not every secret. Packages name their own (`credentialFiles`).
const HIDDEN_FILES: [&str; 17] = [
    ".scramjet/agent/auth.json",
    ".pi/agent/auth.json",
    ".netrc",
    ".git-credentials",
    ".claude/.credentials.json",
    ".claude.json",
    ".codex/auth.json",
    ".npmrc",
    ".pypirc",
    ".docker/config.json",
    ".vault-token",
    ".cargo/credentials.toml",
    ".cargo/credentials",
    ".cache/huggingface/token",
    ".cache/huggingface/stored_tokens",
    ".gem/credentials",
    ".terraform.d/credentials.tfrc.json",
];
const HIDDEN_DIRECTORIES: [&str; 11] = [
    ".aws",
    ".ssh",
    ".gnupg",
    ".config/gh",
    ".kube",
    ".config/gcloud",
    ".azure",
    ".local/share/keyrings",
    ".password-store",
    ".config/github-copilot",
    ".config/glab-cli",
];

/// Where Cargo's, Hugging Face's and Claude Code's variables move their stores.
fn relocated(variable: impl Fn(&str) -> Option<std::ffi::OsString>) -> Vec<PathBuf> {
    let set = |name| {
        variable(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    // Scramjet 1 expands a leading `~` in it, as its getAgentDir does.
    let agent = variable("SCRAMJET_CODING_AGENT_DIR").filter(|value| !value.is_empty());
    let mut stores: Vec<PathBuf> = agent
        .map(|agent| {
            let agent = agent.to_string_lossy();
            match crate::os::after_tilde(&agent).zip(std::env::home_dir()) {
                Some((rest, home)) => home.join(rest),
                None => PathBuf::from(&*agent),
            }
        })
        .map(|agent| agent.join("auth.json"))
        .into_iter()
        .collect();
    if let Some(cargo) = set("CARGO_HOME") {
        stores.extend(["credentials.toml", "credentials"].map(|name| cargo.join(name)));
    }
    let cache = set("XDG_CACHE_HOME").map(|cache| cache.join("huggingface"));
    if let Some(hf) = set("HF_HOME").or(cache) {
        stores.extend(["token", "stored_tokens"].map(|name| hf.join(name)));
    }
    stores.extend(set("HF_TOKEN_PATH"));
    stores.extend(set("CLAUDE_CONFIG_DIR").map(|claude| claude.join(".credentials.json")));
    stores
}

/// Words that mark an environment variable as holding a credential, at the end of its name or
/// between underscores: `ANTHROPIC_API_KEY`, `HF_TOKEN`, `AWS_SECRET_ACCESS_KEY`, `PGPASSWORD`.
#[cfg(unix)]
const CREDENTIAL_WORDS: [&str; 6] = [
    "TOKEN",
    "SECRET",
    "PASSWORD",
    "PASSWD",
    "CREDENTIALS",
    "KEY",
];

/// What stays read-only inside a writable project, through which a command would act beyond the
/// sandbox: the agents' own settings and commands, and of a `.git` that is a directory what
/// `GIT_RUNS` names (`protected`); the rest of it is writable, so that commands can commit.
const PROTECTED: [&str; 3] = [".git", ".scramjet", ".agents"];

/// What Git runs programs from in its directory, kept read-only as Claude Code's sandbox keeps
/// them: the hooks, and the configuration, which names programs (`core.fsmonitor`, an alias).
const GIT_RUNS: [&str; 2] = ["hooks", "config"];

/// What the sandbox has of its own, which a grant may neither be nor hold: binding the host's
/// would bring back its sockets (the session bus, agents in `/tmp`), which lead out of the
/// sandbox. A directory in `/tmp` may be granted.
const SANDBOX_OWN: [&str; 4] = ["/dev", "/proc", "/run", "/tmp"];

/// How the main agent's tools are confined (`--sandbox`, settings `sandbox.mode` and
/// `sandbox.network`), with Codex's names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SandboxMode {
    /// Every file read-only to bash, and `write` and `edit` refused.
    #[default]
    ReadOnly,
    /// The same, with the project writable but `PROTECTED`.
    WorkspaceWrite,
}

impl SandboxMode {
    pub fn name(self) -> &'static str {
        match self {
            Self::ReadOnly => "read-only",
            Self::WorkspaceWrite => "workspace-write",
        }
    }

    /// A mode by its name; `Some(None)` for none (Codex's `danger-full-access`, or `off`).
    pub fn parse(name: &str) -> Option<Option<Self>> {
        match name {
            "read-only" => Some(Some(Self::ReadOnly)),
            "workspace-write" => Some(Some(Self::WorkspaceWrite)),
            "danger-full-access" | "off" => Some(None),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sandbox {
    pub mode: SandboxMode,
    pub network: bool,
    /// Directories the user made writable besides the project, by their real paths, each with
    /// what `PROTECTED` names in it kept read-only.
    pub writable: Vec<PathBuf>,
}

impl Sandbox {
    /// Whether bubblewrap can confine commands here; otherwise why not.
    pub fn check() -> Result<(), String> {
        #[cfg(windows)]
        return Err(format!("the sandbox cannot start: {UNAVAILABLE}"));
        #[cfg(unix)]
        available().map_err(|error| format!("the sandbox cannot start: {error}"))
    }

    /// Makes the directory `path` (relative to `root`, or from `~`) writable too, by its real
    /// path; refused when it is not a directory or is writable already.
    pub fn grant(&mut self, root: &Path, path: &str) -> Result<PathBuf, String> {
        let given = given(root, path);
        let real = std::fs::canonicalize(&given).map_err(|error| format!("{path}: {error}"))?;
        if !real.is_dir() {
            return Err(format!("{path}: not a directory"));
        }
        let own = (SANDBOX_OWN.iter().map(Path::new)).find(|own| {
            own.starts_with(&real) || (real.starts_with(own) && *own != Path::new("/tmp"))
        });
        if let Some(own) = own {
            let (real, own) = (real.display(), own.display());
            return Err(format!("{real}: the sandbox keeps {own} its own"));
        }
        // A grant inside what stays read-only would be covered by it.
        let mut with = self.clone();
        with.writable.push(real.clone());
        let roots = with.writable_roots(root);
        let named: Vec<PathBuf> = (roots.iter())
            .flat_map(|writable| PROTECTED.map(|name| writable.join(name)))
            .filter(|named| !in_part(named))
            .chain(with.protected_paths(root))
            .collect();
        for granted in &with.writable {
            if let Some(kept) =
                (named.iter()).find(|kept| granted.starts_with(kept) && granted != *kept)
            {
                let (granted, kept) = (granted.display(), kept.display());
                return Err(format!(
                    "{granted}: inside {kept}, which stays read-only; grant {kept} itself"
                ));
            }
        }
        // A Git directory is writable but in part: its grant by name makes the rest so.
        let frees = (roots.iter().flat_map(|writable| protected(writable)))
            .any(|(kept, named)| named == real && kept != real);
        if self.check_write(root, &real).is_ok() && !frees {
            return Err(format!("{}: already writable", real.display()));
        }
        self.writable.push(real.clone());
        Ok(real)
    }

    /// `path` as `grant` and `revoke` take it, by its real path where it exists.
    pub fn resolve(root: &Path, path: &str) -> PathBuf {
        let given = given(root, path);
        std::fs::canonicalize(&given).unwrap_or(given)
    }

    /// Grants the directories the user's settings make writable in every project
    /// (`sandbox.filesystem.allowWrite`); says what could not be.
    pub fn grant_always(&mut self, root: &Path, directories: &[PathBuf]) -> Vec<String> {
        (directories.iter())
            .filter_map(
                |directory| match self.grant(root, &directory.to_string_lossy()) {
                    Err(error) if !error.ends_with("already writable") => Some(format!(
                        "{error}: in sandbox.filesystem.allowWrite; not writable"
                    )),
                    _ => None,
                },
            )
            .collect()
    }

    /// Takes back the grant of `path`, given as `grant` takes it or as listed; returns the
    /// directory it was.
    pub fn revoke(&mut self, root: &Path, path: &str) -> Option<PathBuf> {
        let real = Self::resolve(root, path);
        let index = self.writable.iter().position(|granted| *granted == real)?;
        Some(self.writable.remove(index))
    }

    /// The writable directories, by their real paths: the project's in `workspace-write`, then
    /// those granted that exist.
    pub fn writable_roots(&self, root: &Path) -> Vec<PathBuf> {
        let project = (self.mode == SandboxMode::WorkspaceWrite)
            .then(|| std::fs::canonicalize(root).unwrap_or_else(|_| root.to_owned()));
        let granted = self.writable.iter().filter(|path| path.is_dir()).cloned();
        project.into_iter().chain(granted).collect()
    }

    /// The project's real path when it is read-only: in `read-only`, unless granted itself.
    pub fn read_only_project(&self, root: &Path) -> Option<PathBuf> {
        let project = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_owned());
        (self.mode == SandboxMode::ReadOnly && !self.writable.contains(&project)).then_some(project)
    }

    /// What stays read-only in the writable directories (`protected`), but what is granted by
    /// name, such as a `.git` the user made writable, whose hooks and configuration then are too.
    pub fn protected_paths(&self, root: &Path) -> Vec<PathBuf> {
        let granted = |path: &PathBuf| self.writable.contains(path);
        let mut kept: Vec<PathBuf> = (self.writable_roots(root).iter())
            .flat_map(|writable| protected(writable))
            .filter(|(kept, named)| !granted(kept) && !granted(named))
            .map(|(kept, _)| kept)
            .collect();
        kept.sort();
        kept.dedup();
        kept
    }

    /// What of `protected_paths` commands can change all the same, through its name spelled in
    /// other case, on a drive that ignores case (WSL's `/mnt/c`): bubblewrap's read-only mount
    /// covers the name only as spelled. Each is tried in the sandbox, as a drive that folds case
    /// in Linux's own lookups (ext4's casefold) leads every spelling to the mount.
    pub fn other_spellings(&self, root: &Path) -> Vec<PathBuf> {
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::MetadataExt;
            let same = |one: &Path, other: &Path| match (
                std::fs::symlink_metadata(one),
                std::fs::symlink_metadata(other),
            ) {
                (Ok(one), Ok(other)) => (one.dev(), one.ino()) == (other.dev(), other.ino()),
                _ => false,
            };
            let (kept, spelled): (Vec<PathBuf>, Vec<PathBuf>) = (self.protected_paths(root))
                .into_iter()
                .filter_map(|kept| {
                    let name = kept.file_name()?.to_str()?;
                    let swapped: String = (name.chars())
                        .map(|c| match c.is_ascii_lowercase() {
                            true => c.to_ascii_uppercase(),
                            false => c.to_ascii_lowercase(),
                        })
                        .collect();
                    let spelled = kept.with_file_name(swapped);
                    (spelled != kept && same(&kept, &spelled)).then_some((kept, spelled))
                })
                .unzip();
            if kept.is_empty() {
                return Vec::new();
            }
            let script = r#"i=0; for path; do test -w "$path" && echo "$i"; i=$((i+1)); done; :"#;
            let hidden = Hidden::current(&[], &Default::default());
            let Ok(mut process) = sandboxed(root, script, &hidden, self) else {
                return Vec::new();
            };
            let output = process.args(&spelled).stdin(Stdio::null()).output();
            let output = output.map(|output| String::from_utf8_lossy(&output.stdout).into_owned());
            (output.unwrap_or_default().lines())
                .filter_map(|line| kept.get(line.trim().parse::<usize>().ok()?).cloned())
                .collect()
        }
        #[cfg(not(target_os = "linux"))]
        {
            _ = root;
            Vec::new()
        }
    }

    /// The warning that `other_spellings` finds something, if it does.
    pub fn spelling_warning(&self, root: &Path) -> Option<String> {
        let found = self.other_spellings(root);
        let real = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_owned());
        let names: Vec<String> = (found.iter())
            .map(|path| {
                path.strip_prefix(&real)
                    .unwrap_or(path)
                    .display()
                    .to_string()
            })
            .collect();
        let named = match names.as_slice() {
            [] => return None,
            [one] => one.clone(),
            [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        };
        let upper = match found[0].strip_prefix(&real) {
            Ok(inside) => inside.display().to_string().to_uppercase(),
            Err(_) => found[0].file_name()?.to_string_lossy().to_uppercase(),
        };
        Some(format!(
            "Sandbox: this drive ignores case, so commands can change {named}, read-only only \
as spelled, through other spellings ({upper}, or a Windows short name); on a case-sensitive \
drive (in WSL, outside /mnt) they cannot"
        ))
    }

    /// Refuses a `write` or `edit` of `path` that the sandbox does not allow: outside the
    /// writable directories (`writable_roots`), or in what stays protected in them. A path is
    /// taken by its real place, through the symlinks of the part that exists, which it returns
    /// with the real writable directory it is in.
    pub(super) fn check_write(
        &self,
        root: &Path,
        path: &Path,
    ) -> Result<(PathBuf, PathBuf), String> {
        let refused = |why: &str| {
            Err(format!(
                "{}: {why} (--sandbox {})",
                path.display(),
                self.mode.name()
            ))
        };
        let roots = self.writable_roots(root);
        if roots.is_empty() {
            return refused("the sandbox is read-only");
        }
        let Some(real) = real_path(path) else {
            return refused("a symlink there points nowhere the sandbox can check");
        };
        // The innermost decides, as the mounts nest: a project read-only in a granted directory
        // stays so, and its protected paths are those that apply.
        let read_only = self.read_only_project(root);
        let Some(writable) = (read_only.clone().into_iter().chain(roots))
            .filter(|writable| real.starts_with(writable))
            .max_by_key(|writable| writable.components().count())
            .filter(|writable| Some(writable) != read_only.as_ref())
        else {
            return refused(match self.mode {
                SandboxMode::WorkspaceWrite => {
                    "outside the project, which the sandbox leaves read-only"
                }
                SandboxMode::ReadOnly => "the sandbox is read-only there",
            });
        };
        // A protected name not made yet is refused too, as Seatbelt refuses it to commands, in
        // any case, for a filesystem that folds it (WSL's `/mnt/c`); a root is found by its file
        // too, as the path may spell it otherwise (`PROJ` for `proj`, from a grant above it). A
        // `.git` that is a directory is kept only in part, which is found by its files below.
        let roots: Vec<_> = (self.writable_roots(root).into_iter())
            .map(|writable| (file_id(&writable), writable))
            .collect();
        let named = real.ancestors().any(|below| {
            let (Some(above), Some(first)) = (below.parent(), below.file_name()) else {
                return false;
            };
            let first = first.to_str().unwrap_or_default();
            let id = file_id(above);
            roots.iter().any(|(root_id, writable)| {
                (above == writable || id.is_some() && id == *root_id)
                    && PROTECTED.iter().any(|name| {
                        first.eq_ignore_ascii_case(name)
                            && !in_part(below)
                            && !self.writable.contains(&writable.join(name))
                    })
            })
        });
        // What exists is compared by its file too, which other spellings of its name reach where
        // the filesystem folds case or keeps Windows' short names (`SCRAMJ~1`).
        let kept = self.protected_paths(root);
        let files: Vec<_> = kept.iter().filter_map(|kept| file_id(kept)).collect();
        let reached = (real.ancestors())
            .take_while(|above| above.starts_with(&writable))
            .any(|above| file_id(above).is_some_and(|id| files.contains(&id)));
        match named || reached || kept.iter().any(|kept| real.starts_with(kept)) {
            true => refused("kept read-only in the sandbox"),
            false => Ok((real, writable)),
        }
    }

    /// Writes `content` to `path` where `check_write` allows it, making the directories missing.
    /// Each directory below the writable one is opened from the one above it without following a
    /// symlink, and so is the file, so that a symlink swapped in after the check (by a bash call
    /// running alongside) fails the write rather than leading it out of what was checked.
    pub(super) fn write(&self, root: &Path, path: &Path, content: &[u8]) -> Result<(), String> {
        let (real, root) = self.check_write(root, path)?;
        write_beneath(&root, &real, content).map_err(|error| format!("{}: {error}", path.display()))
    }
}

/// Writes `content` to `path` in an agent's private `/tmp`, `scratch` (`Hidden::in_scratch`),
/// whatever the sandbox's mode, as its commands can; through no symlink its commands put there.
pub(super) fn write_scratch(scratch: &Path, path: &Path, content: &[u8]) -> Result<(), String> {
    write_beneath(scratch, path, content).map_err(|error| format!("{}: {error}", path.display()))
}

/// The device and inode of what `path` names, through symlinks.
#[cfg(unix)]
fn file_id(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.dev(), metadata.ino()))
}

#[cfg(windows)]
fn file_id(_: &Path) -> Option<(u64, u64)> {
    None
}

/// `path` as the user gave it: from `~`, else relative to `root`.
fn given(root: &Path, path: &str) -> PathBuf {
    match crate::os::after_tilde(path).zip(std::env::home_dir()) {
        Some((rest, home)) => home.join(rest),
        None => root.join(path),
    }
}

/// Writes `content` to `real`, a path in the real directory `root`, opening each directory
/// below `root` from the one above it and the file without following a symlink.
#[cfg(windows)]
fn write_beneath(_: &Path, _: &Path, _: &[u8]) -> Result<(), String> {
    Err(UNAVAILABLE.to_owned())
}

#[cfg(unix)]
fn write_beneath(root: &Path, real: &Path, content: &[u8]) -> Result<(), String> {
    use rustix::{
        fs::{Mode, OFlags},
        io::Errno,
    };
    use std::{io::Write, path::Component};
    let failed = |error: Errno| match error {
        Errno::LOOP | Errno::NOTDIR => {
            "a symlink or file appeared on the way after the sandbox checked it".to_owned()
        }
        error => std::io::Error::from(error).to_string(),
    };
    let names: Vec<_> = real
        .strip_prefix(root)
        .unwrap_or(real)
        .components()
        .collect();
    let Some((Component::Normal(file), parents)) = names.split_last() else {
        return Err("not a file".to_owned());
    };
    let below = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut directory = rustix::fs::open(
        root,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(failed)?;
    for name in parents {
        let Component::Normal(name) = name else {
            return Err("not a plain path".to_owned());
        };
        match rustix::fs::mkdirat(&directory, *name, Mode::from_raw_mode(0o777)) {
            Ok(()) | Err(Errno::EXIST) => {}
            Err(error) => return Err(failed(error)),
        }
        directory = rustix::fs::openat(&directory, *name, below, Mode::empty()).map_err(failed)?;
    }
    // Non-blocking, so that a FIFO put there fails the write rather than hanging it.
    let flags = OFlags::WRONLY
        | OFlags::CREATE
        | OFlags::TRUNC
        | OFlags::NOFOLLOW
        | OFlags::NONBLOCK
        | OFlags::CLOEXEC;
    let opened =
        rustix::fs::openat(&directory, *file, flags, Mode::from_raw_mode(0o666)).map_err(failed)?;
    std::fs::File::from(opened)
        .write_all(content)
        .map_err(|error| error.to_string())
}

/// `path` with its longest existing part resolved, the rest as given; `None` when a part exists
/// but does not resolve, as a dangling symlink, which a write would follow out of the check.
pub(super) fn real_path(path: &Path) -> Option<PathBuf> {
    let mut rest = Vec::new();
    let mut existing = path;
    loop {
        if let Ok(real) = std::fs::canonicalize(existing) {
            return Some(rest.iter().rev().fold(real, |path, name| path.join(name)));
        }
        if std::fs::symlink_metadata(existing).is_ok() {
            return None;
        }
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name.to_owned());
                existing = parent;
            }
            _ => return Some(path.to_owned()),
        }
    }
}

/// What stays read-only in the real directory `root`, each with the path whose grant by name
/// makes it writable: what exists of `PROTECTED` at its top, of a `.git` directory only what Git
/// runs (`git_runs`), and the Git directory a top-level `.git` file points to (a worktree's or a
/// submodule's) with the common one it names. Repositories nested in it stay writable, so that
/// removing a build directory holding a checkout works. Each by its real place, and only in
/// `root`: what is outside is read-only already, and binding it could bring back what the
/// sandbox's empty `/run` and `/tmp` leave out.
fn protected(root: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut found: Vec<PathBuf> = PROTECTED.iter().map(|name| root.join(name)).collect();
    let pointed: Vec<PathBuf> = found.iter().filter_map(|path| pointed_to(path)).collect();
    let common = pointed.iter().filter_map(|gitdir| common_dir(gitdir));
    found.extend(common.collect::<Vec<_>>());
    found.extend(pointed);
    let real = |path: PathBuf| std::fs::canonicalize(path).ok();
    let real = |path: PathBuf| real(path).filter(|real| real.starts_with(root));
    let dotgit = Some(root.join(".git")).filter(|dotgit| dotgit.is_dir());
    let dotgit = dotgit.and_then(real);
    (found.into_iter().filter_map(real))
        .flat_map(|path| match Some(&path) == dotgit.as_ref() {
            true => git_runs(&path).into_iter().zip(std::iter::repeat(path)),
            false => vec![path.clone()].into_iter().zip(std::iter::repeat(path)),
        })
        .collect()
}

/// What Git runs programs from in the Git directory `git` (`GIT_RUNS`). All of `git` where one is
/// missing or a symlink: a command could put its own there, where no mount holds the name.
fn git_runs(git: &Path) -> Vec<PathBuf> {
    let parts = GIT_RUNS.map(|name| git.join(name));
    let held =
        |part: &PathBuf| std::fs::symlink_metadata(part).is_ok_and(|part| !part.is_symlink());
    match parts.iter().all(held) {
        true => parts.into(),
        false => vec![git.to_owned()],
    }
}

/// Whether `path`, which `PROTECTED` names, is a `.git` directory, kept read-only only in part.
fn in_part(path: &Path) -> bool {
    let named = path.file_name().and_then(|name| name.to_str());
    named.is_some_and(|name| name.eq_ignore_ascii_case(".git"))
        && std::fs::symlink_metadata(path).is_ok_and(|path| path.is_dir())
}

/// The Git directories outside `root` that the `.git` file of it or a directory above names, as
/// a linked worktree's: kept readable, for Git to work there, wherever they are (under `/tmp`,
/// the sandbox's own), but in what is `granted` writable.
pub(super) fn linked_git(root: &Path, granted: &[PathBuf]) -> Vec<PathBuf> {
    let dotgit = root.ancestors().map(|directory| directory.join(".git"));
    let Some(dotgit) = dotgit.into_iter().find(|dotgit| dotgit.exists()) else {
        return Vec::new();
    };
    let gitdir = pointed_to(&dotgit);
    let common = gitdir.as_deref().and_then(common_dir);
    (gitdir.into_iter().chain(common))
        .filter(|real| !real.starts_with(root))
        .filter(|real| !granted.iter().any(|directory| real.starts_with(directory)))
        .collect()
}

/// The common Git directory, with the config and hooks, that a worktree's Git directory names.
pub(super) fn common_dir(gitdir: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(gitdir.join("commondir")).ok()?;
    crate::os::canonicalize(&gitdir.join(text.trim())).ok()
}

/// The Git directory that the `.git` file `dotgit` names.
pub(super) fn pointed_to(dotgit: &Path) -> Option<PathBuf> {
    if dotgit.file_name()? != ".git" {
        return None;
    }
    let text = std::fs::read_to_string(dotgit).ok()?;
    let gitdir = text.trim().strip_prefix("gitdir:")?.trim();
    crate::os::canonicalize(&dotgit.parent()?.join(gitdir)).ok()
}

/// The directories between the real directory `root` and each path `kept` in it, to be mounted
/// on themselves: a command can rename a directory holding a mount, then put another Git
/// directory where the protected one was, but not rename a mount point itself.
#[cfg(unix)]
fn pinned(root: &Path, kept: &[PathBuf]) -> std::collections::BTreeSet<PathBuf> {
    kept.iter()
        .filter_map(|path| path.strip_prefix(root).ok())
        .flat_map(|inside| inside.ancestors().skip(1))
        .filter(|directory| !directory.as_os_str().is_empty())
        .map(|directory| root.join(directory))
        .collect()
}

/// WSL2 mounts the root filesystem again here (`distro`), next to WSLg's X11 and audio sockets.
#[cfg(unix)]
const WSLG: &str = "/mnt/wslg";
#[cfg(unix)]
const WSLG_DISTRO: &str = "/mnt/wslg/distro";

/// The paths the user's settings hide as the credential stores are
/// (`sandbox.filesystem.denyRead`), and those they re-open inside them (`allowRead`), and how
/// far the agent's reads reach besides (`blockReadsOutsideWorkingDirectories`).
#[derive(Default, Clone, PartialEq, Debug)]
pub struct Reads {
    pub deny: Vec<PathBuf>,
    pub allow: Vec<PathBuf>,
    pub reach: Reach,
}

/// What is hidden besides what `denyRead` names, but for what the agent works with and what
/// `allowRead` re-opens.
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reach {
    /// Nothing more.
    #[default]
    Everything,
    /// The home directory, the other users' homes and the mounted drives; PATH's programs and
    /// git's configuration in the home directory kept (`true`).
    Project,
    /// All but the system's own directories (`"minimal"`, Codex's `:minimal`); on Windows as
    /// `Project`.
    Minimal,
}

impl Reach {
    pub fn kept(self) -> bool {
        self != Reach::Everything
    }
}

impl Reads {
    /// These with `paths` re-opened too: what the agent works in and may write stays readable
    /// in a denied directory, unless `deny` names it itself; what `deny` names in it stays hidden.
    pub(super) fn opening(&self, paths: impl IntoIterator<Item = PathBuf>) -> Reads {
        let mut reads = self.clone();
        if !reads.deny.is_empty() || reads.reach.kept() {
            reads.allow.extend(paths);
        }
        reads
    }

    /// These without the reach: for what Scramjet itself reads (the instructions'
    /// files) and commands that run unconfined.
    pub(super) fn without_reach(&self) -> Reads {
        Reads {
            reach: Reach::Everything,
            ..self.clone()
        }
    }
}

/// What the project-only reach hides: the home directory, the other users' homes and the mounted
/// drives (WSL's Windows drives among them); on Windows the home directory and the profiles
/// directory holding the others.
fn outside_roots(home: &Path) -> Vec<PathBuf> {
    let mut roots = vec![home.to_owned()];
    if cfg!(windows) {
        roots.extend(home.parent().map(Path::to_owned));
        return roots;
    }
    let common = ["/home", "/root", "/mnt", "/media"];
    let apple = ["/Users", "/Volumes"];
    let named = common.iter().chain(
        cfg!(target_os = "macos")
            .then_some(&apple)
            .into_iter()
            .flatten(),
    );
    roots.extend(named.map(PathBuf::from));
    roots
}

/// The system's own directories, which the minimal reach keeps: programs and their libraries,
/// configuration, and the kernel's and temporary directories the sandbox mounts afresh.
const SYSTEM: &[&str] = match cfg!(target_os = "macos") {
    true => &[
        "usr",
        "bin",
        "sbin",
        "opt",
        "etc",
        "tmp",
        "var",
        "private",
        "dev",
        "System",
        "Library",
        "Applications",
    ],
    false => &[
        "usr", "etc", "opt", "bin", "sbin", "lib", "lib32", "lib64", "libx32", "dev", "proc",
        "sys", "tmp", "run",
    ],
};

/// What the minimal reach hides: each entry at the top of `top` but `SYSTEM`'s. Symlinks are
/// left, as `/bin` to `usr/bin`: what they lead to is judged where it is.
fn outside_system(top: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(top).into_iter().flatten().flatten();
    let mut outside: Vec<PathBuf> = entries
        .filter(|entry| entry.file_type().is_ok_and(|kind| !kind.is_symlink()))
        .filter(|entry| !SYSTEM.iter().any(|name| entry.file_name() == *name))
        .map(|entry| entry.path())
        .collect();
    outside.sort();
    outside
}

/// What the project-only reach keeps readable in the home directory besides the project and
/// what Scramjet gave the agent: the directories on `PATH` there with their install prefixes
/// and where their programs' symlinks lead, the toolchains' stores those programs read, and what
/// git needs to commit as the user.
fn kept_in_reach(
    home: &Path,
    variable: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Vec<PathBuf> {
    let home = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_owned());
    let local = home.join(".local");
    let mut kept = Vec::new();
    let keep = |directory: &Path, kept: &mut Vec<PathBuf>| {
        if !directory.starts_with(&home) || directory == home {
            return;
        }
        kept.push(directory.to_owned());
        if directory.file_name().is_some_and(|name| name == "bin")
            && let Some(prefix) = directory.parent()
            && prefix != home
            && prefix != local
        {
            kept.push(prefix.to_owned());
        }
    };
    let path = variable("PATH").unwrap_or_default();
    for directory in std::env::split_paths(&path).filter(|path| path.is_absolute()) {
        let Ok(real) = std::fs::canonicalize(&directory) else {
            continue;
        };
        if !real.starts_with(&home) {
            continue;
        }
        keep(&real, &mut kept);
        let entries = std::fs::read_dir(&real).into_iter().flatten().flatten();
        let linked = entries.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_symlink()));
        for target in linked.filter_map(|entry| std::fs::canonicalize(entry.path()).ok()) {
            if let Some(directory) = target.parent().filter(|directory| *directory != real) {
                keep(directory, &mut kept);
            }
        }
    }
    let set = |name: &str| {
        variable(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    kept.push(set("RUSTUP_HOME").unwrap_or_else(|| home.join(".rustup")));
    let data = set("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"));
    kept.push(data.join("uv"));
    kept.push(home.join(".gitconfig"));
    let config = set("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
    kept.push(config.join("git"));
    kept.extend(set("GIT_CONFIG_GLOBAL"));
    // Windows' temporary directory is in the home directory, where /tmp is not.
    if cfg!(windows) {
        kept.push(std::env::temp_dir());
    }
    kept.sort();
    kept.dedup();
    kept
}

/// How subagents' tools are confined (the settings' `sandbox.subagents`): whether their
/// commands reach the network, the paths hidden from them and re-opened, and where those whose
/// agent lists `write` or `edit` may write.
#[derive(Default, Clone, PartialEq, Debug)]
pub struct Subagents {
    pub network: bool,
    pub reads: Reads,
    /// `workspace-write`: a child's working directory writable, but what `PROTECTED` names.
    pub mode: SandboxMode,
    /// `sandbox.subagents.filesystem.allowWrite`: directories writable to them too.
    pub writable: Vec<PathBuf>,
}

impl Subagents {
    /// The sandbox of a child that may write, working in `cwd` of the project `root`: `cwd`
    /// writable in `workspace-write`, and `writable`'s directories, each only where the sandbox
    /// of the main agent, `main`, lets it write too. Else why it writes nowhere. Also what of
    /// `writable` could not be granted. A worktree made for the child, `own`, is writable whatever
    /// the main agent's sandbox: it holds none of the user's files.
    pub(super) fn writer(
        &self,
        root: &Path,
        cwd: &Path,
        main: Option<&Sandbox>,
        own: bool,
    ) -> (Result<Sandbox, String>, Vec<String>) {
        if self.mode == SandboxMode::ReadOnly && self.writable.is_empty() {
            let why = "subagents run read-only here (sandbox.subagents.mode)";
            return (Err(why.to_owned()), Vec::new());
        }
        let kept: Vec<PathBuf> = main.map_or_else(Vec::new, |main| {
            (main.protected_paths(root).into_iter())
                .chain(main.read_only_project(root))
                .collect()
        });
        // A directory holding what the main agent keeps read-only, as its project's `.git` below
        // a child working above the project, is the child's only where it keeps that so too.
        let allowed = |path: &Path| {
            main.is_none_or(|main| main.check_write(root, path).is_ok())
                && (kept.iter()).all(|kept| {
                    !kept.starts_with(path)
                        || (protected(path).iter()).any(|(own, _)| kept.starts_with(own))
                })
        };
        let mut capped = false;
        let mut sandbox = Sandbox {
            mode: SandboxMode::ReadOnly,
            network: self.network,
            writable: Vec::new(),
        };
        if self.mode == SandboxMode::WorkspaceWrite {
            match own || allowed(&std::fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_owned())) {
                true => sandbox.mode = SandboxMode::WorkspaceWrite,
                false => capped = true,
            }
        }
        let mut said = Vec::new();
        for directory in &self.writable {
            match sandbox.grant(cwd, &directory.to_string_lossy()) {
                Ok(real) if !allowed(&real) => {
                    sandbox.writable.pop();
                    capped = true;
                    said.push(format!(
                        "{}: in sandbox.subagents.filesystem.allowWrite; not writable, as the \
main agent's sandbox leaves it, or some of it, read-only",
                        real.display()
                    ));
                }
                Ok(_) => {}
                Err(error) if error.ends_with("already writable") => {}
                Err(error) => said.push(format!(
                    "{error}: in sandbox.subagents.filesystem.allowWrite; not writable"
                )),
            }
        }
        if !sandbox.writable_roots(cwd).is_empty() {
            return (Ok(sandbox), said);
        }
        let why = match capped {
            true => format!(
                "the main agent's sandbox leaves {}, or some of it, read-only",
                cwd.display()
            ),
            false => "none of sandbox.subagents.filesystem.allowWrite can be written".to_owned(),
        };
        (Err(why), said)
    }
}

/// How a subagent's tools describe the network its read-only sandbox has.
pub(super) fn network_said(network: bool) -> &'static str {
    match network {
        true => "with network access",
        false => "without network",
    }
}

/// What a failed command naming `unseen` (`Hidden::unseen_in_tmp`) is told after its output,
/// then `way_out` of `it` or `them`, what the agent can do when a command needs them: sandboxed commands not
/// seeing what other programs, or the agent that started a subagent, put in `/tmp` is otherwise
/// taken for a missing file (a session of 2026-11-19).
pub(super) fn unseen_in_tmp(unseen: &[PathBuf], way_out: impl Fn(&str) -> String) -> String {
    let named: Vec<String> = unseen
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    let (is, it) = match named.len() {
        1 => ("is", "it"),
        _ => ("are", "them"),
    };
    format!(
        "\n\nScramjet: {} {is} in the user's /tmp, which this sandbox's commands do not see: \
         they have a private /tmp of their own. read, grep, find and ls reach {it} there. If a \
         command needs {it}, {}",
        named.join(", "),
        way_out(it)
    )
}

/// The directory an agent's sandboxed commands have as `/tmp` on Linux, made at the first and
/// kept for the next (`scramjet-tmp-PID-N`, the user's alone, in the temporary directory),
/// removed with the agent or as the process exits, else by a later run (`leftovers`), as it is
/// locked while held; none made, each command has a fresh one.
#[derive(Default)]
pub(super) struct Scratch(std::sync::OnceLock<Option<(PathBuf, Option<std::fs::File>)>>);

/// The `Scratch` directories made, removed by `remove_scratch` at an exit, which runs no
/// destructors.
static SCRATCH: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

extern "C" fn remove_scratch() {
    // A thread holding it as the process exits leaves its directory rather than hang the exit.
    if let Ok(directories) = SCRATCH.try_lock() {
        for directory in directories.iter() {
            super::leftovers::remove(directory);
        }
    }
}

impl Scratch {
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn path(&self) -> Option<&Path> {
        let made = self.0.get_or_init(Scratch::make);
        made.as_ref().map(|(path, _)| path.as_path())
    }

    /// The directory if a command or a write has made it.
    #[cfg(target_os = "linux")]
    fn made(&self) -> Option<&Path> {
        let made = self.0.get().and_then(Option::as_ref);
        made.map(|(path, _)| path.as_path())
    }

    fn make() -> Option<(PathBuf, Option<std::fs::File>)> {
        static AT_EXIT: std::sync::Once = std::sync::Once::new();
        // SAFETY: `remove_scratch` neither unwinds nor exits.
        AT_EXIT.call_once(|| unsafe {
            libc::atexit(remove_scratch);
        });
        let mut builder = std::fs::DirBuilder::new();
        crate::os::private_directory(&mut builder);
        let mut directories = SCRATCH
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for n in 0u64.. {
            let name = format!("scramjet-tmp-{}-{n}", std::process::id());
            let path = std::env::temp_dir().join(name);
            match builder.create(&path) {
                Ok(()) => {
                    directories.push(path.clone());
                    let lock = super::leftovers::hold(&path);
                    return Some((path, lock));
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => return None,
            }
        }
        None
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Some(Some((path, lock))) = self.0.take() {
            drop(lock);
            super::leftovers::remove(&path);
            let mut directories = SCRATCH
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            directories.retain(|directory| *directory != path);
        }
    }
}

/// The credential stores that exist, by their real paths. In the sandbox a hidden file reads
/// as empty and a hidden directory has no entries, both read-only.
#[derive(Default, Clone)]
pub(super) struct Hidden {
    /// What sandboxed commands have as `/tmp`, kept between them; none, a fresh one each.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    scratch: Option<std::sync::Arc<Scratch>>,
    files: Vec<PathBuf>,
    directories: Vec<PathBuf>,
    /// Device and inode of each, which another mount of the same filesystem shares.
    identities: Vec<(u64, u64)>,
    /// The `TMUX_TMPDIR` of tmux servers that commands with the stores hidden start.
    #[cfg_attr(windows, allow(dead_code))]
    tmux: Option<PathBuf>,
    /// Those of `files` and `directories` the user's `denyRead` hides, not holding credentials,
    /// and the reach's.
    denied: Vec<PathBuf>,
    /// Those of `denied` the reach hides.
    outside: Vec<PathBuf>,
    /// What `allowRead` re-opens in a denied directory, by real path, never in a store; a hidden
    /// path inside one stays hidden.
    allowed: Vec<PathBuf>,
    allowed_identities: Vec<(u64, u64)>,
    /// Whether `/add-dir` re-opens a path outside the reach: only with the main
    /// agent's sandbox on, which grants it.
    grantable: bool,
    /// Whether the credential stores and variables are left as they are, as `hideCredentials`
    /// leaves them without a sandbox, and only what the settings hide is.
    #[cfg_attr(windows, allow(dead_code))]
    stores_shown: bool,
    /// Whether commands run without a sandbox are kept off the network (`offline`).
    #[cfg_attr(windows, allow(dead_code))]
    offline: bool,
}

impl Hidden {
    /// Nothing but this user's tmux servers, whose commands would run on the network: for the
    /// commands kept off it alone.
    pub(super) fn nothing() -> Hidden {
        Hidden {
            stores_shown: true,
            ..Default::default()
        }
        .apart_from_tmux()
    }

    /// These, with sandboxed commands having `scratch` as `/tmp`.
    pub(super) fn scratch(self, scratch: &std::sync::Arc<Scratch>) -> Hidden {
        Hidden {
            scratch: Some(scratch.clone()),
            ..self
        }
    }

    /// Where sandboxed commands have `path`, given in `/tmp`, when their private `/tmp` holds it
    /// rather than a directory bound into it (`bound`, the re-opened paths): for a write, made
    /// there; else only where something is. With the directory, for its name to be shown as
    /// `/tmp` again. None elsewhere, and on other systems, whose commands share `/tmp`.
    #[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
    pub(super) fn in_scratch(
        &self,
        path: &Path,
        bound: &[PathBuf],
        write: bool,
    ) -> Option<(PathBuf, PathBuf)> {
        #[cfg(not(target_os = "linux"))]
        return None;
        #[cfg(target_os = "linux")]
        {
            let rest = path.strip_prefix("/tmp").ok()?;
            let scratch = self.scratch.as_deref()?;
            let scratch = match write {
                true => scratch.path(),
                false => scratch.made(),
            }?;
            let kept = |kept: &PathBuf| path.starts_with(kept);
            if path.starts_with(scratch) || bound.iter().chain(&self.allowed).any(kept) {
                return None;
            }
            let mapped = scratch.join(rest);
            (write || mapped.symlink_metadata().is_ok()).then(|| (mapped, scratch.to_owned()))
        }
    }

    /// The paths under `/tmp` that `command` names which sandboxed commands do not see, as their
    /// private `/tmp` holds no such path and none is bound into it (`bound`, the re-opened
    /// paths), while the user's `/tmp` has it, not hidden. None on other systems, whose commands
    /// share `/tmp`.
    #[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
    pub(super) fn unseen_in_tmp(&self, command: &str, bound: &[PathBuf]) -> Vec<PathBuf> {
        #[cfg(not(target_os = "linux"))]
        return Vec::new();
        #[cfg(target_os = "linux")]
        {
            let Some(scratch) = self.scratch.as_deref().and_then(Scratch::made) else {
                return Vec::new();
            };
            let word = |c: char| c.is_ascii_alphanumeric() || "/._-+@%".contains(c);
            let mut unseen: Vec<PathBuf> = Vec::new();
            for word in command.split(|c: char| !word(c)) {
                let path = Path::new(word.trim_end_matches(['.', '/']));
                let Ok(rest) = path.strip_prefix("/tmp") else {
                    continue;
                };
                let kept = |kept: &PathBuf| path.starts_with(kept);
                if rest.as_os_str().is_empty()
                    || rest
                        .components()
                        .any(|part| part == std::path::Component::ParentDir)
                    || unseen.iter().any(|seen| seen == path)
                    || bound.iter().chain(&self.allowed).any(kept)
                    || scratch.join(rest).symlink_metadata().is_ok()
                    || path.symlink_metadata().is_err()
                    || self.check(path).is_err()
                {
                    continue;
                }
                unseen.push(path.to_owned());
            }
            unseen
        }
    }

    /// These, with commands run without a sandbox kept off the network if `offline`.
    pub(super) fn offline(self, offline: bool) -> Hidden {
        Hidden { offline, ..self }
    }

    /// Those of this user's home directory, Scramjet 1's `auth.json` wherever
    /// `SCRAMJET_CODING_AGENT_DIR` puts it, the own one (`login::auth_file`), the files and
    /// directories `named` (the providers' `credentialFiles`), those `reads` denies but
    /// re-opens, and this user's tmux servers.
    pub(super) fn current(named: &[PathBuf], reads: &Reads) -> Hidden {
        Hidden::stores(named, reads).apart_from_tmux()
    }

    /// `current` but the credential stores and variables: only what `reads` hides.
    pub(super) fn settings(reads: &Reads) -> Hidden {
        let mut hidden = Hidden {
            stores_shown: true,
            ..Default::default()
        };
        hidden.limit(reads);
        hidden.apart_from_tmux()
    }

    /// These, with this user's tmux servers hidden.
    fn apart_from_tmux(self) -> Hidden {
        #[cfg_attr(windows, allow(unused_mut))]
        let mut hidden = self;
        #[cfg(unix)]
        {
            let base = std::env::var_os("TMUX_TMPDIR").filter(|base| !base.is_empty());
            let base = base.map_or_else(|| PathBuf::from("/tmp"), PathBuf::from);
            let own = super::session::state_directory().map(|directory| directory.join("tmux"));
            hidden.keep_tmux_apart(&base, own.ok());
        }
        hidden
    }

    /// `current`'s credential stores and paths denied, without the tmux servers.
    pub(super) fn stores(named: &[PathBuf], reads: &Reads) -> Hidden {
        let own = super::login::auth_file();
        if let Some(own) = &own {
            super::login::make(own);
        }
        let also = (own.into_iter())
            .chain(relocated(|name| std::env::var_os(name)))
            .chain(named.iter().cloned())
            .collect();
        let mut hidden =
            std::env::home_dir().map_or_else(Hidden::default, |home| Hidden::under(&home, also));
        hidden.limit(reads);
        hidden
    }

    /// Hides what `reads` denies and what its reach leaves out, but what it re-opens.
    fn limit(&mut self, reads: &Reads) {
        self.deny(&reads.deny);
        match (reads.reach, std::env::home_dir()) {
            (Reach::Minimal, _) if cfg!(unix) => self.deny_outside(&outside_system(Path::new("/"))),
            (Reach::Project | Reach::Minimal, Some(home)) => {
                self.reach(&home, |name| std::env::var_os(name))
            }
            _ => {}
        }
        self.allow(&reads.allow);
    }

    /// These, with the reach's refusal naming `/add-dir`, which a sandbox on can grant.
    pub(super) fn grantable(self) -> Hidden {
        Hidden {
            grantable: true,
            ..self
        }
    }

    /// Hides what the project-only reach leaves out for the user whose home is `home`, with
    /// the environment's `variable`s, but what it keeps.
    fn reach(&mut self, home: &Path, variable: impl Fn(&str) -> Option<std::ffi::OsString>) {
        self.deny_outside(&outside_roots(home));
        self.allow(&kept_in_reach(home, variable));
    }

    /// Hides `paths` too, those that exist, each a file or a directory.
    pub(super) fn deny(&mut self, paths: &[PathBuf]) {
        self.deny_as(paths, false);
    }

    /// Hides `paths` as outside the reach.
    fn deny_outside(&mut self, paths: &[PathBuf]) {
        self.deny_as(paths, true);
    }

    fn deny_as(&mut self, paths: &[PathBuf], outside: bool) {
        for real in paths
            .iter()
            .filter_map(|path| std::fs::canonicalize(path).ok())
        {
            if (self.files.iter().chain(&self.directories)).any(|hidden| *hidden == real) {
                continue;
            }
            if outside {
                self.outside.push(real.clone());
            }
            self.identities.extend(identity(&real));
            match real.is_dir() {
                true => self.directories.push(real.clone()),
                false => self.files.push(real.clone()),
            }
            self.denied.push(real);
        }
        self.files.sort();
        self.directories.sort();
    }

    /// Re-opens those of `paths` that exist in a denied directory, unless they are in a store
    /// (or are one): `allowRead` cannot uncover what `hideCredentials` hides. A path denied
    /// itself stays hidden, but for a directory the reach alone hides, which is shown whole.
    pub(super) fn allow(&mut self, paths: &[PathBuf]) {
        for real in paths
            .iter()
            .filter_map(|path| std::fs::canonicalize(path).ok())
        {
            if self.outside.contains(&real) {
                self.directories.retain(|directory| *directory != real);
                self.files.retain(|file| *file != real);
                self.denied.retain(|denied| *denied != real);
                if let Some(found) = identity(&real) {
                    self.identities.retain(|identity| *identity != found);
                }
                self.outside.retain(|outside| *outside != real);
                continue;
            }
            let in_denied = (self.directories.iter()).any(|directory| {
                self.denied.contains(directory) && real.starts_with(directory) && real != *directory
            });
            let in_store = (self.files.iter().chain(&self.directories))
                .any(|store| !self.denied.contains(store) && real.starts_with(store));
            if in_denied && !in_store && !self.allowed.contains(&real) {
                self.allowed_identities.extend(identity(&real));
                self.allowed.push(real);
            }
        }
        self.allowed.sort();
    }

    /// Whether `path` is hidden: the innermost hidden or re-opened path holding it is hidden.
    /// `strict` leaves out a hidden path equal to `path`.
    fn covered(&self, path: &Path, strict: bool) -> bool {
        let depth = |found: &PathBuf| found.components().count();
        let hidden = (self.files.iter().chain(&self.directories))
            .filter(|hidden| path.starts_with(hidden) && !(strict && *hidden == path))
            .map(depth)
            .max();
        let allowed = (self.allowed.iter())
            .filter(|allowed| path.starts_with(allowed))
            .map(depth)
            .max();
        hidden.is_some_and(|hidden| allowed.is_none_or(|allowed| allowed <= hidden))
    }

    /// Why `path`, found hidden, is: by the user's `denyRead` or outside the reach,
    /// whichever holds it the closer, unless it is in a store.
    fn refusal(&self, path: &Path) -> String {
        let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        if in_processes(&real) {
            return format!(
                "{}: in a process's directory of /proc ({}), all hidden from the file tools as \
                 its environment holds credentials; bash can read what is there",
                path.display(),
                real.display()
            );
        }
        let store = (self.files.iter().chain(&self.directories))
            .filter(|hidden| !self.denied.contains(hidden))
            .any(|store| real.starts_with(store));
        let innermost = (self.denied.iter())
            .filter(|denied| real.starts_with(denied))
            .max_by_key(|denied| denied.components().count());
        match innermost.filter(|_| !store) {
            None => format!("{}: hidden, as it holds credentials", path.display()),
            Some(denied) if self.outside.contains(denied) => format!(
                "{}: outside the project, which the user's settings keep from the agent \
                 (blockReadsOutsideWorkingDirectories); ask the user to add it with {}",
                path.display(),
                match self.grantable {
                    true => "/add-dir or sandbox.filesystem.allowRead",
                    false => "sandbox.filesystem.allowRead",
                }
            ),
            Some(_) => format!(
                "{}: hidden by the user's settings (sandbox.filesystem.denyRead)",
                path.display()
            ),
        }
    }

    /// The stores that exist, files and directories, by their real paths, but those in another.
    pub(super) fn listed(named: &[PathBuf]) -> Vec<PathBuf> {
        let hidden = Hidden::stores(named, &Reads::default());
        let (files, directories) = hidden.mounted();
        let mut listed: Vec<PathBuf> = files.chain(directories).cloned().collect();
        listed.sort();
        listed
    }

    /// The files and the directories to mount over: bubblewrap cannot mount in a hidden
    /// directory, which is read-only and hides them anyway.
    fn mounted(
        &self,
    ) -> (
        impl Iterator<Item = &PathBuf>,
        impl Iterator<Item = &PathBuf>,
    ) {
        let outside = |path: &&PathBuf| !self.covered(path, true);
        (
            self.files.iter().filter(outside),
            self.directories.iter().filter(outside),
        )
    }

    /// Whether `path` is in a hidden directory or holds a hidden store, which a mount there would
    /// fail or uncover.
    #[cfg(unix)]
    fn overlaps(&self, path: &Path) -> bool {
        self.covered(path, false)
            || self
                .files
                .iter()
                .chain(&self.directories)
                .any(|store| store.starts_with(path))
    }

    /// Hides the sockets of tmux servers under `base` (as `TMUX_TMPDIR`), which run what a client
    /// asks with everything visible, and has hidden commands start their own under `own`, so that
    /// sessions the user opens on a server of `base` never have the stores hidden.
    #[cfg(unix)]
    fn keep_tmux_apart(&mut self, base: &Path, own: Option<PathBuf>) {
        let name = format!("tmux-{}", rustix::process::getuid().as_raw());
        let sockets = base.join(&name);
        // Made as tmux makes it: bubblewrap would leave a mount point it made open to others,
        // which tmux then refuses to use.
        let _ = crate::os::private_directory(&mut std::fs::DirBuilder::new()).create(&sockets);
        let own = own
            .filter(|own| std::fs::create_dir_all(own).is_ok())
            .and_then(|own| std::fs::canonicalize(own).ok());
        // Run from a hidden command, or in a session one started, `base` is `own`, whose servers
        // have the stores hidden.
        let theirs = own.as_ref().map(|own| own.join(&name));
        if let Some(real) = std::fs::canonicalize(&sockets)
            .ok()
            .filter(|real| real.is_dir() && Some(real) != theirs.as_ref())
        {
            self.identities.extend(identity(&real));
            self.directories.push(real);
        }
        // Re-opened where the reach alone hides it; inside what `denyRead` hides, commands start
        // no server.
        if let Some(own) = &own {
            let innermost = (self.denied.iter())
                .filter(|denied| own.starts_with(denied))
                .max_by_key(|denied| denied.components().count());
            if innermost.is_some_and(|denied| self.outside.contains(denied)) {
                self.allow(std::slice::from_ref(own));
            }
        }
        self.tmux = own.filter(|own| !self.covered(own, false));
    }

    /// The common stores in `home`, and `also`, each a file or a directory.
    pub(super) fn under(home: &Path, also: Vec<PathBuf>) -> Hidden {
        let common = HIDDEN_FILES.iter().chain(&HIDDEN_DIRECTORIES);
        let stores = common.map(|name| home.join(name)).chain(also);
        let mut real: Vec<PathBuf> = stores
            .filter_map(|path| std::fs::canonicalize(path).ok())
            .collect();
        real.sort();
        real.dedup();
        let (directories, files): (Vec<_>, Vec<_>) = real.into_iter().partition(|p| p.is_dir());
        let identities = files
            .iter()
            .chain(&directories)
            .filter_map(|path| identity(path));
        Hidden {
            identities: identities.collect(),
            files,
            directories,
            scratch: None,
            tmux: None,
            denied: Vec::new(),
            outside: Vec::new(),
            allowed: Vec::new(),
            allowed_identities: Vec::new(),
            grantable: false,
            stores_shown: false,
            offline: false,
        }
    }

    /// Refuses a path that is, or is in, a hidden store, also through a symlink or another
    /// mount of its filesystem.
    pub(super) fn check(&self, path: &Path) -> Result<(), String> {
        let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        let found = in_processes(&real)
            || match cfg!(unix) {
                // The innermost of the hidden and the re-opened decides.
                true => (real.ancestors().filter_map(identity))
                    .find(|found| {
                        self.identities.contains(found) || self.allowed_identities.contains(found)
                    })
                    .is_some_and(|found| self.identities.contains(&found)),
                // No identity to compare: by the stores' real paths.
                false => self.covered(&real, false),
            };
        match found {
            true => Err(self.refusal(path)),
            false => Ok(()),
        }
    }

    /// Whether a walk that follows no symlinks came to a store: an entry of `metadata` (not
    /// followed) whose real path is `real`. By identity, so another mount or a hard link is
    /// caught too; on Windows, which has none to compare, by the real path. A denied directory
    /// holding what `allowRead` re-opens is walked, its other entries left out by path.
    pub(super) fn is_store(&self, real: &Path, metadata: &std::fs::Metadata) -> bool {
        if in_processes(real) {
            return true;
        }
        #[cfg(unix)]
        let found = {
            use std::os::unix::fs::MetadataExt;
            self.identities.contains(&(metadata.dev(), metadata.ino()))
                || (!self.allowed.is_empty() && self.covered(real, false))
        };
        #[cfg(not(unix))]
        let found = {
            let _ = metadata;
            self.covered(real, false)
        };
        found && !self.allowed.iter().any(|allowed| allowed.starts_with(real))
    }

    /// `file`, opened at `path`, refused as `check` refuses a path, checked on the file opened: a
    /// symlink swapped in after a check by path (by a bash call running alongside) cannot lead a
    /// read or write into a store.
    pub(super) fn opened(
        &self,
        path: &Path,
        file: std::io::Result<std::fs::File>,
    ) -> Result<std::fs::File, String> {
        let failed = |error: std::io::Error| format!("{}: {error}", path.display());
        let file = file.map_err(failed)?;
        match self.holds(&file, path).map_err(failed)? {
            true => Err(self.refusal(path)),
            false => Ok(file),
        }
    }

    /// Whether `file` (opened at `path`) is, or is in, a store, walking up from the directory
    /// holding it by `..`, never by path: a bash call with the stores hidden cannot move their
    /// mount points, but can rename the directories above them while a path is looked up.
    #[cfg(windows)]
    fn holds(&self, _: &std::fs::File, path: &Path) -> std::io::Result<bool> {
        Ok(self.check(path).is_err())
    }

    #[cfg(unix)]
    fn holds(&self, file: &std::fs::File, path: &Path) -> std::io::Result<bool> {
        use rustix::fs::{AtFlags, FileType, Mode, OFlags};
        let up = LOOKUP | OFlags::DIRECTORY | OFlags::CLOEXEC;
        // As std's `MetadataExt::dev`: macOS's `st_dev` is an `i32`.
        #[allow(clippy::unnecessary_cast)]
        let key = |stat: &rustix::fs::Stat| (stat.st_dev as u64, stat.st_ino as u64);
        if opened_path(file).is_ok_and(|real| in_processes(&real)) {
            return Ok(true);
        }
        let stat = rustix::fs::fstat(file)?;
        if self.identities.contains(&key(&stat)) {
            return Ok(true);
        }
        if self.allowed_identities.contains(&key(&stat)) {
            return Ok(false);
        }
        let mut directory = if FileType::from_raw_mode(stat.st_mode) == FileType::Directory {
            rustix::fs::openat(file, ".", up, Mode::empty())?
        } else {
            let real = opened_path(file).or_else(|_| std::fs::canonicalize(path))?;
            let (Some(parent), Some(name)) = (real.parent(), real.file_name()) else {
                return Err(std::io::Error::other("not a file"));
            };
            let directory = rustix::fs::open(parent, up, Mode::empty())?;
            let named = rustix::fs::statat(&directory, name, AtFlags::SYMLINK_NOFOLLOW)?;
            if key(&named) != key(&stat) {
                return Err(std::io::Error::other("moved while it was checked"));
            }
            directory
        };
        loop {
            let here = key(&rustix::fs::fstat(&directory)?);
            if self.identities.contains(&here) {
                return Ok(true);
            }
            if self.allowed_identities.contains(&here) {
                return Ok(false);
            }
            let parent = rustix::fs::openat(&directory, "..", up, Mode::empty())?;
            if key(&rustix::fs::fstat(&parent)?) == here {
                return Ok(false);
            }
            directory = parent;
        }
    }
}

/// Whether `real` is in a process's directory of `/proc` (`self` and `thread-self` lead to one),
/// whose `environ` holds what the process was started with, a provider's key among it. The
/// sandbox's commands see their own processes only; the file tools run in the agent's.
fn in_processes(real: &Path) -> bool {
    if !cfg!(any(target_os = "linux", target_os = "android")) {
        return false;
    }
    let mut parts = real.components().skip(1).map(|part| part.as_os_str());
    parts.next().is_some_and(|top| top == "proc")
        && parts
            .next()
            .and_then(|name| name.to_str())
            .is_some_and(|name| {
                name == "self"
                    || name == "thread-self"
                    || (!name.is_empty() && name.bytes().all(|byte| byte.is_ascii_digit()))
            })
}

/// Where an open file is now, as the system knows it, not by its path, which a rename can change.
#[cfg(all(unix, not(target_vendor = "apple")))]
fn opened_path(file: &std::fs::File) -> std::io::Result<PathBuf> {
    use std::os::fd::AsRawFd;
    std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()))
}
#[cfg(target_vendor = "apple")]
fn opened_path(file: &std::fs::File) -> std::io::Result<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let path = rustix::fs::getpath(file)?;
    Ok(PathBuf::from(std::ffi::OsString::from_vec(
        path.into_bytes(),
    )))
}

/// Opens a directory to look in, needing no permission to list it where the system allows.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(super) const LOOKUP: rustix::fs::OFlags = rustix::fs::OFlags::PATH;
#[cfg(all(unix, not(any(target_os = "linux", target_os = "android"))))]
pub(super) const LOOKUP: rustix::fs::OFlags = rustix::fs::OFlags::RDONLY;

fn identity(path: &Path) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(path)
            .ok()
            .map(|metadata| (metadata.dev(), metadata.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

/// `bash -c command` in `root`, confined, and on the network if `network` says so (on Windows
/// the low integrity level never keeps it off).
pub(super) fn command(
    root: &Path,
    command: &str,
    hidden: &Hidden,
    network: bool,
) -> Result<Command, String> {
    let read_only = Sandbox {
        mode: SandboxMode::ReadOnly,
        network,
        writable: Vec::new(),
    };
    let mut process = confined(root, hidden, (network && cfg!(unix)).then_some(&read_only))?;
    process.arg(super::tools::shell_program()?);
    super::tools::bash_runs(&mut process, command);
    Ok(process)
}

/// `bash -c command` in `root`, confined as `sandbox` says.
pub(super) fn sandboxed(
    root: &Path,
    command: &str,
    hidden: &Hidden,
    sandbox: &Sandbox,
) -> Result<Command, String> {
    let mut process = confined(root, hidden, Some(sandbox))?;
    process.arg(super::tools::shell_program()?);
    super::tools::bash_runs(&mut process, command);
    Ok(process)
}

/// `bash -c command` in `root` with everything as it is, writable and on the network, except the
/// credential stores, hidden as in the sandbox (`scripts/without-credentials.sh`). Unlike the
/// sandbox, it shares the process ids, so that a command's `setsid nohup … &` outlives
/// it, as outside. Kept `offline`, it is off the network, and on Linux the sockets in `/run`
/// are hidden as in the sandbox (D-Bus, Docker's, WSL's way to Windows' programs), through
/// which this machine's servers would reach it for it; on macOS every socket is closed, and
/// every Mach service but user lookups and preferences (LaunchServices, launchd's jobs).
#[cfg(windows)]
pub(super) fn hiding(_: &Path, _: &str, _: &Hidden) -> Result<Command, String> {
    Err(NOT_HIDDEN.to_owned())
}

#[cfg(unix)]
pub(super) fn hiding(root: &Path, command: &str, hidden: &Hidden) -> Result<Command, String> {
    if cfg!(target_os = "macos") {
        let (files, directories) = hidden.mounted();
        let hiding = seatbelt::Hiding {
            files: files.collect(),
            directories: directories.collect(),
            reopened: hidden.allowed.iter().map(|path| (path, true)).collect(),
        };
        let mut process = seatbelt::open(root, hiding, !hidden.offline);
        hide_variables(&mut process, hidden);
        if let Some(own) = &hidden.tmux {
            process.env("TMUX_TMPDIR", own);
        }
        process.arg(super::tools::shell_program()?);
        super::tools::bash_runs(&mut process, command);
        return Ok(process);
    }
    let mut process = Command::new(launcher());
    process.args(["--dev-bind", "/", "/", "--die-with-parent"]);
    if hidden.offline {
        process.args(["--unshare-net", "--tmpfs", "/run"]);
        let real_root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_owned());
        if real_root.starts_with("/run") {
            process.arg("--bind").arg(&real_root).arg(&real_root);
        }
    }
    hide(&mut process, hidden, &|_| true);
    // After what is hidden, as re-opening a directory above it would uncover it; not where it
    // is hidden, whose empty directory has no room for it.
    if Path::new(WSLG_DISTRO).is_dir() && !hidden.covered(Path::new(WSLG_DISTRO), false) {
        process.args(["--tmpfs", WSLG_DISTRO, "--remount-ro", WSLG_DISTRO]);
    }
    if let Some(own) = &hidden.tmux {
        process.env("TMUX_TMPDIR", own);
    }
    process.arg("--chdir").arg(root).arg("--");
    process.arg(super::tools::shell_program()?);
    super::tools::bash_runs(&mut process, command);
    Ok(process)
}

/// Bubblewrap up to the program to run. Its own namespaces keep the program off the network
/// and let a cancellation kill everything it started; a new session keeps it from typing into
/// the terminal; an empty `/run` and `/mnt/wslg` hide the session's sockets (D-Bus, WSL interop,
/// WSLg) through which a command could act outside, and WSL's second mount of `/`. `root` is
/// mounted again by its real path (bubblewrap cannot mount over an absolute
/// symlink) in case it is under `/tmp` or `/run`, before what is hidden, so that it stays
/// hidden in them. A `sandbox` makes `root` writable in `workspace-write`, but what stays
/// protected in it, and shares the network as it says, with the name servers that
/// `/etc/resolv.conf` leads to under `/run` or `/tmp` (systemd-resolved's).
#[cfg(windows)]
fn confined(root: &Path, _: &Hidden, sandbox: Option<&Sandbox>) -> Result<Command, String> {
    if sandbox.is_some() {
        return Err(UNAVAILABLE.to_owned());
    }
    low(root)
}

/// scramjet-rs started again in `root` to run, at the low integrity level, the program to follow.
#[cfg(windows)]
pub(super) fn low(root: &Path) -> Result<Command, String> {
    let program = std::env::current_exe()
        .map_err(|error| format!("cannot find Scramjet's own program: {error}"))?;
    let mut process = Command::new(program);
    process.arg(crate::os::LOW_INTEGRITY).current_dir(root);
    Ok(process)
}

/// The GPUs' devices under `dev` that exist: WSL's, NVIDIA's, DRM's and AMD's compute one.
#[cfg(unix)]
fn gpu_devices(dev: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dev) else {
        return Vec::new();
    };
    let mut devices: Vec<PathBuf> = (entries.flatten())
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            matches!(&*name, "dxg" | "dri" | "kfd") || name.starts_with("nvidia")
        })
        .map(|entry| entry.path())
        .collect();
    devices.sort();
    devices
}

#[cfg(unix)]
fn confined(root: &Path, hidden: &Hidden, sandbox: Option<&Sandbox>) -> Result<Command, String> {
    let writable = sandbox.is_some_and(|sandbox| sandbox.mode == SandboxMode::WorkspaceWrite);
    let network = sandbox.is_some_and(|sandbox| sandbox.network);
    let granted: Vec<PathBuf> = sandbox
        .map(|sandbox| sandbox.writable_roots(root))
        .unwrap_or_default()
        .into_iter()
        .skip(usize::from(writable))
        .collect();
    let kept = sandbox.map_or_else(Vec::new, |sandbox| sandbox.protected_paths(root));
    if cfg!(target_os = "macos") {
        return Ok(closed(root, hidden, writable, network, &granted, &kept));
    }
    let mut process = Command::new(launcher());
    process.args([
        "--unshare-all",
        "--die-with-parent",
        "--new-session",
        "--ro-bind",
        "/",
        "/",
        "--dev",
        "/dev",
        "--proc",
        "/proc",
        "--tmpfs",
        "/run",
    ]);
    for device in gpu_devices(Path::new("/dev")) {
        process.arg("--dev-bind").arg(&device).arg(&device);
    }
    match hidden.scratch.as_ref().and_then(|scratch| scratch.path()) {
        Some(scratch) => process.arg("--bind").arg(scratch).arg("/tmp"),
        None => process.args(["--tmpfs", "/tmp"]),
    };
    if network {
        process.arg("--share-net");
        let resolver = std::fs::canonicalize("/etc/resolv.conf").ok();
        if let Some(real) =
            resolver.filter(|real| real.starts_with("/run") || real.starts_with("/tmp"))
        {
            process.arg("--ro-bind").arg(&real).arg(&real);
        }
    }
    let real_root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_owned());
    let project_writable = writable || granted.contains(&real_root);
    let mut mounts: Vec<(PathBuf, bool)> = vec![(real_root.clone(), project_writable)];
    mounts.extend(
        (granted.iter().filter(|directory| **directory != real_root)).map(|d| (d.clone(), true)),
    );
    let mut kept = kept;
    kept.extend(linked_git(&real_root, &granted));
    kept.retain(|path| !hidden.overlaps(path));
    // What stays read-only in a writable directory, the project too, is pinned there from the
    // innermost writable mount holding it; a pin in a read-only one would make it writable.
    let read_only = (kept.iter()).chain((!project_writable).then_some(&real_root));
    let pins: std::collections::BTreeSet<PathBuf> = read_only
        .flat_map(|target| {
            let holding = (mounts.iter())
                .filter(|(path, _)| target.starts_with(path) && path != target)
                .max_by_key(|(path, _)| path.components().count());
            match holding {
                Some((path, true)) => pinned(path, std::slice::from_ref(target)),
                _ => Default::default(),
            }
        })
        .collect();
    mounts.extend(pins.into_iter().map(|directory| (directory, true)));
    // The shallower first, so that the project read-only in a granted directory stays so, and a
    // granted directory in a read-only project is writable. Before what is hidden, which a
    // mount of a directory above it would uncover.
    mounts.sort_by_key(|(path, _)| path.components().count());
    for (path, writable) in &mounts {
        process.arg(if *writable { "--bind" } else { "--ro-bind" });
        process.arg(path).arg(path);
    }
    let in_writable = |path: &Path| {
        (mounts.iter())
            .filter(|(mount, _)| path.starts_with(mount))
            .max_by_key(|(mount, _)| mount.components().count())
            .is_some_and(|(_, writable)| *writable)
    };
    // The private `/tmp` shows no server's sockets, so tmux starts one of its own there, ended with
    // the command; a cover over them would only stop it. Where a bound path holds them (a
    // project at `/tmp` or `/`), a fresh directory over the cover is tmux's base instead: tmux
    // refuses bubblewrap's mount point itself as its socket directory, open to others.
    let sockets = Path::new("/tmp").join(format!("tmux-{}", rustix::process::getuid().as_raw()));
    let uncovered;
    let bound = mounts.iter().any(|(path, _)| sockets.starts_with(path));
    let over_cover = bound && hidden.mounted().1.any(|directory| *directory == sockets);
    let hidden = match bound {
        true => hidden,
        false => {
            process.env("TMUX_TMPDIR", "/tmp");
            let mut fewer = hidden.clone();
            fewer.directories.retain(|directory| *directory != sockets);
            uncovered = fewer;
            &uncovered
        }
    };
    hide(&mut process, hidden, &in_writable);
    if over_cover {
        process
            .arg("--tmpfs")
            .arg(&sockets)
            .env("TMUX_TMPDIR", &sockets);
    }
    // After what is hidden, as `hiding` mounts WSLg's distro directory.
    if Path::new(WSLG).is_dir() && !hidden.covered(Path::new(WSLG), false) {
        process.args(["--tmpfs", WSLG]);
    }
    for kept in &kept {
        process.arg("--ro-bind").arg(kept).arg(kept);
    }
    // Servers that commands with the stores hidden started run what a client asks writable and
    // on the network.
    if let Some(own) = &hidden.tmux {
        process.arg("--tmpfs").arg(own).arg("--remount-ro").arg(own);
    }
    process.arg("--chdir").arg(root).arg("--");
    Ok(process)
}

/// `confined` on macOS: Seatbelt's closed profile, with the temporary directories writable
/// (`seatbelt::temporary`), the project too in `workspace-write` but what it protects, also
/// where it does not exist yet.
#[cfg(unix)]
fn closed(
    root: &Path,
    hidden: &Hidden,
    writable: bool,
    network: bool,
    granted: &[PathBuf],
    kept: &[PathBuf],
) -> Command {
    let real_root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_owned());
    let mut closed = seatbelt::Closed {
        writable: seatbelt::temporary(),
        protected: Vec::new(),
        anchored: Vec::new(),
        network,
        hidden: Default::default(),
    };
    let roots: Vec<&PathBuf> = (writable.then_some(&real_root))
        .into_iter()
        .chain(granted)
        .collect();
    // Also where it does not exist yet, but where granted by name; a `.git` directory by what
    // `kept` holds of it.
    let named = (roots.iter()).flat_map(|root| PROTECTED.iter().map(|name| root.join(name)));
    let named = named.filter(|path| !granted.contains(path) && !in_part(path));
    closed.protected = named.chain(kept.iter().cloned()).collect();
    closed.protected.sort();
    closed.protected.dedup();
    for root in &roots {
        closed.anchored.extend(pinned(root, &closed.protected));
    }
    closed.writable.extend(roots.into_iter().cloned());
    if !writable && !granted.contains(&real_root) {
        // A project under a temporary directory or a granted one stays read-only, as bubblewrap
        // mounts it.
        closed.protected.push(real_root.clone());
    }
    // Renaming the project or a directory above it would move what it protects out of its path.
    let above = (std::iter::once(&real_root).chain(granted))
        .flat_map(|path| path.ancestors())
        .filter(|directory| directory.parent().is_some());
    closed.anchored.extend(above.map(Path::to_owned));
    closed.anchored.sort();
    closed.anchored.dedup();
    let (files, directories) = hidden.mounted();
    // Servers that commands with the stores hidden started run what a client asks writable and
    // on the network.
    let writable = |path: &PathBuf| closed.writable.iter().any(|root| path.starts_with(root));
    let reopened = (hidden.allowed.iter())
        .filter(|path| Some(*path) != hidden.tmux.as_ref())
        .map(|path| (path, writable(path)))
        .collect();
    closed.hidden = seatbelt::Hiding {
        files: files.collect(),
        directories: directories.chain(&hidden.tmux).collect(),
        reopened,
    };
    let mut process = seatbelt::closed(root, closed);
    hide_variables(&mut process, hidden);
    process
}

/// Leaves out the environment variables that hold credentials, unless `hidden` shows the
/// stores, and those that lead tmux to the server the agent runs in.
#[cfg(unix)]
fn hide_variables(process: &mut Command, hidden: &Hidden) {
    for (name, _) in std::env::vars_os() {
        if !hidden.stores_shown && holds_credential(&name.to_string_lossy()) {
            process.env_remove(name);
        }
    }
    process.env_remove("TMUX").env_remove("TMUX_PANE");
}

/// Mounts an empty file over each hidden file and an empty directory over each hidden directory,
/// both read-only, and leaves out the environment variables that hold credentials and those
/// that lead tmux to the server the agent runs in.
///
/// What `allowRead` re-opens in a hidden directory is bound back into its empty one, writable
/// where `writable` says, before that is made read-only (bubblewrap makes the mount point), and
/// what is hidden inside it after: so the shallower first.
#[cfg(unix)]
fn hide(process: &mut Command, hidden: &Hidden, writable: &dyn Fn(&Path) -> bool) {
    enum Mount<'a> {
        File(&'a PathBuf),
        Directory(&'a PathBuf),
        Allowed(&'a PathBuf),
    }
    hide_variables(process, hidden);
    let (files, directories) = hidden.mounted();
    let mut mounts: Vec<Mount> = (files.map(Mount::File))
        .chain(directories.map(Mount::Directory))
        .chain(hidden.allowed.iter().map(Mount::Allowed))
        .collect();
    let path = |mount: &Mount<'_>| match *mount {
        Mount::File(path) | Mount::Directory(path) | Mount::Allowed(path) => path.clone(),
    };
    mounts.sort_by_key(|mount| path(mount).components().count());
    let empty = (mounts.iter().any(|mount| matches!(mount, Mount::File(_)))).then(empty_file);
    let mut reopened = Vec::new();
    for mount in &mounts {
        match *mount {
            Mount::File(file) => {
                process.arg("--ro-bind").args(&empty).arg(file);
            }
            Mount::Directory(directory) => {
                process.arg("--tmpfs").arg(directory);
                match (hidden.allowed.iter()).any(|allowed| allowed.starts_with(directory)) {
                    true => reopened.push(directory),
                    false => {
                        process.arg("--remount-ro").arg(directory);
                    }
                }
            }
            Mount::Allowed(allowed) => {
                process.arg(if writable(allowed) {
                    "--bind"
                } else {
                    "--ro-bind"
                });
                process.arg(allowed).arg(allowed);
            }
        }
    }
    for directory in reopened.into_iter().rev() {
        process.arg("--remount-ro").arg(directory);
    }
}

#[cfg(unix)]
fn holds_credential(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    CREDENTIAL_WORDS
        .iter()
        .any(|word| name.ends_with(word) || name.split('_').any(|part| part == *word))
}

/// An empty file for hidden files to show, in scramjet-rs's state directory; else `/dev/null`,
/// which reads as permission denied, so that a search reports an error for it.
#[cfg(unix)]
fn empty_file() -> PathBuf {
    super::session::state_directory()
        .and_then(|directory| empty_in(&directory))
        .unwrap_or_else(|_| PathBuf::from("/dev/null"))
}

/// `directory/empty`, made again when it is anything but an empty file of its own. Commands with
/// the stores hidden can write `directory`, so it is never written through: a link there to a
/// credential store would have it emptied.
#[cfg(unix)]
fn empty_in(directory: &Path) -> std::io::Result<PathBuf> {
    use std::{io::ErrorKind, os::unix::fs::MetadataExt};
    let path = directory.join("empty");
    match std::fs::symlink_metadata(&path) {
        Ok(m) if m.is_file() && m.len() == 0 && m.nlink() == 1 => return Ok(path),
        Ok(_) => std::fs::remove_file(&path)?,
        Err(error) if error.kind() == ErrorKind::NotFound => std::fs::create_dir_all(directory)?,
        Err(error) => return Err(error),
    }
    // Commands starting together may each make it.
    match std::fs::File::create_new(&path) {
        Err(error) if error.kind() != ErrorKind::AlreadyExists => Err(error),
        _ => Ok(path),
    }
}

/// Whether commands can run in the sandbox here; otherwise why not.
#[cfg(windows)]
pub(super) fn available() -> Result<(), String> {
    let output = low(Path::new("/"))?
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|error| format!("cannot start {PROGRAM}: {error}"))?;
    match output.stdout == crate::os::LOWERED.as_bytes() {
        true => Ok(()),
        false => Err(format!(
            "{PROGRAM} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )),
    }
}

/// Whether commands can run in the sandbox here; otherwise why not.
#[cfg(unix)]
pub(super) fn available() -> Result<(), String> {
    let output = command(
        Path::new("/"),
        "true",
        &Hidden::current(&[], &Default::default()),
        false,
    )?
    .stdin(Stdio::null())
    .output();
    let program = match cfg!(target_os = "macos") {
        true => PROGRAM.to_owned(),
        false => crate::os::tilde(&launcher()),
    };
    let output = output.map_err(|error| format!("cannot start {program}: {error}"))?;
    match output.status.success() {
        true => Ok(()),
        false => Err(format!(
            "{program} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::super::tools::run_sandboxed;
    use std::{
        sync::atomic::{AtomicBool, Ordering},
        time::{Duration, Instant},
    };

    #[test]
    fn a_linked_worktrees_git_directories_are_found_from_below_and_left_where_granted() {
        let base = std::env::temp_dir().join(format!("scramjet-linked-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(base.clone());
        let (main, linked) = (base.join("main"), base.join("linked"));
        std::fs::create_dir_all(&main).unwrap();
        let git = |arguments: &[&str]| {
            let status = std::process::Command::new("git")
                .arg("-C")
                .arg(&main)
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(arguments)
                .status()
                .unwrap();
            assert!(status.success());
        };
        git(&["init", "-q"]);
        git(&["commit", "-q", "--allow-empty", "-m", "a"]);
        git(&["worktree", "add", "-q", &linked.to_string_lossy()]);
        std::fs::create_dir(linked.join("src")).unwrap();
        let common = std::fs::canonicalize(main.join(".git")).unwrap();
        let below = std::fs::canonicalize(linked.join("src")).unwrap();
        let found = super::linked_git(&below, &[]);
        assert!(found.contains(&common), "{found:?}");
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(
            super::linked_git(&below, std::slice::from_ref(&common)),
            Vec::<std::path::PathBuf>::new()
        );
        assert_eq!(
            super::linked_git(&std::fs::canonicalize(&main).unwrap(), &[]),
            Vec::<std::path::PathBuf>::new()
        );
    }

    #[test]
    fn subagents_write_in_their_directories_only_where_the_main_sandbox_does_too() {
        use super::{Sandbox, SandboxMode, Subagents};
        let base = std::env::temp_dir().join(format!("scramjet-writers-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(base.clone());
        let (project, scratch) = (base.join("project"), base.join("scratch"));
        for directory in [&project, &scratch] {
            std::fs::create_dir_all(directory).unwrap();
        }
        let real = |path: &std::path::Path| std::fs::canonicalize(path).unwrap();
        let subagents = Subagents {
            writable: vec![scratch.clone(), "/proc".into(), base.join("gone")],
            ..Default::default()
        };
        let (writer, said) = subagents.writer(&project, &project, None, false);
        let writer = writer.unwrap();
        assert_eq!(writer.mode, SandboxMode::ReadOnly);
        assert_eq!(writer.writable_roots(&project), [real(&scratch)]);
        assert_eq!(said.len(), 2, "{said:?}");
        let proc = match cfg!(target_os = "linux") {
            true => "/proc: the sandbox keeps /proc its own",
            false => "/proc: No such file or directory",
        };
        assert!(said[0].starts_with(proc), "{said:?}");
        let main = Sandbox {
            mode: SandboxMode::WorkspaceWrite,
            network: false,
            writable: Vec::new(),
        };
        let (writer, said) = subagents.writer(&project, &project, Some(&main), false);
        assert!(
            writer
                .unwrap_err()
                .starts_with("the main agent's sandbox leaves")
        );
        assert!(
            said[0].ends_with("as the main agent's sandbox leaves it, or some of it, read-only"),
            "{said:?}"
        );
        let both = Subagents {
            mode: SandboxMode::WorkspaceWrite,
            ..subagents
        };
        let writer = both
            .writer(&project, &project, Some(&main), false)
            .0
            .unwrap();
        let read_only = Sandbox {
            mode: SandboxMode::ReadOnly,
            ..main
        };
        assert!(
            both.writer(&project, &project, Some(&read_only), false)
                .0
                .is_err()
        );
        let own = both
            .writer(&project, &project, Some(&read_only), true)
            .0
            .unwrap();
        assert_eq!(own.writable_roots(&project), [real(&project)]);
        assert_eq!(writer.writable_roots(&project), [real(&project)]);
        let (none, _) = Subagents::default().writer(&project, &project, None, true);
        assert!(none.unwrap_err().ends_with("(sandbox.subagents.mode)"));
        // Above the project, in a directory the main agent may write: the project's `.git`,
        // which the main agent keeps read-only, is not the child's to write.
        std::fs::create_dir(project.join(".git")).unwrap();
        let granted = Sandbox {
            mode: SandboxMode::WorkspaceWrite,
            network: false,
            writable: vec![real(&base)],
        };
        assert!(granted.check_write(&project, &base).is_ok());
        let workspace = Subagents {
            mode: SandboxMode::WorkspaceWrite,
            ..Default::default()
        };
        let (above, _) = workspace.writer(&project, &base, Some(&granted), false);
        assert!(above.unwrap_err().contains("or some of it, read-only"));
        let (sibling, _) = workspace.writer(&project, &scratch, Some(&granted), false);
        assert_eq!(sibling.unwrap().mode, SandboxMode::WorkspaceWrite);
        let read_only_project = Sandbox {
            mode: SandboxMode::ReadOnly,
            ..granted
        };
        let (above, _) = workspace.writer(&project, &base, Some(&read_only_project), false);
        assert!(above.is_err());
    }

    #[test]
    fn sandboxed_commands_read_but_cannot_write_or_connect() {
        super::available().expect("bubblewrap works here");
        let root = std::env::temp_dir().join(format!("scramjet-sandbox-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(root.clone());
        std::fs::write(root.join("kept.txt"), "original\n").unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let cancel = AtomicBool::new(false);
        let script = format!(
            "pwd; cat kept.txt; echo changed > kept.txt; truncate -s0 kept.txt; touch new.txt; \
touch ~/.scramjet-sandbox-probe; echo private > /tmp/x && cat /tmp/x; \
(exec 3<>/dev/tcp/127.0.0.1/{port}) 2>/dev/null && echo connected || echo no network; true"
        );
        let ran = run_sandboxed(
            &root,
            &script,
            &super::Hidden::current(&[], &Default::default()),
            false,
            None,
            &cancel,
            &mut |_| {},
        )
        .unwrap();
        let output = ran.tool_output();
        assert!(!output.failed, "{}", output.text);
        let lines: Vec<&str> = output.text.lines().collect();
        // macOS's temporary directory is under /var, a link to /private/var.
        let real = std::fs::canonicalize(&root).unwrap();
        assert_eq!(lines[0], real.display().to_string());
        assert_eq!(lines[1], "original");
        assert!(
            output.text.contains(crate::agent::tests::REFUSED_WRITE),
            "{}",
            output.text
        );
        assert!(
            output.text.contains("private\nno network"),
            "{}",
            output.text
        );
        assert_eq!(
            std::fs::read_to_string(root.join("kept.txt")).unwrap(),
            "original\n"
        );
        assert!(!root.join("new.txt").exists());
        let home = std::env::home_dir().unwrap();
        assert!(!home.join(".scramjet-sandbox-probe").exists());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn an_agents_commands_keep_their_tmp_apart_from_the_users_and_other_agents() {
        super::available().expect("bubblewrap works here");
        let root = std::env::temp_dir().join(format!("scramjet-scratch-{}", std::process::id()));
        let _root = crate::agent::tests::ScratchDir::new(root.clone());
        let users = std::env::temp_dir().join(format!("scramjet-users-{}", std::process::id()));
        std::fs::write(&users, "yours\n").unwrap();
        let cancel = AtomicBool::new(false);
        let run = |scratch: &std::sync::Arc<super::Scratch>, script: &str| {
            let hidden = super::Hidden::current(&[], &Default::default()).scratch(scratch);
            let ran = run_sandboxed(&root, script, &hidden, false, None, &cancel, &mut |_| {});
            ran.unwrap().tool_output().text
        };
        let agent = std::sync::Arc::new(super::Scratch::default());
        let other = std::sync::Arc::new(super::Scratch::default());
        let shown = format!("cat {} 2>&1 || echo unseen", users.display());
        assert!(run(&agent, &shown).contains("unseen"));
        run(&agent, "echo kept > /tmp/x.py");
        assert_eq!(run(&agent, "cat /tmp/x.py").trim(), "kept");
        assert!(run(&other, "cat /tmp/x.py 2>&1 || echo unseen").contains("unseen"));
        let directory = agent.path().unwrap().to_owned();
        assert!(directory.join("x.py").is_file());
        drop(agent);
        assert!(!directory.exists());
        std::fs::remove_file(&users).unwrap();
    }

    #[test]
    fn protected_names_reached_in_other_case_are_found_on_a_drive_that_ignores_case() {
        use super::{Sandbox, SandboxMode};
        let sandbox = Sandbox {
            mode: SandboxMode::WorkspaceWrite,
            network: false,
            writable: Vec::new(),
        };
        let linux = std::env::temp_dir().join(format!("scramjet-case-{}", std::process::id()));
        let _linux = crate::agent::tests::ScratchDir::new(linux.clone());
        std::fs::create_dir_all(linux.join(".scramjet")).unwrap();
        assert_eq!(
            sandbox.other_spellings(&linux),
            Vec::<std::path::PathBuf>::new()
        );
        assert_eq!(sandbox.spelling_warning(&linux), None);
        // WSL's Windows drive, which ignores case; skipped where there is none.
        let windows = std::path::Path::new("/mnt/c/Users/Public");
        if !cfg!(target_os = "linux") || !windows.is_dir() {
            return;
        }
        let root = windows.join(format!("scramjet-case-{}", std::process::id()));
        let _windows = crate::agent::tests::ScratchDir::new(root.clone());
        for directory in [".scramjet/commands", ".git", "src"] {
            std::fs::create_dir_all(root.join(directory)).unwrap();
        }
        let real = std::fs::canonicalize(&root).unwrap();
        assert_eq!(
            sandbox.other_spellings(&root),
            [real.join(".git"), real.join(".scramjet")]
        );
        let warning = sandbox.spelling_warning(&root).unwrap();
        assert!(
            warning.starts_with("Sandbox: this drive ignores case, so commands can change .git and .scramjet, read-only only as spelled, through other spellings (.GIT,"),
            "{warning}"
        );
        // What it says holds: in the sandbox, the other spelling writes the protected directory.
        let hidden = super::Hidden::current(&[], &Default::default());
        let output = super::sandboxed(&root, "touch .SCRAMJET/commands/x.md", &hidden, &sandbox)
            .unwrap()
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert!(root.join(".scramjet/commands/x.md").exists());
    }

    #[test]
    fn the_main_agents_sandbox_writes_only_the_project_but_what_git_runs() {
        use super::{Sandbox, SandboxMode};
        let home = std::env::temp_dir().join(format!("scramjet-workspace-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
        let root = home.join("project");
        for directory in [".git/hooks", ".scramjet", ".claude/commands", "src"] {
            std::fs::create_dir_all(root.join(directory)).unwrap();
        }
        std::fs::write(root.join(".git/config"), "[core]\n").unwrap();
        std::fs::write(home.join(".netrc"), "SECRET-netrc\n").unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let windows = std::path::Path::new("/mnt/c/Users/Public");
        let probe = windows.join(format!("scramjet-sandbox-{}", std::process::id()));
        let script = format!(
            "echo made > src/made.txt && echo wrote; echo staged > .git/index; \
mv .git moved; echo '[alias]' >> .git/config; rm .git/config; mv .git/hooks .git/h2; \
touch .git/hooks/pre-commit .scramjet/autonomy.yaml .claude/commands/x.md ../outside {probe}; \
cat ../.netrc; echo private > /tmp/x && cat /tmp/x; \
(exec 3<>/dev/tcp/127.0.0.1/{port}) 2>/dev/null && echo connected || echo no network; \
echo $(ls /run/WSL 2>/dev/null | wc -l); cmd.exe /c echo windows 2>/dev/null; true",
            probe = probe.display()
        );
        let hidden = super::Hidden::under(&home, Vec::new());
        for (mode, network, wrote, net) in [
            (SandboxMode::WorkspaceWrite, true, "wrote\n", "connected"),
            (SandboxMode::ReadOnly, false, "", "no network"),
        ] {
            let sandbox = Sandbox {
                mode,
                network,
                writable: Vec::new(),
            };
            let output = super::sandboxed(&root, &script, &hidden, &sandbox)
                .unwrap()
                .output()
                .unwrap();
            let _ = std::fs::remove_file(&probe);
            let errors = String::from_utf8_lossy(&output.stderr);
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                format!("{wrote}private\n{net}\n0\n"),
                "{mode:?}: {errors}"
            );
            assert!(!errors.contains("SECRET"), "{errors}");
            assert_eq!(
                std::fs::read_to_string(root.join(".git/config")).unwrap(),
                "[core]\n"
            );
            // The rest of the Git directory is the project's, for commands to commit.
            let staged = std::fs::remove_file(root.join(".git/index")).is_ok();
            assert_eq!(staged, mode == SandboxMode::WorkspaceWrite);
            // macOS's temporary directory, which holds this project, stays writable, as Codex's.
            let outside = cfg!(not(target_os = "macos")).then_some("../outside");
            for left in [
                ".git/hooks/pre-commit",
                ".git/h2",
                "moved",
                ".scramjet/autonomy.yaml",
            ]
            .into_iter()
            .chain(outside)
            {
                assert!(!root.join(left).exists(), "{mode:?}: {left}");
            }
        }
        assert!(root.join("src/made.txt").exists());
        assert!(root.join(".claude/commands/x.md").exists());
    }

    #[test]
    fn bash_in_the_sandbox_writes_the_granted_directories() {
        use super::{Sandbox, SandboxMode};
        if super::available().is_err() {
            return;
        }
        let home = std::env::temp_dir().join(format!("scramjet-grants-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
        let root = home.join("project");
        // A repository in `build`, whose `.git` stays read-only in it, must not make the project
        // writable when `..` is granted too.
        for directory in ["project/build/.git", "other/.git", "other/src"] {
            std::fs::create_dir_all(home.join(directory)).unwrap();
        }
        let files = [
            "a",
            "build/a",
            "../other/src/a",
            "../other/.git/config",
            "../a",
        ];
        let script = format!(
            "for f in {}; do echo x > $f; done 2>/dev/null; true",
            files.join(" ")
        );
        let hidden = super::Hidden::under(&home, Vec::new());
        // Which files the command wrote, as seen outside the sandbox.
        let run = |sandbox: &Sandbox| {
            super::sandboxed(&root, &script, &hidden, sandbox)
                .unwrap()
                .output()
                .unwrap();
            let written = files.into_iter().filter(|file| root.join(file).exists());
            let written: Vec<_> = written.collect();
            for file in &written {
                std::fs::remove_file(root.join(file)).unwrap();
            }
            written
        };
        let mut sandbox = Sandbox {
            mode: SandboxMode::WorkspaceWrite,
            network: false,
            writable: Vec::new(),
        };
        sandbox.grant(&root, "../other").unwrap();
        // macOS's temporary directory, which holds `..`, stays writable, as Codex's.
        let parent = cfg!(target_os = "macos").then_some("../a");
        let expected: Vec<_> = ["a", "build/a", "../other/src/a"]
            .into_iter()
            .chain(parent)
            .collect();
        assert_eq!(run(&sandbox), expected);
        // Read-only: the project too inside a granted directory, but what is granted in it. A
        // repository nested in a granted directory is not its own, so it stays writable.
        let mut sandbox = Sandbox {
            mode: SandboxMode::ReadOnly,
            ..sandbox
        };
        sandbox.writable.clear();
        sandbox.grant(&root, "build").unwrap();
        sandbox.grant(&root, "..").unwrap();
        let written = ["build/a", "../other/src/a", "../other/.git/config", "../a"];
        assert_eq!(run(&sandbox), written);
    }

    #[test]
    fn a_read_only_project_in_a_granted_directory_cannot_be_moved_out_of_its_mount() {
        use super::{Sandbox, SandboxMode};
        if super::available().is_err() {
            return;
        }
        let home = std::env::temp_dir().join(format!("scramjet-pinned-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
        let root = home.join("repos/project");
        std::fs::create_dir_all(&root).unwrap();
        let hidden = super::Hidden::under(&home, Vec::new());
        let mut sandbox = Sandbox {
            mode: SandboxMode::ReadOnly,
            network: false,
            writable: Vec::new(),
        };
        sandbox.grant(&root, "../..").unwrap();
        let script = "mv ../../repos ../../moved 2>/dev/null; echo x > ../../moved/project/a; true";
        super::sandboxed(&root, script, &hidden, &sandbox)
            .unwrap()
            .output()
            .unwrap();
        assert!(root.is_dir());
        assert!(!home.join("moved").exists());
    }

    #[test]
    fn the_main_agents_sandbox_refuses_writes_it_does_not_allow() {
        use super::{Sandbox, SandboxMode};
        let home = std::env::temp_dir().join(format!("scramjet-writes-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
        let root = home.join("project");
        std::fs::create_dir_all(root.join(".git/hooks")).unwrap();
        std::fs::write(root.join(".git/config"), "").unwrap();
        std::fs::create_dir_all(home.join("elsewhere")).unwrap();
        std::os::unix::fs::symlink(home.join("elsewhere"), root.join("out")).unwrap();
        std::os::unix::fs::symlink(root.join(".git/hooks/pre-commit"), root.join("hook")).unwrap();
        std::os::unix::fs::symlink(home.join("elsewhere/new"), root.join("away")).unwrap();
        std::os::unix::fs::symlink(root.join("loop"), root.join("loop")).unwrap();
        let write = Sandbox {
            mode: SandboxMode::WorkspaceWrite,
            network: true,
            writable: Vec::new(),
        };
        let read = Sandbox {
            mode: SandboxMode::ReadOnly,
            ..write.clone()
        };
        assert!(write.check_write(&root, &root.join("src/new/a.rs")).is_ok());
        let refused = |sandbox: &Sandbox, path: &str| {
            sandbox
                .check_write(&root, &root.join(path))
                .expect_err(path)
        };
        assert!(refused(&read, "a.rs").ends_with("the sandbox is read-only (--sandbox read-only)"));
        for path in ["../a.rs", "out/a.rs", "out/new/a.rs"] {
            assert!(
                refused(&write, path).contains("outside the project"),
                "{path}"
            );
        }
        for path in [".git/config", ".git/hooks/pre-commit"] {
            assert!(refused(&write, path).contains("kept read-only"), "{path}");
        }
        for path in [".scramjet/agents/a.md", ".agents"] {
            assert!(refused(&write, path).contains("kept read-only"), "{path}");
        }
        for path in [".Git/config", ".SCRAMJET/agents/a.md", ".Agents"] {
            assert!(refused(&write, path).contains("kept read-only"), "{path}");
        }
        for path in [
            ".git/info/exclude",
            ".git/config.lock",
            ".claude/commands/x.md",
            "src/.agents",
        ] {
            assert!(write.check_write(&root, &root.join(path)).is_ok(), "{path}");
        }
        for path in ["hook", "away", "away/a.rs", "loop"] {
            assert!(refused(&write, path).contains("points nowhere"), "{path}");
        }
    }

    #[test]
    fn a_git_directory_is_writable_but_its_hooks_and_configuration() {
        use super::{Sandbox, SandboxMode};
        let home = std::env::temp_dir().join(format!("scramjet-gitdir-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
        let root = home.join("project");
        std::fs::create_dir_all(&root).unwrap();
        let git = |args: &[&str]| {
            let mut git = std::process::Command::new("git");
            let output = git.args(args).current_dir(&root).output().unwrap();
            assert!(output.status.success(), "{args:?}: {output:?}");
            String::from_utf8_lossy(&output.stdout).trim().to_owned()
        };
        git(&["init", "-q"]);
        let root = std::fs::canonicalize(&root).unwrap();
        let mut sandbox = Sandbox {
            mode: SandboxMode::WorkspaceWrite,
            network: false,
            writable: Vec::new(),
        };
        let (config, hooks) = (root.join(".git/config"), root.join(".git/hooks"));
        assert_eq!(
            sandbox.protected_paths(&root),
            [config.clone(), hooks.clone()]
        );
        if super::available().is_ok() {
            let before = std::fs::read_to_string(&config).unwrap();
            let script = "echo one > a && git add a && \
git -c user.name=t -c user.email=t@example.com -c commit.gpgsign=false commit -qm one && \
git checkout -qb next && echo committed; git config core.fsmonitor /tmp/run; \
echo exit > .git/hooks/pre-commit; mv .git/hooks .git/h2; mv .git moved; true";
            let hidden = super::Hidden::under(&home, Vec::new());
            let output = super::sandboxed(&root, script, &hidden, &sandbox)
                .unwrap()
                .output()
                .unwrap();
            let errors = String::from_utf8_lossy(&output.stderr);
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                "committed\n",
                "{errors}"
            );
            assert_eq!(git(&["log", "--format=%s"]), "one");
            assert_eq!(git(&["rev-parse", "--abbrev-ref", "HEAD"]), "next");
            assert_eq!(std::fs::read_to_string(&config).unwrap(), before);
            for left in [".git/hooks/pre-commit", ".git/h2", "moved"] {
                assert!(!root.join(left).exists(), "{left}");
            }
        }
        // Granted by name, all of it is writable; a directory in it already is.
        let already = sandbox.grant(&root, ".git/info").unwrap_err();
        assert!(already.ends_with("already writable"), "{already}");
        assert_eq!(sandbox.grant(&root, ".git"), Ok(root.join(".git")));
        assert!(sandbox.protected_paths(&root).is_empty());
        assert!(sandbox.check_write(&root, &config).is_ok());
        assert_eq!(sandbox.revoke(&root, ".git"), Some(root.join(".git")));
        // Without its hooks, or with a symlink for them, no mount would hold the name.
        std::fs::rename(&hooks, root.join("hooks")).unwrap();
        assert_eq!(sandbox.protected_paths(&root), [root.join(".git")]);
        std::os::unix::fs::symlink(root.join("hooks"), &hooks).unwrap();
        assert_eq!(sandbox.protected_paths(&root), [root.join(".git")]);
        let refused = sandbox.check_write(&root, &root.join(".git/index"));
        assert!(refused.unwrap_err().contains("kept read-only"));
    }

    #[test]
    fn granted_directories_are_writable_but_their_own_protected_paths() {
        use super::{Sandbox, SandboxMode};
        let home = std::env::temp_dir().join(format!("scramjet-granted-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
        let root = home.join("project");
        for directory in ["project/.git", "project/build", "other/.git", "other/src"] {
            std::fs::create_dir_all(home.join(directory)).unwrap();
        }
        std::fs::write(home.join("file"), "").unwrap();
        let home = std::fs::canonicalize(home).unwrap();
        let mut sandbox = Sandbox {
            mode: SandboxMode::WorkspaceWrite,
            network: false,
            writable: Vec::new(),
        };
        let allowed = |sandbox: &Sandbox, path: &str| sandbox.check_write(&root, &home.join(path));
        assert!(allowed(&sandbox, "other/a.rs").is_err());
        assert_eq!(sandbox.grant(&root, "../other"), Ok(home.join("other")));
        assert!(
            sandbox
                .grant(&root, "../other/src")
                .unwrap_err()
                .ends_with("already writable")
        );
        assert!(
            sandbox
                .grant(&root, "../file")
                .unwrap_err()
                .ends_with("not a directory")
        );
        assert!(
            sandbox
                .grant(&root, "build")
                .unwrap_err()
                .ends_with("already writable")
        );
        assert_eq!(
            allowed(&sandbox, "other/src/a.rs").unwrap(),
            (home.join("other/src/a.rs"), home.join("other"))
        );
        assert!(allowed(&sandbox, "other/.git/config").is_err());
        let kept = sandbox.protected_paths(&root);
        assert_eq!(kept, [home.join("other/.git"), home.join("project/.git")]);
        // A protected directory granted by name is writable.
        assert_eq!(sandbox.grant(&root, ".git"), Ok(home.join("project/.git")));
        assert!(allowed(&sandbox, "project/.git/config").is_ok());
        assert_eq!(sandbox.protected_paths(&root), [home.join("other/.git")]);
        // In read-only, the project stays read-only inside a granted directory, and a directory
        // granted inside it is writable.
        let mut read = Sandbox {
            mode: SandboxMode::ReadOnly,
            network: false,
            writable: Vec::new(),
        };
        assert!(allowed(&read, "project/build/a").is_err());
        read.grant(&root, "build").unwrap();
        read.grant(&root, "..").unwrap();
        assert!(allowed(&read, "project/build/a").is_ok());
        assert!(
            allowed(&read, "project/a")
                .unwrap_err()
                .contains("read-only there")
        );
        assert!(allowed(&read, "other/a").is_ok());
        assert_eq!(read.revoke(&root, ".."), Some(home.clone()));
        assert!(allowed(&read, "other/a").is_err());
        // The project granted itself in read-only is writable, as bubblewrap mounts it.
        read.grant(&root, ".").unwrap();
        assert!(allowed(&read, "project/a").is_ok());
        assert_eq!(read.read_only_project(&root), None);
        // A grant inside what stays read-only would not take; the sandbox's own are refused.
        let mut write = Sandbox {
            mode: SandboxMode::WorkspaceWrite,
            network: false,
            writable: Vec::new(),
        };
        std::fs::create_dir_all(root.join(".git/hooks")).unwrap();
        let refused = write.grant(&root, ".git/hooks").unwrap_err();
        let kept = home.join("project/.git");
        assert!(refused.ends_with(&format!("grant {} itself", kept.display())));
        // The others are bubblewrap's own mounts, which macOS has not (`/run`) or links (`/tmp`).
        let linux = cfg!(target_os = "linux").then_some(["/run", "/tmp", "/proc/self"]);
        for own in std::iter::once("/").chain(linux.into_iter().flatten()) {
            assert!(
                write
                    .grant(&root, own)
                    .unwrap_err()
                    .contains("the sandbox keeps"),
                "{own}"
            );
        }
        assert_eq!(
            write.grant(&root, &home.display().to_string()),
            Ok(home.clone())
        );
    }

    #[test]
    fn the_main_agents_sandbox_protects_only_the_projects_own_repository() {
        use super::{Sandbox, SandboxMode};
        let home = std::env::temp_dir().join(format!("scramjet-nested-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
        let root = home.join("project");
        for directory in [
            "gitdirs/main/hooks",
            "gitdirs/main/worktrees/project",
            "vendor/lib/.git/hooks",
            "build/_deps/fetched/.git/hooks",
            "secrets/.git",
        ] {
            std::fs::create_dir_all(root.join(directory)).unwrap();
        }
        // The project is a worktree whose Git directory, and the common one, are in it.
        std::fs::write(
            root.join(".git"),
            "gitdir: gitdirs/main/worktrees/project\n",
        )
        .unwrap();
        std::fs::write(
            root.join("gitdirs/main/worktrees/project/commondir"),
            "../..\n",
        )
        .unwrap();
        std::fs::write(root.join("secrets/key"), "SECRET\n").unwrap();
        let script = "touch gitdirs/main/hooks/post-checkout gitdirs/main/worktrees/project/HEAD; \
echo 'gitdir: /tmp/evil' > .git; mv gitdirs g2; cat secrets/key; \
touch vendor/lib/.git/hooks/post-checkout && rm -rf build && mv vendor v2 && echo wrote";
        let hidden = super::Hidden::under(&home, vec![root.join("secrets")]);
        let sandbox = Sandbox {
            mode: SandboxMode::WorkspaceWrite,
            network: false,
            writable: Vec::new(),
        };
        let output = super::sandboxed(&root, script, &hidden, &sandbox)
            .unwrap()
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "wrote\n",
            "{errors}"
        );
        assert!(!errors.contains("SECRET"), "{errors}");
        assert_eq!(
            std::fs::read_to_string(root.join(".git")).unwrap(),
            "gitdir: gitdirs/main/worktrees/project\n"
        );
        for left in [
            "gitdirs/main/hooks/post-checkout",
            "gitdirs/main/worktrees/project/HEAD",
            "g2",
            "build",
        ] {
            assert!(!root.join(left).exists(), "{left}");
        }
        assert!(root.join("v2/lib/.git/hooks/post-checkout").exists());
        for path in [
            ".git",
            "gitdirs/main/config",
            "gitdirs/main/worktrees/project/HEAD",
        ] {
            let refused = sandbox
                .check_write(&root, &root.join(path))
                .expect_err(path);
            assert!(refused.contains("kept read-only"), "{path}: {refused}");
        }
        for path in ["v2/lib/.git/config", "new/.git/config", "gitdirs2/a"] {
            assert!(
                sandbox.check_write(&root, &root.join(path)).is_ok(),
                "{path}"
            );
        }
    }

    #[test]
    fn a_sandboxed_write_does_not_follow_a_symlink_swapped_in_after_the_check() {
        use super::{Sandbox, SandboxMode};
        let home = std::env::temp_dir().join(format!("scramjet-swap-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
        let root = home.join("project");
        std::fs::create_dir_all(root.join(".git/hooks")).unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(home.join("elsewhere")).unwrap();
        let write = Sandbox {
            mode: SandboxMode::WorkspaceWrite,
            network: true,
            writable: Vec::new(),
        };
        write
            .write(&root, &root.join("src/new/deeper/a.rs"), b"made")
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("src/new/deeper/a.rs")).unwrap(),
            "made"
        );

        let (real, real_root) = write.check_write(&root, &root.join("src/a.rs")).unwrap();
        std::fs::remove_dir_all(root.join("src")).unwrap();
        for target in [root.join(".git/hooks"), home.join("elsewhere")] {
            std::os::unix::fs::symlink(&target, root.join("src")).unwrap();
            let error = super::write_beneath(&real_root, &real, b"x").unwrap_err();
            assert!(error.contains("appeared on the way"), "{error}");
            assert!(!target.join("a.rs").exists());
            std::fs::remove_file(root.join("src")).unwrap();
        }

        std::fs::create_dir(root.join("src")).unwrap();
        std::os::unix::fs::symlink(home.join("elsewhere/a.rs"), root.join("src/a.rs")).unwrap();
        let error = super::write_beneath(&real_root, &real, b"x").unwrap_err();
        assert!(error.contains("appeared on the way"), "{error}");
        assert!(!home.join("elsewhere/a.rs").exists());
        std::fs::remove_file(root.join("src/a.rs")).unwrap();

        let fifo = std::process::Command::new("mkfifo")
            .arg(root.join("src/a.rs"))
            .status()
            .unwrap();
        assert!(fifo.success());
        assert!(super::write_beneath(&real_root, &real, b"x").is_err());
    }

    #[test]
    fn a_read_does_not_follow_a_symlink_swapped_in_after_the_check_into_a_store() {
        let home = std::env::temp_dir().join(format!("scramjet-read-swap-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
        let root = home.join("project");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(home.join(".ssh")).unwrap();
        std::fs::write(home.join(".netrc"), "SECRET-netrc\n").unwrap();
        std::fs::write(home.join(".ssh/id_ed25519"), "SECRET-key\n").unwrap();
        std::fs::write(root.join("a.txt"), "plain\n").unwrap();
        std::fs::create_dir(root.join("keys")).unwrap();
        std::fs::write(root.join("keys/id_ed25519"), "plain\n").unwrap();
        let hidden = super::Hidden::under(&home, Vec::new());
        let read = |path: &std::path::Path| {
            let mut text = String::new();
            let file = hidden.opened(path, std::fs::File::open(path))?;
            std::io::Read::read_to_string(&mut &file, &mut text).unwrap();
            Ok::<_, String>(text)
        };
        for path in [root.join("a.txt"), root.join("keys/id_ed25519")] {
            hidden.check(&path).unwrap();
            assert_eq!(read(&path).unwrap(), "plain\n");
        }

        std::fs::remove_file(root.join("a.txt")).unwrap();
        std::os::unix::fs::symlink(home.join(".netrc"), root.join("a.txt")).unwrap();
        std::fs::remove_dir_all(root.join("keys")).unwrap();
        std::os::unix::fs::symlink(home.join(".ssh"), root.join("keys")).unwrap();
        for path in [root.join("a.txt"), root.join("keys/id_ed25519")] {
            let error = read(&path).unwrap_err();
            assert!(error.contains("hidden, as it holds credentials"), "{error}");
        }
    }

    #[test]
    fn renaming_a_directory_above_a_store_does_not_let_a_file_in_it_through() {
        let home = std::env::temp_dir().join(format!("scramjet-rename-up-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
        let root = home.join("project");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(home.join(".config/gh")).unwrap();
        std::fs::write(home.join(".config/gh/hosts.yml"), "SECRET\n").unwrap();
        let hidden = super::Hidden::under(&home, Vec::new());
        std::os::unix::fs::symlink(home.join(".config/gh/hosts.yml"), root.join("a.txt")).unwrap();
        let done = std::sync::atomic::AtomicBool::new(false);
        let mut passed = 0;
        std::thread::scope(|scope| {
            // As a bash call with the stores hidden can: their mount points stay, but not the
            // directories above them.
            scope.spawn(|| {
                let (config, moved) = (home.join(".config"), home.join(".c"));
                while !done.load(std::sync::atomic::Ordering::Relaxed) {
                    std::fs::rename(&config, &moved).unwrap();
                    std::fs::rename(&moved, &config).unwrap();
                }
            });
            for _ in 0..20000 {
                let path = root.join("a.txt");
                passed += usize::from(hidden.opened(&path, std::fs::File::open(&path)).is_ok());
            }
            done.store(true, std::sync::atomic::Ordering::Relaxed);
        });
        assert_eq!(passed, 0);
    }

    #[test]
    fn credential_stores_are_hidden_and_left_unchanged() {
        let home = std::env::temp_dir().join(format!("scramjet-hidden-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
        std::fs::create_dir_all(home.join(".ssh")).unwrap();
        std::fs::create_dir_all(home.join("project")).unwrap();
        std::fs::write(home.join(".netrc"), "SECRET-netrc\n").unwrap();
        std::fs::write(home.join(".ssh/id_x"), "SECRET-key\n").unwrap();
        std::fs::write(home.join("project/a.txt"), "plain\n").unwrap();
        std::os::unix::fs::symlink(home.join(".netrc"), home.join("project/link")).unwrap();
        let script = "cat ../.netrc link a.txt; ls -A ../.ssh; cat ../.ssh/id_x; grep -r SECRET ..; \
echo x > ../.netrc; touch ../.ssh/new; echo done";
        let output = super::command(
            &home.join("project"),
            script,
            &super::Hidden::under(&home, Vec::new()),
            false,
        )
        .unwrap()
        .output()
        .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(String::from_utf8_lossy(&output.stdout), "plain\ndone\n");
        assert!(!errors.contains("SECRET"), "{errors}");
        let unseen = format!("../.ssh/id_x: {}", crate::agent::tests::HIDDEN_READ);
        assert!(errors.contains(&unseen), "{errors}");
        assert_eq!(crate::agent::tests::refused_writes(&errors), 2, "{errors}");
        assert_eq!(
            std::fs::read_to_string(home.join(".netrc")).unwrap(),
            "SECRET-netrc\n"
        );
        assert_eq!(std::fs::read_dir(home.join(".ssh")).unwrap().count(), 1);
    }

    #[test]
    fn named_stores_are_hidden_also_around_and_inside_others() {
        let home = std::env::temp_dir().join(format!("scramjet-named-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
        for directory in [".config/gh", ".config/fake", ".ssh", "project"] {
            std::fs::create_dir_all(home.join(directory)).unwrap();
        }
        for (file, text) in [
            (".config/gh/hosts.yml", "SECRET-gh\n"),
            (".config/fake/token", "SECRET-fake\n"),
            (".ssh/named", "SECRET-inside\n"),
            ("token.txt", "SECRET-file\n"),
            ("project/a.txt", "plain\n"),
        ] {
            std::fs::write(home.join(file), text).unwrap();
        }
        let named = [".config", ".ssh/named", "token.txt", "absent"].map(|name| home.join(name));
        let hidden = super::Hidden::under(&home, named.to_vec());
        let (files, directories) = hidden.mounted();
        let real = |name: &str| std::fs::canonicalize(home.join(name)).unwrap();
        assert_eq!(files.collect::<Vec<_>>(), [&real("token.txt")]);
        let directories: Vec<_> = directories.collect();
        assert_eq!(directories, [&real(".config"), &real(".ssh")]);
        let script = "cat a.txt; ls -A ../.config; cat ../token.txt ../.ssh/named; grep -r SECRET ..; echo done";
        let root = home.join("project");
        for mut process in [
            super::command(&root, script, &hidden, false).unwrap(),
            super::hiding(&root, script, &hidden).unwrap(),
        ] {
            let output = process.output().unwrap();
            let errors = String::from_utf8_lossy(&output.stderr);
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                "plain\ndone\n",
                "{errors}"
            );
            assert!(!errors.contains("SECRET"), "{errors}");
        }
        for path in [".config/fake/token", ".ssh/named", "token.txt"] {
            let refused = hidden.check(&home.join(path)).unwrap_err();
            assert!(
                refused.ends_with("hidden, as it holds credentials"),
                "{refused}"
            );
        }
        assert!(hidden.check(&root.join("a.txt")).is_ok());
    }

    #[test]
    fn paths_denied_are_hidden_as_stores_but_said_to_be_the_users_choice() {
        let home = std::env::temp_dir().join(format!("scramjet-denied-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
        for directory in ["notes/.ssh", "project"] {
            std::fs::create_dir_all(home.join(directory)).unwrap();
        }
        for (file, text) in [
            ("notes/plan.md", "PRIVATE-plan\n"),
            ("diary.txt", "PRIVATE-diary\n"),
            ("project/a.txt", "plain\n"),
        ] {
            std::fs::write(home.join(file), text).unwrap();
        }
        let mut hidden = super::Hidden::under(&home, vec![home.join("notes/.ssh")]);
        let denied = ["notes", "diary.txt", "absent"].map(|name| home.join(name));
        hidden.deny(&denied);
        let script = "cat a.txt; ls -A ../notes; cat ../diary.txt; grep -r PRIVATE ..; echo done";
        let root = home.join("project");
        for mut process in [
            super::command(&root, script, &hidden, false).unwrap(),
            super::hiding(&root, script, &hidden).unwrap(),
        ] {
            let output = process.output().unwrap();
            let errors = String::from_utf8_lossy(&output.stderr);
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                "plain\ndone\n",
                "{errors}"
            );
            assert!(!errors.contains("PRIVATE"), "{errors}");
        }
        for path in ["notes/plan.md", "diary.txt"] {
            let refused = hidden.check(&home.join(path)).unwrap_err();
            assert!(
                refused.ends_with("(sandbox.filesystem.denyRead)"),
                "{refused}"
            );
        }
        let store = hidden.check(&home.join("notes/.ssh")).unwrap_err();
        assert!(
            store.ends_with("hidden, as it holds credentials"),
            "{store}"
        );
        assert!(hidden.check(&root.join("a.txt")).is_ok());
    }

    #[test]
    fn paths_allowed_are_read_again_in_a_denied_directory_but_never_a_store() {
        let home = std::env::temp_dir().join(format!("scramjet-allowed-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
        for directory in ["notes/shared/.ssh", "notes/shared/deeper", "project"] {
            std::fs::create_dir_all(home.join(directory)).unwrap();
        }
        for (file, text) in [
            ("notes/plan.md", "PRIVATE-plan\n"),
            ("notes/shared/ok.md", "shared\n"),
            ("notes/shared/.ssh/key", "PRIVATE-key\n"),
            ("notes/shared/deeper/no.md", "PRIVATE-deeper\n"),
            ("project/a.txt", "plain\n"),
        ] {
            std::fs::write(home.join(file), text).unwrap();
        }
        let reads = super::Reads {
            deny: ["notes", "notes/shared/deeper"]
                .map(|name| home.join(name))
                .into(),
            allow: ["notes/shared", "notes/shared/.ssh", "project", "absent"]
                .map(|name| home.join(name))
                .into(),
            reach: super::Reach::Everything,
        };
        let mut hidden = super::Hidden::under(&home, vec![home.join("notes/shared/.ssh")]);
        hidden.deny(&reads.deny);
        hidden.allow(&reads.allow);
        let real = |name: &str| std::fs::canonicalize(home.join(name)).unwrap();
        assert_eq!(hidden.allowed, [real("notes/shared")]);
        let script = "cat a.txt ../notes/shared/ok.md; ls -A ../notes ../notes/shared/.ssh \
            ../notes/shared/deeper; grep -r PRIVATE ..; echo w > ../notes/shared/w && echo wrote; \
            echo done";
        let root = home.join("project");
        // macOS's read-only sandbox keeps the temporary directory, holding this home, writable.
        let confined = if cfg!(target_os = "macos") {
            "wrote\n"
        } else {
            ""
        };
        for (mut process, wrote) in [
            (
                super::command(&root, script, &hidden, false).unwrap(),
                confined,
            ),
            (super::hiding(&root, script, &hidden).unwrap(), "wrote\n"),
        ] {
            let output = process.output().unwrap();
            let errors = String::from_utf8_lossy(&output.stderr);
            // Seatbelt refuses to list a hidden directory at all.
            let listed = match cfg!(target_os = "macos") {
                true => "",
                false => "../notes:\nshared\n\n../notes/shared/.ssh:\n\n../notes/shared/deeper:\n",
            };
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                format!("plain\nshared\n{listed}{wrote}done\n"),
                "{errors}"
            );
            assert!(!errors.contains("PRIVATE"), "{errors}");
        }
        let shared = home.join("notes/shared/ok.md");
        assert!(hidden.check(&shared).is_ok());
        assert!(hidden.opened(&shared, std::fs::File::open(&shared)).is_ok());
        assert!(hidden.check(&home.join("notes/shared/w")).is_ok());
        for (path, why) in [
            ("notes/plan.md", "(sandbox.filesystem.denyRead)"),
            ("notes/shared/deeper/no.md", "(sandbox.filesystem.denyRead)"),
            ("notes/shared/.ssh/key", "hidden, as it holds credentials"),
        ] {
            let path = home.join(path);
            let refused = hidden.check(&path).unwrap_err();
            assert!(refused.ends_with(why), "{refused}");
            let opened = hidden.opened(&path, std::fs::File::open(&path));
            assert!(opened.unwrap_err().ends_with(why));
        }
    }

    #[test]
    fn the_project_and_writable_roots_in_a_denied_directory_stay_readable() {
        let home = std::env::temp_dir().join(format!("scramjet-opened-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
        for directory in ["work/project/.git", "work/project/private", "work/scratch"] {
            std::fs::create_dir_all(home.join(directory)).unwrap();
        }
        for (file, text) in [
            ("work/other.md", "PRIVATE-other\n"),
            ("work/project/a.txt", "plain\n"),
            ("work/project/private/no.md", "PRIVATE-deeper\n"),
            ("work/scratch/s.txt", "scratch\n"),
        ] {
            std::fs::write(home.join(file), text).unwrap();
        }
        let root = home.join("work/project");
        let real = |name: &str| std::fs::canonicalize(home.join(name)).unwrap();
        let sandbox = super::Sandbox {
            mode: super::SandboxMode::WorkspaceWrite,
            network: false,
            writable: vec![real("work/scratch")],
        };
        let denied = super::Reads {
            deny: ["work", "work/project/private"]
                .map(|name| home.join(name))
                .into(),
            allow: Vec::new(),
            reach: super::Reach::Everything,
        };
        let hidden = |reads: &super::Reads| {
            let mut hidden = super::Hidden::under(&home, Vec::new());
            hidden.deny(&reads.deny);
            hidden.allow(&reads.allow);
            hidden
        };
        let writing = hidden(&denied.opening(sandbox.writable_roots(&root)));
        assert_eq!(
            writing.allowed,
            [real("work/project"), real("work/scratch")]
        );
        let script = "cat a.txt ../scratch/s.txt; ls -A .. private; grep -r PRIVATE ..; \
            echo w > ../scratch/w && echo wrote; echo w > w && echo wrote; \
            echo w > .git/w || echo kept; echo done";
        let output = super::sandboxed(&root, script, &writing, &sandbox)
            .unwrap()
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            match cfg!(target_os = "macos") {
                true => "plain\nscratch\nwrote\nwrote\nkept\ndone\n",
                false =>
                    "plain\nscratch\n..:\nproject\nscratch\n\nprivate:\nwrote\nwrote\nkept\ndone\n",
            },
            "{errors}"
        );
        assert!(!errors.contains("PRIVATE"), "{errors}");
        assert!(writing.check(&root.join("a.txt")).is_ok());
        assert!(writing.check(&home.join("work/other.md")).is_err());
        assert!(writing.check(&root.join("private/no.md")).is_err());
        // Subagents': the project alone re-opened, read-only.
        let reading = hidden(&denied.opening([root.clone()]));
        let script = "cat a.txt; ls -A ..; echo w > w || echo refused; echo done";
        let output = super::command(&root, script, &reading, false)
            .unwrap()
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        let listed = if cfg!(target_os = "macos") {
            ""
        } else {
            "project\n"
        };
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            format!("plain\n{listed}refused\ndone\n"),
            "{errors}"
        );
        // A project the user's denyRead names itself stays hidden.
        let named = super::Reads {
            deny: vec![root.clone()],
            allow: Vec::new(),
            reach: super::Reach::Everything,
        };
        let named = hidden(&named.opening([root.clone()]));
        assert!(named.allowed.is_empty());
        assert!(named.check(&root.join("a.txt")).is_err());
        let output = super::sandboxed(&root, "cat a.txt; echo done", &named, &sandbox)
            .unwrap()
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout), "done\n");
    }

    #[test]
    fn the_minimal_reach_hides_all_at_the_top_but_the_systems_directories() {
        let top = std::env::temp_dir().join(format!("scramjet-top-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(top.clone());
        for directory in ["usr/bin", "etc", "home", "var", "scratch"] {
            std::fs::create_dir_all(top.join(directory)).unwrap();
        }
        std::fs::write(top.join("init"), "").unwrap();
        std::os::unix::fs::symlink("usr/bin", top.join("bin")).unwrap();
        std::os::unix::fs::symlink("scratch", top.join("data")).unwrap();
        let outside = super::outside_system(&top);
        let expected = ["home", "init", "scratch", "var"].map(|name| top.join(name));
        let expected = match cfg!(target_os = "macos") {
            true => vec![top.join("home"), top.join("init"), top.join("scratch")],
            false => expected.into(),
        };
        assert_eq!(outside, expected);
    }

    /// A project, or an `allowRead` entry, that is itself a directory the reach hides (`~`,
    /// a top-level `/workspace`) is shown whole; `denyRead` naming it still hides it.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_directory_the_reach_hides_is_shown_when_it_is_the_project() {
        let root = std::env::temp_dir().join(format!("scramjet-at-reach-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(root.clone());
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("sub/f.txt"), "shown\n").unwrap();
        let mut hidden = super::Hidden::default();
        hidden.deny_outside(std::slice::from_ref(&root));
        assert!(hidden.check(&root.join("sub/f.txt")).is_err());
        hidden.allow(std::slice::from_ref(&root));
        assert!(hidden.check(&root.join("sub/f.txt")).is_ok());
        let output = super::hiding(&root, "cat sub/f.txt", &hidden)
            .unwrap()
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout), "shown\n");
        let mut denied = super::Hidden::default();
        denied.deny(std::slice::from_ref(&root));
        denied.deny_outside(std::slice::from_ref(&root));
        denied.allow(std::slice::from_ref(&root));
        let refused = denied.check(&root.join("sub/f.txt")).unwrap_err();
        assert!(
            refused.ends_with("(sandbox.filesystem.denyRead)"),
            "{refused}"
        );
    }

    /// In the real `/`: the project, in a hidden home, is re-opened read-only, and the system's
    /// directories stay.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_minimal_reach_keeps_commands_to_the_system_and_the_project() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let reads = super::Reads {
            reach: super::Reach::Minimal,
            ..Default::default()
        };
        let mut hidden = super::Hidden::stores(&[], &reads.opening([root.clone()]));
        hidden.tmux = None;
        let home = std::env::home_dir().unwrap();
        let script = format!(
            "head -c 9 Cargo.toml; echo; ls /usr/bin/env /etc/passwd; ls -A {} | wc -l; ls -A /var | wc -l; \
             echo x > Cargo.toml.new || echo refused; echo done",
            home.display()
        );
        let sandbox = super::Sandbox {
            mode: super::SandboxMode::ReadOnly,
            network: false,
            writable: Vec::new(),
        };
        let output = super::sandboxed(&root, &script, &hidden, &sandbox)
            .unwrap()
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        let shown = String::from_utf8_lossy(&output.stdout);
        // The home directory shows only the way down to the project.
        let to_project = root.strip_prefix(&home).map_or(0, |_| 1);
        assert_eq!(
            shown,
            format!("[package]\n/etc/passwd\n/usr/bin/env\n{to_project}\n0\nrefused\ndone\n"),
            "{errors}"
        );
        assert!(hidden.check(&root.join("Cargo.toml")).is_ok());
        assert!(hidden.check(std::path::Path::new("/etc/passwd")).is_ok());
        let refused = hidden.check(std::path::Path::new("/var/log")).unwrap_err();
        assert!(
            refused.contains("blockReadsOutsideWorkingDirectories"),
            "{refused}"
        );
    }

    /// Without a sandbox, in the real `/`: what the reach hides stays hidden and unwritable, the
    /// project and the rest writable.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_minimal_reach_keeps_commands_to_it_also_with_everything_writable() {
        let home = std::env::home_dir().unwrap();
        // In the home directory, which the reach hides but for the project: the checkout's
        // `target` stays writable when the tests run in a sandbox.
        let target = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        let base = if target.starts_with(&home) {
            &target
        } else {
            &home
        };
        let root = base.join(format!(".scramjet-test-unconfined-{}", std::process::id()));
        if let Err(error) = std::fs::create_dir_all(&root) {
            assert_eq!(
                error.kind(),
                std::io::ErrorKind::ReadOnlyFilesystem,
                "{error}"
            );
            return eprintln!("passed over: {} is read-only here", base.display());
        }
        let _scratch = crate::agent::tests::ScratchDir::new(root.clone());
        let outside = std::env::temp_dir().join(format!("scramjet-open-{}", std::process::id()));
        let _outside = crate::agent::tests::ScratchDir::new(outside.clone());
        std::fs::create_dir_all(&outside).unwrap();
        let reads = super::Reads {
            reach: super::Reach::Minimal,
            ..Default::default()
        };
        let mut hidden = super::Hidden::stores(&[], &reads.opening([root.clone()]));
        hidden.tmux = None;
        let script = format!(
            "echo made > new.txt && cat new.txt; ls /usr/bin/env; ls -A {} | wc -l; \
             ls -A /var | wc -l; touch /var/x 2>/dev/null || echo refused; \
             echo out > {}/file && echo outside; echo done",
            home.display(),
            outside.display()
        );
        let output = super::hiding(&root, &script, &hidden)
            .unwrap()
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "made\n/usr/bin/env\n1\n0\nrefused\noutside\ndone\n",
            "{errors}"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("new.txt")).unwrap(),
            "made\n"
        );
        assert_eq!(
            std::fs::read_to_string(outside.join("file")).unwrap(),
            "out\n"
        );
    }

    /// Re-opening `/mnt/wslg` in a hidden `/mnt` leaves WSL's second mount of `/` empty, with and
    /// without a sandbox; hiding `/mnt` alone still starts.
    #[cfg(target_os = "linux")]
    #[test]
    fn wslg_s_mount_of_the_root_stays_hidden_where_wslg_is_re_opened() {
        if !std::path::Path::new(super::WSLG_DISTRO).is_dir() {
            return;
        }
        let root = std::env::temp_dir();
        let script = "ls -A /mnt/wslg/distro | wc -l; ls -A /mnt | wc -l";
        let sandbox = super::Sandbox {
            mode: super::SandboxMode::ReadOnly,
            network: false,
            writable: Vec::new(),
        };
        for (allow, unconfined, confined) in
            [(true, "0\n1\n", "0\n1\n"), (false, "0\n0\n", "0\n0\n")]
        {
            let mut hidden = super::Hidden::default();
            hidden.deny(&[std::path::PathBuf::from("/mnt")]);
            if allow {
                hidden.allow(&[std::path::PathBuf::from(super::WSLG)]);
            }
            for (process, expected) in [
                (super::hiding(&root, script, &hidden), unconfined),
                (super::sandboxed(&root, script, &hidden, &sandbox), confined),
            ] {
                let output = process.unwrap().output().unwrap();
                let errors = String::from_utf8_lossy(&output.stderr);
                assert_eq!(
                    String::from_utf8_lossy(&output.stdout),
                    expected,
                    "{errors}"
                );
            }
        }
    }

    /// On macOS Seatbelt refuses to list a hidden directory at all, where Linux's shows what
    /// is kept in it.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn the_project_only_reach_hides_the_home_directory_but_what_the_agent_needs() {
        let scratch = std::env::temp_dir().join(format!("scramjet-reach-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(scratch.clone());
        // macOS's temporary directory is under the `/var` symlink.
        let home = std::fs::canonicalize(&scratch).unwrap();
        for directory in [
            "repos/project/.git",
            "repos/other",
            ".ssh",
            ".cargo/bin",
            ".cargo/registry",
            ".local/bin",
            ".local/share/tool/versions",
            ".config/git",
            ".rustup/toolchains",
            "notes",
        ] {
            std::fs::create_dir_all(home.join(directory)).unwrap();
        }
        for (file, text) in [
            ("repos/project/a.txt", "plain\n"),
            ("repos/other/b.txt", "PRIVATE-other\n"),
            (".ssh/id", "PRIVATE-key\n"),
            (".cargo/bin/cargo", "#!/bin/sh\necho cargo\n"),
            (".cargo/registry/index", "index\n"),
            (".cargo/credentials.toml", "PRIVATE-token\n"),
            (".local/share/tool/versions/1", "#!/bin/sh\necho tool\n"),
            (".local/share/tool/other", "PRIVATE-share\n"),
            (".gitconfig", "[user]\n\tname = Someone\n"),
            (".config/git/ignore", "ignored\n"),
            (".rustup/toolchains/t", "toolchain\n"),
            ("notes/n.md", "PRIVATE-notes\n"),
        ] {
            std::fs::write(home.join(file), text).unwrap();
        }
        for program in [".cargo/bin/cargo", ".local/share/tool/versions/1"] {
            use std::os::unix::fs::PermissionsExt;
            let executable = std::fs::Permissions::from_mode(0o755);
            std::fs::set_permissions(home.join(program), executable).unwrap();
        }
        std::os::unix::fs::symlink(
            home.join(".local/share/tool/versions/1"),
            home.join(".local/bin/tool"),
        )
        .unwrap();
        let path = std::env::join_paths([home.join(".cargo/bin"), home.join(".local/bin")]);
        let path = path.unwrap();
        let variable = |name: &str| (name == "PATH").then(|| path.clone());
        let real = |name: &str| std::fs::canonicalize(home.join(name)).unwrap();
        assert_eq!(
            super::kept_in_reach(&home, variable),
            [
                real(".cargo"),
                real(".cargo/bin"),
                real(".config/git"),
                real(".gitconfig"),
                real(".local/bin"),
                real(".local/share/tool/versions"),
                real(".local/share").join("uv"),
                real(".rustup"),
            ]
        );
        let root = home.join("repos/project");
        let mut hidden = super::Hidden::under(&home, vec![home.join(".cargo/credentials.toml")]);
        hidden.reach(&home, variable);
        hidden.allow(std::slice::from_ref(&root));
        let script = "cat a.txt ../../.cargo/registry/index ../../.gitconfig ../../.rustup/toolchains/t; \
            ../../.cargo/bin/cargo; ../../.local/bin/tool; ls -A ../..; grep -r PRIVATE ../..; \
            for top in /mnt /Volumes; do ls -A $top 2>/dev/null | wc -l | tr -d ' '; done; echo done";
        let sandbox = super::Sandbox {
            mode: super::SandboxMode::WorkspaceWrite,
            network: false,
            writable: Vec::new(),
        };
        let listed = match cfg!(target_os = "macos") {
            true => "",
            false => ".cargo\n.config\n.gitconfig\n.local\n.rustup\nrepos\n",
        };
        let sandboxed = super::sandboxed(&root, script, &hidden, &sandbox).unwrap();
        let unconfined = super::hiding(&root, script, &hidden).unwrap();
        for mut process in [sandboxed, unconfined] {
            let output = process.output().unwrap();
            let errors = String::from_utf8_lossy(&output.stderr);
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                format!(
                    "plain\nindex\n[user]\n\tname = Someone\ntoolchain\ncargo\ntool\n{listed}0\n0\ndone\n"
                ),
                "{errors}"
            );
            assert!(!errors.contains("PRIVATE"), "{errors}");
        }
        assert!(hidden.check(&root.join("a.txt")).is_ok());
        assert!(hidden.check(&home.join(".gitconfig")).is_ok());
        for (path, why) in [
            (
                "repos/other/b.txt",
                "add it with sandbox.filesystem.allowRead",
            ),
            ("notes/n.md", "add it with sandbox.filesystem.allowRead"),
            (".cargo/credentials.toml", "hidden, as it holds credentials"),
            (".ssh/id", "hidden, as it holds credentials"),
        ] {
            let path = home.join(path);
            let refused = hidden.check(&path).unwrap_err();
            assert!(refused.ends_with(why), "{refused}");
        }
        let refused = hidden.grantable().check(&home.join("notes/n.md"));
        let refused = refused.unwrap_err();
        assert!(
            refused.ends_with("add it with /add-dir or sandbox.filesystem.allowRead"),
            "{refused}"
        );
    }

    #[test]
    fn the_gpus_devices_are_those_of_their_names() {
        let dev = std::env::temp_dir().join(format!("scramjet-dev-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(dev.clone());
        for name in [
            "dxg",
            "nvidia0",
            "nvidiactl",
            "nvidia-caps",
            "dri",
            "kfd",
            "null",
            "sda",
        ] {
            std::fs::write(dev.join(name), "").unwrap();
        }
        let names: Vec<String> = (super::gpu_devices(&dev).iter())
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            ["dri", "dxg", "kfd", "nvidia-caps", "nvidia0", "nvidiactl"]
        );
        assert!(super::gpu_devices(&dev.join("none")).is_empty());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn sandboxed_commands_reach_the_gpus_in_both_modes() {
        super::available().expect("bubblewrap works here");
        let root = std::env::temp_dir().join(format!("scramjet-gpus-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(root.clone());
        let devices = super::gpu_devices(std::path::Path::new("/dev"));
        let listed: Vec<String> = devices.iter().map(|d| d.display().to_string()).collect();
        let script = format!(
            "for d in {}; do [ -e $d ] && echo $d; done; true",
            listed.join(" ")
        );
        let hidden = super::Hidden::current(&[], &Default::default());
        for mode in [
            super::SandboxMode::ReadOnly,
            super::SandboxMode::WorkspaceWrite,
        ] {
            let sandbox = super::Sandbox {
                mode,
                network: false,
                writable: Vec::new(),
            };
            let process = super::sandboxed(&root, &script, &hidden, &sandbox).unwrap();
            let output = { process }.output().unwrap();
            assert!(output.status.success(), "{output:?}");
            let seen: Vec<String> = String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(str::to_owned)
                .collect();
            assert_eq!(seen, listed, "{mode:?}");
        }
    }

    #[test]
    fn directories_allowed_always_are_granted_and_those_that_cannot_be_said() {
        let scratch = std::env::temp_dir().join(format!("scramjet-always-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(scratch.clone());
        let (root, other) = (scratch.join("project"), scratch.join("scratch"));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let mut sandbox = super::Sandbox {
            mode: super::SandboxMode::WorkspaceWrite,
            network: false,
            writable: Vec::new(),
        };
        let said = sandbox.grant_always(&root, &[other.clone(), root.clone(), scratch.join("x")]);
        assert_eq!(sandbox.writable, [std::fs::canonicalize(&other).unwrap()]);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].ends_with("in sandbox.filesystem.allowWrite; not writable"));
    }

    #[test]
    fn cargos_hugging_faces_and_copilots_stores_are_hidden_where_their_variables_put_them() {
        let home = std::env::temp_dir().join(format!("scramjet-more-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
        for directory in [
            ".cargo",
            ".cache/huggingface/hub",
            ".config/github-copilot",
            "hf",
            "project",
        ] {
            std::fs::create_dir_all(home.join(directory)).unwrap();
        }
        for (file, text) in [
            (".cargo/credentials.toml", "SECRET-cargo\n"),
            (".cache/huggingface/token", "SECRET-hf\n"),
            (".cache/huggingface/hub/model", "plain\n"),
            (".config/github-copilot/apps.json", "SECRET-copilot\n"),
            ("hf/stored_tokens", "SECRET-moved\n"),
        ] {
            std::fs::write(home.join(file), text).unwrap();
        }
        let moved = |name: &str| (name == "HF_HOME").then(|| home.join("hf").into_os_string());
        let hidden = super::Hidden::under(&home, super::relocated(moved));
        let script = "cat ../.cache/huggingface/hub/model; grep -r SECRET ..; echo done";
        let output = super::hiding(&home.join("project"), script, &hidden)
            .unwrap()
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "plain\ndone\n",
            "{errors}"
        );
        let relocated = super::relocated(|name| match name {
            "CARGO_HOME" => Some("/c".into()),
            "XDG_CACHE_HOME" => Some("/x".into()),
            "HF_TOKEN_PATH" => Some("/t".into()),
            "SCRAMJET_CODING_AGENT_DIR" => Some("/v1".into()),
            "CLAUDE_CONFIG_DIR" => Some("/cc".into()),
            _ => None,
        });
        let expected = [
            "/v1/auth.json",
            "/c/credentials.toml",
            "/c/credentials",
            "/x/huggingface/token",
        ];
        let expected = expected.into_iter().chain([
            "/x/huggingface/stored_tokens",
            "/t",
            "/cc/.credentials.json",
        ]);
        assert_eq!(
            relocated,
            expected.map(std::path::PathBuf::from).collect::<Vec<_>>()
        );
        let home = std::env::home_dir().unwrap();
        let tilde =
            super::relocated(|name| (name == "SCRAMJET_CODING_AGENT_DIR").then(|| "~/v1".into()));
        assert_eq!(tilde, [home.join("v1").join("auth.json")]);
    }

    #[test]
    fn variables_named_as_credentials_are_recognized() {
        for name in [
            "ANTHROPIC_API_KEY",
            "HF_TOKEN",
            "GH_TOKEN",
            "AWS_SECRET_ACCESS_KEY",
            "AWS_ACCESS_KEY_ID",
            "PGPASSWORD",
            "GOOGLE_APPLICATION_CREDENTIALS",
            "openai_api_key",
            "TAVILY_APIKEY",
        ] {
            assert!(super::holds_credential(name), "{name}");
        }
        for name in [
            "HOME",
            "PATH",
            "PWD",
            "TOKENIZERS_PARALLELISM",
            "GIT_AUTHOR_NAME",
            "SSH_AUTH_SOCK",
            "KEYTIMEOUT",
            "XAUTHORITY",
        ] {
            assert!(!super::holds_credential(name), "{name}");
        }
    }

    #[test]
    fn the_empty_file_is_made_again_rather_than_written_through() {
        let directory = std::env::temp_dir().join(format!("scramjet-empty-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(directory.clone());
        let store = directory.join("store");
        let empty = directory.join("empty");
        std::fs::write(&store, "SECRET\n").unwrap();
        let made_again = |planted: &dyn Fn()| {
            planted();
            assert_eq!(super::empty_in(&directory).unwrap(), empty);
            let metadata = std::fs::symlink_metadata(&empty).unwrap();
            assert!(metadata.is_file() && metadata.len() == 0);
            assert_eq!(std::fs::read_to_string(&store).unwrap(), "SECRET\n");
        };
        made_again(&|| {});
        made_again(&|| std::fs::write(&empty, "written").unwrap());
        made_again(&|| {
            std::fs::remove_file(&empty).unwrap();
            std::os::unix::fs::symlink(&store, &empty).unwrap();
        });
        made_again(&|| {
            std::fs::remove_file(&empty).unwrap();
            std::fs::hard_link(&store, &empty).unwrap();
        });
    }

    #[test]
    fn hiding_hides_only_the_credential_stores() {
        let home = std::env::temp_dir().join(format!("scramjet-hiding-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
        std::fs::create_dir_all(home.join(".ssh")).unwrap();
        std::fs::create_dir_all(home.join("project")).unwrap();
        std::fs::write(home.join(".netrc"), "SECRET-netrc\n").unwrap();
        std::fs::write(home.join(".ssh/id_x"), "SECRET-key\n").unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let marker = format!("{}.{}", 200 + std::process::id() % 100, std::process::id());
        // macOS has no `setsid` command.
        let setsid = if cfg!(target_os = "macos") {
            "perl -MPOSIX -e 'POSIX::setsid(); exec @ARGV'"
        } else {
            "setsid"
        };
        let script = format!(
            "pwd; cat ../.netrc; ls -A ../.ssh; echo x > ../.netrc; touch ../.ssh/new; \
echo made > made.txt; echo private > /tmp/scramjet-hiding-{marker}; \
(exec 3<>/dev/tcp/127.0.0.1/{port}) && echo connected; \
{setsid} sleep {marker} > /dev/null 2>&1 & echo done"
        );
        let output = super::hiding(
            &home.join("project"),
            &script,
            &super::Hidden::under(&home, Vec::new()),
        )
        .unwrap()
        .output()
        .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        let real = std::fs::canonicalize(home.join("project")).unwrap();
        let lines = format!("{}\nconnected\ndone\n", real.display());
        assert_eq!(String::from_utf8_lossy(&output.stdout), lines, "{errors}");
        assert_eq!(crate::agent::tests::refused_writes(&errors), 2, "{errors}");
        assert_eq!(
            std::fs::read_to_string(home.join(".netrc")).unwrap(),
            "SECRET-netrc\n"
        );
        assert_eq!(std::fs::read_dir(home.join(".ssh")).unwrap().count(), 1);
        assert!(home.join("project/made.txt").exists());
        let shared = std::path::PathBuf::from(format!("/tmp/scramjet-hiding-{marker}"));
        assert_eq!(std::fs::read_to_string(&shared).unwrap(), "private\n");
        std::fs::remove_file(shared).unwrap();
        // A command started with `setsid` goes on after the command, as it does outside. The
        // output ends once its redirection is made, perhaps before it has become `sleep`.
        let left = (0..50).any(|_| {
            let killed = std::process::Command::new("pkill")
                .args(["-f", &format!("^sleep {marker}$")])
                .status()
                .unwrap()
                .success();
            killed || {
                std::thread::sleep(std::time::Duration::from_millis(100));
                false
            }
        });
        assert!(left, "the background command did not outlive the command");
    }

    #[test]
    fn hiding_offline_keeps_commands_off_the_network_and_this_machines_sockets() {
        let root = std::env::temp_dir().join(format!("scramjet-offline-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(root.clone());
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        // `/run` is Linux's; macOS closes every socket instead.
        let script = format!(
            "(exec 3<>/dev/tcp/127.0.0.1/{port}) 2>/dev/null && echo connected || echo no network; \
echo made > made.txt && echo wrote; echo $(ls -A /run 2>/dev/null | wc -l)"
        );
        let run = |offline: bool| {
            let hidden = super::Hidden::nothing().offline(offline);
            let output = super::hiding(&root, &script, &hidden)
                .unwrap()
                .output()
                .unwrap();
            let errors = String::from_utf8_lossy(&output.stderr).into_owned();
            let text = String::from_utf8_lossy(&output.stdout).into_owned();
            (text.lines().map(str::to_owned).collect::<Vec<_>>(), errors)
        };
        let (online, errors) = run(false);
        assert_eq!(online[..2], ["connected", "wrote"], "{errors}");
        let (offline, errors) = run(true);
        assert_eq!(offline[..2], ["no network", "wrote"], "{errors}");
        if cfg!(target_os = "linux")
            && std::path::Path::new("/run")
                .read_dir()
                .is_ok_and(|mut d| d.next().is_some())
        {
            assert_ne!(online[2], "0", "{errors}");
            assert_eq!(offline[2], "0", "{errors}");
        }
        assert!(root.join("made.txt").exists());
        if cfg!(target_os = "macos") {
            // The system's services would reach the network for it: configd's DNS stands for
            // them, as GitHub's runner starts no job `launchctl submit` is given.
            let script = "id -un >/dev/null && echo user; scutil --dns | grep -q resolver && \
echo dns || echo no dns";
            let ask = |offline: bool| {
                let hidden = super::Hidden::nothing().offline(offline);
                let output = super::hiding(&root, script, &hidden)
                    .unwrap()
                    .output()
                    .unwrap();
                let text = String::from_utf8_lossy(&output.stdout).into_owned();
                let errors = String::from_utf8_lossy(&output.stderr).into_owned();
                (text.lines().map(str::to_owned).collect::<Vec<_>>(), errors)
            };
            let (online, errors) = ask(false);
            assert_eq!(online, ["user", "dns"], "{errors}");
            let (offline, errors) = ask(true);
            assert_eq!(offline, ["user", "no dns"], "{errors}");
        }
    }

    /// Ends the tmux servers of these `TMUX_TMPDIR`s, also when a test fails.
    struct TmuxServers(Vec<std::path::PathBuf>);

    impl TmuxServers {
        fn run(base: &std::path::Path, args: &[&str]) -> std::process::Output {
            let mut tmux = std::process::Command::new("tmux");
            tmux.env("TMUX_TMPDIR", base).env_remove("TMUX");
            tmux.args(args).output().unwrap()
        }
    }

    impl Drop for TmuxServers {
        fn drop(&mut self) {
            for base in &self.0 {
                Self::run(base, &["kill-server"]);
            }
        }
    }

    #[test]
    fn tmux_servers_outside_and_those_hidden_commands_start_stay_apart() {
        if std::process::Command::new("tmux")
            .arg("-V")
            .output()
            .is_err()
        {
            return eprintln!("tmux is not installed; skipped");
        }
        let home = std::env::temp_dir().join(format!("scramjet-tmux-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
        let (outside, own, fresh) = (home.join("out"), home.join("own"), home.join("fresh"));
        for directory in [&outside, &fresh, &home.join("project")] {
            std::fs::create_dir_all(directory).unwrap();
        }
        let netrc = home.join(".netrc");
        std::fs::write(&netrc, "SECRET-netrc\n").unwrap();
        let _servers = TmuxServers(vec![outside.clone(), own.clone()]);
        let run = TmuxServers::run;
        // tmux 3.4 shows `run-shell`'s output in a pane, not on the client's stdout: each copies
        // what it read into a file of its own.
        let project = home.join("project");
        let cat = |seen: &str| {
            format!(
                "cat {} > {} 2>&1; true",
                netrc.display(),
                project.join(seen).display()
            )
        };
        let seen = |seen: &str| std::fs::read_to_string(project.join(seen)).unwrap_or_default();
        assert!(
            run(&outside, &["new-session", "-d", "-s", "out", "sleep 300"])
                .status
                .success()
        );
        // A server outside runs a client's command with everything visible.
        assert!(
            run(&outside, &["run-shell", &cat("outside")])
                .status
                .success()
        );
        assert_eq!(seen("outside"), "SECRET-netrc\n");

        let mut hidden = super::Hidden::under(&home, Vec::new());
        hidden.keep_tmux_apart(&outside, Some(own.clone()));
        let socket = outside.join(format!(
            "tmux-{}/default",
            rustix::process::getuid().as_raw()
        ));
        let script = format!(
            "tmux ls; TMUX_TMPDIR={out} tmux run-shell '{one}'; tmux -S {socket} run-shell '{two}'; \
TMUX={socket},1,0 tmux run-shell '{three}'; tmux new-session -d -s own 'sleep 300' && echo started",
            out = outside.display(),
            socket = socket.display(),
            one = cat("one"),
            two = cat("two"),
            three = cat("three"),
        );
        let mut process = super::hiding(&home.join("project"), &script, &hidden).unwrap();
        let envs: Vec<_> = process.get_envs().collect();
        assert!(envs.contains(&("TMUX".as_ref(), None)), "{envs:?}");
        let real = std::fs::canonicalize(&own).unwrap();
        assert!(envs.contains(&("TMUX_TMPDIR".as_ref(), Some(real.as_ref()))));
        let output = process.output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "started\n",
            "{errors}"
        );
        assert!(!errors.contains("SECRET"), "{errors}");
        for attempt in ["one", "two", "three"] {
            assert!(!seen(attempt).contains("SECRET"), "{attempt}: {errors}");
        }

        // The server a hidden command started is apart from the one outside, and keeps the
        // stores hidden from what the user runs on it.
        let sessions =
            |base| String::from_utf8_lossy(&run(base, &["ls", "-F", "#S"]).stdout).into_owned();
        assert_eq!(sessions(&outside), "out\n");
        assert_eq!(sessions(&own), "own\n");
        let shown = run(&own, &["run-shell", &cat("own")]);
        assert!(shown.status.success(), "{shown:?}");
        assert!(
            project.join("own").exists() && !seen("own").contains("SECRET"),
            "{shown:?}"
        );

        // Nor can a subagent's sandbox, read-only and off the network, have it act for it. `own`
        // as the root is mounted again, as the state directory is in the home directory.
        let reached = home.join("reached");
        let script = format!(
            "TMUX_TMPDIR={} tmux run-shell 'touch {}'",
            own.display(),
            reached.display()
        );
        let output = super::command(&own, &script, &hidden, false)
            .unwrap()
            .output()
            .unwrap();
        assert!(!reached.exists(), "{output:?}");

        // On macOS `/tmp` is shared and the user's sockets there stay denied, so only Linux's
        // private one lets a sandboxed tmux start.
        #[cfg(target_os = "linux")]
        {
            // A sandboxed command starts a tmux of its own in the fresh `/tmp`, apart from the user's
            // servers there.
            let mut in_tmp = super::Hidden::under(&home, Vec::new());
            in_tmp.keep_tmux_apart(std::path::Path::new("/tmp"), Some(own.clone()));
            let script = "tmux new-session -d -s sandboxed 'sleep 300' && tmux ls -F '#S'";
            let output = super::command(&project, script, &in_tmp, false)
                .unwrap()
                .output()
                .unwrap();
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                "sandboxed\n",
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            // So too in a project at `/tmp` itself, whose real `/tmp` holds the user's sockets.
            let output = super::command(std::path::Path::new("/tmp"), script, &in_tmp, false)
                .unwrap()
                .output()
                .unwrap();
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                "sandboxed\n",
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        // scramjet-rs run where TMUX_TMPDIR is already its own, as in a session a hidden command
        // started, still has tmux in its hidden commands.
        let mut nested = super::Hidden::under(&home, Vec::new());
        nested.keep_tmux_apart(&own, Some(own.clone()));
        let script = "tmux new-session -d -s nested 'sleep 300' && tmux ls -F '#S'";
        let output = super::hiding(&home.join("project"), script, &nested)
            .unwrap()
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "nested\nown\n",
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );

        // Made as tmux makes it, so that tmux outside can use it afterwards.
        super::Hidden::default().keep_tmux_apart(&fresh, None);
        let made = std::fs::read_dir(&fresh).unwrap().next().unwrap().unwrap();
        let mode = std::os::unix::fs::PermissionsExt::mode(&made.metadata().unwrap().permissions());
        assert_eq!(mode & 0o777, 0o700);
    }

    #[test]
    fn a_cancelled_sandboxed_command_stops_with_everything_it_started() {
        let marker = format!("{}.{}", 300 + std::process::id() % 100, std::process::id());
        let cancel = AtomicBool::new(false);
        let started = Instant::now();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(300));
                cancel.store(true, Ordering::Relaxed);
            });
            let command = format!("sleep {marker} & sleep {marker}");
            let ran = run_sandboxed(
                std::path::Path::new("/"),
                &command,
                &super::Hidden::current(&[], &Default::default()),
                false,
                None,
                &cancel,
                &mut |_| {},
            )
            .unwrap();
            assert!(ran.tool_output().text.contains("cancelled by the user"));
        });
        assert!(started.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(200));
        let left = std::process::Command::new("pgrep")
            .args(["-f", &format!("sleep {marker}")])
            .output()
            .unwrap();
        assert!(
            left.stdout.is_empty(),
            "{}",
            String::from_utf8_lossy(&left.stdout)
        );
    }
}
