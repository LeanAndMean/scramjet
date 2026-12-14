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

/// Whether bubblewrap is started over a moved root here: with no `sandbox.launcher`, where `/` is
/// the initial ramfs, which bubblewrap's `pivot_root` cannot move (diskless machines).
#[cfg(unix)]
fn over_ramfs() -> bool {
    static RAMFS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let unset = LAUNCHER.read().unwrap_or_else(|e| e.into_inner()).is_none();
    unset
        && *RAMFS.get_or_init(|| {
            std::fs::read_to_string("/proc/self/mountinfo").is_ok_and(|table| root_is_ramfs(&table))
        })
}

/// Whether the topmost mount on `/` in a `mountinfo` table is the initial ramfs, as `findmnt -no
/// FSTYPE /` saying `rootfs`.
#[cfg(unix)]
fn root_is_ramfs(mountinfo: &str) -> bool {
    let root = mountinfo.lines().rev().find_map(|line| {
        let (mount, filesystem) = line.split_once(" - ")?;
        (mount.split(' ').nth(4) == Some("/")).then(|| filesystem.split(' ').next())?
    });
    root == Some("rootfs")
}

/// Bubblewrap (or `sandbox.launcher`), to be given its arguments; where `/` is the initial ramfs,
/// started over a moved root (`os::enter_moved_root`): through this program as `os::MOVED_ROOT`'s
/// helper, which `os::own_session`'s rebuilding of a command keeps, else (no helper, as in unit
/// tests) by a step before bubblewrap starts. A launcher not found is left to fail as it is.
#[cfg(unix)]
fn bubblewrap() -> Command {
    let process = Command::new(launcher());
    #[cfg(target_os = "linux")]
    if over_ramfs() && crate::os::found(&process) {
        return match crate::os::helper() {
            Some(helper) => {
                let mut moved = Command::new(helper);
                moved.arg(crate::os::MOVED_ROOT).arg(launcher());
                moved
            }
            None => move_root(process),
        };
    }
    process
}

#[cfg(target_os = "linux")]
fn move_root(mut process: Command) -> Command {
    use std::os::unix::process::CommandExt;
    let (uid_map, gid_map) = crate::os::id_maps();
    // SAFETY: the step makes only system calls, into buffers made before the fork.
    unsafe {
        process
            .pre_exec(move || crate::os::enter_moved_root(uid_map.as_bytes(), gid_map.as_bytes()))
    };
    process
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

/// The symlinks met resolving the absolute `path` as the kernel does, each by its real place
/// with what it holds, in the order met; none past a part that does not exist.
fn links_on_way(path: &Path) -> Vec<(PathBuf, PathBuf)> {
    use std::path::Component;
    let mut links = Vec::new();
    let mut resolved = PathBuf::from("/");
    let mut parts: std::collections::VecDeque<std::ffi::OsString> = (path.components())
        .filter(|part| !matches!(part, Component::RootDir | Component::CurDir))
        .map(|part| part.as_os_str().to_owned())
        .collect();
    // As the kernel's limit on symlinks followed in one lookup.
    let mut followed = 0;
    while let Some(part) = parts.pop_front() {
        if part == ".." {
            resolved.pop();
            continue;
        }
        let next = resolved.join(&part);
        let Ok(metadata) = std::fs::symlink_metadata(&next) else {
            break;
        };
        if !metadata.is_symlink() {
            resolved = next;
            continue;
        }
        let Ok(target) = std::fs::read_link(&next) else {
            break;
        };
        followed += 1;
        if followed > 40 {
            break;
        }
        if target.is_absolute() {
            resolved = PathBuf::from("/");
        }
        let inner = (target.components())
            .filter(|part| !matches!(part, Component::RootDir | Component::CurDir))
            .map(|part| part.as_os_str().to_owned());
        for (index, inner) in inner.enumerate() {
            parts.insert(index, inner);
        }
        links.push((next, target));
    }
    links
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
    given: &Path,
    variable: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Vec<PathBuf> {
    let home = std::fs::canonicalize(given).unwrap_or_else(|_| given.to_owned());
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
        // As given too, for the symlinks on the way to it that commands look it up through.
        if real != directory {
            kept.push(directory.clone());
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
    kept.push(set("RUSTUP_HOME").unwrap_or_else(|| given.join(".rustup")));
    let data = set("XDG_DATA_HOME").unwrap_or_else(|| given.join(".local/share"));
    kept.push(data.join("uv"));
    kept.push(given.join(".gitconfig"));
    let config = set("XDG_CONFIG_HOME").unwrap_or_else(|| given.join(".config"));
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
    /// The symlinks on the way to `allowed` as given (a home directory reached through one),
    /// with their targets, outer first: a hidden directory's empty one would not have them.
    links: Vec<(PathBuf, PathBuf)>,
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
        for (given, real) in paths
            .iter()
            .filter_map(|path| Some((path, std::fs::canonicalize(path).ok()?)))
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
            if in_denied && !in_store {
                for link in links_on_way(given) {
                    if !self.links.iter().any(|known| known.0 == link.0) {
                        self.links.push(link);
                    }
                }
                if !self.allowed.contains(&real) {
                    self.allowed_identities.extend(identity(&real));
                    self.allowed.push(real);
                }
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
            links: Vec::new(),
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
    let mut process = bubblewrap();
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
    let mut process = bubblewrap();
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
    // Each link on the way to a re-opened path made in the innermost hidden directory holding it.
    let links: Vec<_> = (hidden.links.iter())
        .filter(|(link, _)| hidden.covered(link, false))
        .filter_map(|(link, target)| {
            let innermost = (hidden.mounted().1)
                .filter(|directory| link.starts_with(directory) && link != *directory)
                .max_by_key(|directory| directory.components().count())?;
            Some((innermost, link, target))
        })
        .collect();
    let mut reopened = Vec::new();
    for mount in &mounts {
        match *mount {
            Mount::File(file) => {
                process.arg("--ro-bind").args(&empty).arg(file);
            }
            Mount::Directory(directory) => {
                process.arg("--tmpfs").arg(directory);
                let holds = (hidden.allowed.iter()).any(|allowed| allowed.starts_with(directory))
                    || links.iter().any(|(innermost, ..)| *innermost == directory);
                match holds {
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
    for (_, link, target) in links {
        process.arg("--symlink").arg(target).arg(link);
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
    let output = output.map_err(|error| {
        let not_found = error.kind() == std::io::ErrorKind::NotFound;
        format!(
            "cannot start {program}: {error}{}",
            advice(not_found, over_ramfs())
        )
    })?;
    match output.status.success() {
        true => Ok(()),
        false => Err(format!(
            "{program} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )),
    }
}

/// What to do about bubblewrap not starting: missing, or, where `/` is the initial ramfs, the
/// namespace it is started in there not made; said on Linux with no `sandbox.launcher` set.
#[cfg(unix)]
fn advice(not_found: bool, ramfs: bool) -> &'static str {
    let unset = LAUNCHER.read().unwrap_or_else(|e| e.into_inner()).is_none();
    match () {
        _ if cfg!(target_os = "macos") || !unset => "",
        _ if not_found => {
            "; install Bubblewrap, or name a program in its place in sandbox.launcher"
        }
        _ if ramfs => {
            "; / is the initial ramfs, and the user and mount namespace bwrap is started in \
             there could not be made (sandbox.launcher can name a program that starts it)"
        }
        _ => "",
    }
}

#[cfg(all(test, unix))]
mod tests;
