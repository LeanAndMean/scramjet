//! macOS's counterpart of bubblewrap: profiles for `sandbox-exec` (Seatbelt), matching Codex's
//! (`codex-rs/sandboxing/src/seatbelt*.rs`, read 2026-11-07): closed by default, every file
//! readable, writes only where allowed, the network and Unix sockets only when it is on. Paths go
//! to the profile as parameters (`-D`), never inside its text. Rules that come later win, so the
//! denials come last. Not yet run on a Mac.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::Command,
};

/// Only the system's own, as Codex takes it: one earlier in `PATH` could be anything.
pub(super) const PROGRAM: &str = "/usr/bin/sandbox-exec";

/// What a closed profile lets processes do besides reading files: run programs, signal and
/// inspect each other, the system queries common tools make (user lookups, preferences,
/// semaphores, `/dev/null`, pseudo-terminals they open themselves). As in Codex's, no
/// `com.apple.sysmond`, which would show every process's command line: `pgrep` and `pkill` fail.
const BASE: &str = r#"(version 1)
(deny default)
(allow process-exec process-fork)
(allow signal (target same-sandbox))
(allow process-info* (target same-sandbox))
(allow sysctl-read)
(allow file-read*)
(allow file-write-data (require-all (path "/dev/null") (vnode-type CHARACTER-DEVICE)))
(allow pseudo-tty)
(allow file-read* file-write* file-ioctl (literal "/dev/ptmx"))
(allow file-read* file-write* file-ioctl
  (require-all (regex #"^/dev/ttys[0-9]+") (extension "com.apple.sandbox.pty")))
(allow user-preference-read)
(allow ipc-posix-shm-read* (ipc-posix-name-prefix "apple.cfprefs."))
(allow ipc-posix-sem)
"#;

/// The Mach services every profile lets commands reach: user lookups, power assertions and
/// preferences.
const SERVICES: &str = r#"(allow mach-lookup
  (global-name "com.apple.system.opendirectoryd.libinfo")
  (global-name "com.apple.PowerManagement.control")
  (global-name "com.apple.cfprefsd.daemon")
  (global-name "com.apple.cfprefsd.agent")
  (local-name "com.apple.cfprefsd.agent"))
"#;

/// The network, with the services that name resolution and TLS certificates go through.
const NETWORK: &str = r#"(allow network-outbound network-inbound network-bind)
(allow system-socket (require-all (socket-domain AF_SYSTEM) (socket-protocol 2)))
(allow mach-lookup
  (global-name "com.apple.bsd.dirhelper")
  (global-name "com.apple.system.opendirectoryd.membership")
  (global-name "com.apple.SecurityServer")
  (global-name "com.apple.networkd")
  (global-name "com.apple.ocspd")
  (global-name "com.apple.trustd.agent")
  (global-name "com.apple.TrustEvaluationAgent")
  (global-name "com.apple.SystemConfiguration.DNSConfiguration")
  (global-name "com.apple.SystemConfiguration.configd"))
(allow sysctl-read (sysctl-name-regex #"^net.routetable"))
"#;

/// The closing denials: no XPC service, and not the two `fcntl`s that change a file through a
/// descriptor opened read-only (`F_MAKECOMPRESSED`, `F_TRANSFEREXTENTS`).
const CLOSED: &str = r#"(deny mach-lookup (xpc-service-name-prefix ""))
(deny system-fcntl (fcntl-command 80 110))
"#;

/// A profile's text and the paths it names.
#[derive(Default)]
struct Profile {
    text: String,
    params: Vec<PathBuf>,
}

impl Profile {
    /// A filter naming `path` as `literal` or `subpath`.
    fn path(&mut self, kind: &str, path: &Path) -> String {
        self.params.push(path.to_owned());
        format!("({kind} (param \"P{}\"))", self.params.len() - 1)
    }

    fn rule(&mut self, rule: &str) {
        self.text.push_str(rule);
        self.text.push('\n');
    }

    /// Hides `files` and `directories` from reads and writes, and the Unix sockets in the
    /// directories (tmux's) from connections, with the directories above each kept from being
    /// renamed, which would move it out of its path. What `hidden.reopened` names in them is
    /// readable again, writable if so marked but for `protected`; the shallower rule first, as
    /// a later one wins.
    fn hide(&mut self, hidden: &Hiding, protected: &[PathBuf]) {
        let (files, directories) = (&hidden.files, &hidden.directories);
        let mut rules: Vec<(&PathBuf, u8)> = (files.iter().map(|path| (*path, 0)))
            .chain(directories.iter().map(|path| (*path, 1)))
            .chain(
                hidden
                    .reopened
                    .iter()
                    .map(|(path, writable)| (*path, 2 + u8::from(*writable))),
            )
            .collect();
        rules.sort_by_key(|(path, _)| path.components().count());
        for (path, kind) in rules {
            match kind {
                0 => {
                    let filter = self.path("literal", path);
                    self.rule(&format!("(deny file-read* file-write* {filter})"));
                }
                1 => {
                    let filter = self.path("subpath", path);
                    self.rule(&format!("(deny file-read* file-write* {filter})"));
                    let filter = self.path("subpath", path);
                    self.rule(&format!(
                        "(deny network-outbound (remote unix-socket {filter}))"
                    ));
                }
                _ => {
                    let filter = self.path("subpath", path);
                    self.rule(&format!("(allow file-read* {filter})"));
                    if kind == 3 {
                        let mut parts = vec![self.path("subpath", path)];
                        for kept in protected.iter().filter(|kept| kept.starts_with(path)) {
                            parts.push(format!("(require-not {})", self.path("literal", kept)));
                            parts.push(format!("(require-not {})", self.path("subpath", kept)));
                        }
                        self.rule(&format!(
                            "(allow file-write* (require-all {}))",
                            parts.join(" ")
                        ));
                    }
                }
            }
        }
        let above: std::collections::BTreeSet<&Path> = (files.iter().chain(directories))
            .flat_map(|store| store.ancestors().skip(1))
            .filter(|directory| directory.parent().is_some())
            .collect();
        for directory in above {
            self.anchor(directory);
        }
    }

    /// Keeps the directory `path` from being renamed or removed.
    fn anchor(&mut self, path: &Path) {
        let filter = self.path("literal", path);
        self.rule(&format!(
            "(deny file-write-unlink (require-all (vnode-type DIRECTORY) {filter}))"
        ));
    }

    /// `sandbox-exec` running this profile, up to the program to run, in `root`.
    fn command(self, root: &Path) -> Command {
        let mut process = Command::new(PROGRAM);
        process.arg("-p").arg(&self.text);
        for (index, path) in self.params.iter().enumerate() {
            let mut definition = OsString::from(format!("-DP{index}="));
            definition.push(path);
            process.arg(definition);
        }
        process.arg("--").current_dir(root);
        process
    }
}

/// What a closed profile allows beyond reading: the real directories `writable` but the paths
/// `protected` in them (also those not made yet), with the directories `anchored` kept from
/// being renamed; the network if `network`. `hidden` stays hidden in all of them.
pub(super) struct Closed<'a> {
    pub writable: Vec<PathBuf>,
    pub protected: Vec<PathBuf>,
    pub anchored: Vec<PathBuf>,
    pub network: bool,
    pub hidden: Hiding<'a>,
}

/// The files and directories a profile hides, and what it re-opens in them (`allowRead`), each
/// marked writable or not.
#[derive(Default)]
pub(super) struct Hiding<'a> {
    pub files: Vec<&'a PathBuf>,
    pub directories: Vec<&'a PathBuf>,
    pub reopened: Vec<(&'a PathBuf, bool)>,
}

/// `sandbox-exec` with the closed profile `closed`, up to the program to run, in `root`.
pub(super) fn closed(root: &Path, closed: Closed) -> Command {
    let mut profile = Profile::default();
    profile.text.push_str(BASE);
    profile.text.push_str(SERVICES);
    for writable in &closed.writable {
        let mut parts = vec![profile.path("subpath", writable)];
        for kept in closed
            .protected
            .iter()
            .filter(|kept| kept.starts_with(writable))
        {
            // `subpath` alone would still let the protected directory itself be made.
            parts.push(format!("(require-not {})", profile.path("literal", kept)));
            parts.push(format!("(require-not {})", profile.path("subpath", kept)));
        }
        profile.rule(&format!(
            "(allow file-write* (require-all {}))",
            parts.join(" ")
        ));
    }
    if closed.network {
        profile.text.push_str(NETWORK);
    }
    profile.hide(&closed.hidden, &closed.protected);
    for directory in &closed.anchored {
        profile.anchor(directory);
    }
    profile.text.push_str(CLOSED);
    profile.command(root)
}

/// `sandbox-exec` letting everything through but `hidden`, up to the program to run, in `root`.
pub(super) fn open(root: &Path, hidden: Hiding, network: bool) -> Command {
    let mut profile = Profile::default();
    profile.rule("(version 1)\n(allow default)");
    if !network {
        // As Linux hides `/run`'s sockets: the system's services (LaunchServices' `open URL`,
        // launchd's `launchctl submit`, `nsurlsessiond`) would reach the network for them.
        profile.rule("(deny network*)\n(deny mach-lookup)\n(deny lsopen job-creation)");
        profile.text.push_str(SERVICES);
    }
    profile.hide(&hidden, &[]);
    profile.command(root)
}

/// The directories a closed profile's commands write their temporary files in, by their real
/// paths: `/tmp`, `/var/tmp` and the user's `TMPDIR`, shared with everything else, as Codex
/// leaves them writable, where bubblewrap gives each agent a `/tmp` of its own.
pub(super) fn temporary() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = ["/tmp".into(), "/var/tmp".into(), std::env::temp_dir()]
        .iter()
        .filter_map(|path| std::fs::canonicalize(path).ok())
        .collect();
    found.sort();
    found.dedup();
    found
}

#[cfg(test)]
mod tests;
