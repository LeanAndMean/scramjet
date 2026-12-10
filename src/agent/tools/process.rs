//! Running commands: the agent's shells and the user's `!` commands, each in a process group
//! of its own, with what they print captured and what they leave running found.
use super::{
    MAX_BYTES, MAX_LINES, Output, found,
    sandbox::{self, Hidden},
};
use std::{
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    sync::{
        Arc, Mutex, PoisonError, RwLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// Bash output kept in memory while a command runs; only the tail is shown to the model.
const CAPTURE_BYTES: usize = 4 << 20;
/// How much of a cut command's output is saved to a file, so that a runaway command cannot
/// fill the disk.
const SAVED_BYTES: u64 = 64 << 20;
/// How often a running command's output is passed on to be shown, as in Scramjet.
const OUTPUT_UPDATE: Duration = Duration::from_millis(100);
/// How much of the end of a running command's output is passed on.
pub(super) const OUTPUT_TAIL_BYTES: usize = 8 << 10;

/// The process groups of the commands running, which `end_commands` kills.
static GROUPS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// A command started in a process group of its own, which `end_commands` kills until this is
/// dropped. Drop it once the command was waited for.
pub(in crate::agent) struct Group(u32);

impl Group {
    /// `command` from `os::own_session` or `os::own_session_and_console`.
    pub(in crate::agent) fn spawn(
        command: &mut Command,
    ) -> io::Result<(std::process::Child, Self)> {
        // Held while spawning, so that none starts once `end_commands` has run.
        let mut groups = GROUPS.lock().unwrap_or_else(PoisonError::into_inner);
        let child = crate::os::spawn_session(command)?;
        crate::os::hold_group(&child);
        let group = child.id();
        groups.push(group);
        Ok((child, Self(group)))
    }

    /// As `spawn`, for a process `start` starts in a process group of its own and returns
    /// with its id.
    pub(in crate::agent) fn started<T>(
        start: impl FnOnce() -> io::Result<(T, u32)>,
    ) -> io::Result<(T, Self)> {
        let mut groups = GROUPS.lock().unwrap_or_else(PoisonError::into_inner);
        let (started, id) = start()?;
        groups.push(id);
        Ok((started, Self(id)))
    }

    pub(in crate::agent) fn kill(&self) {
        crate::os::kill_group(self.0);
    }

    pub(in crate::agent) fn terminate(&self) {
        crate::os::end_group(self.0);
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        let mut groups = GROUPS.lock().unwrap_or_else(PoisonError::into_inner);
        groups.retain(|&group| group != self.0);
        crate::os::release_group(self.0);
    }
}

/// Kills the commands running, as cancelling them does, and keeps any other from starting, for a
/// process about to exit.
pub(in crate::agent) fn end_commands() {
    let mut groups = GROUPS.lock().unwrap_or_else(PoisonError::into_inner);
    groups.drain(..).for_each(crate::os::kill_group);
    std::mem::forget(groups);
}

/// Runs `command` with bash in `root` until it ends, `cancel` is set or, if given, `timeout` passes.
/// `progress` receives the end of its output as it grows.
pub(in crate::agent) fn run_command(
    root: &Path,
    command: &str,
    timeout: Option<Duration>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&str),
) -> Result<Ran, String> {
    let mut process = Command::new(shell_program()?);
    bash_runs(&mut process, command);
    process.current_dir(root);
    run_process(process, "bash", false, timeout, cancel, progress)
}

/// The shell of the user's `!` commands on Windows, the settings' `defaultShell`; elsewhere bash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserShell {
    Bash,
    PowerShell,
    Cmd,
}

impl UserShell {
    pub const ALL: [UserShell; 3] = [UserShell::Bash, UserShell::PowerShell, UserShell::Cmd];

    /// The name the settings and the tools give it.
    pub fn name(self) -> &'static str {
        match self {
            UserShell::Bash => "bash",
            UserShell::PowerShell => "powershell",
            UserShell::Cmd => "cmd",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|shell| shell.name() == name)
    }

    /// The shell `!` commands run in: `chosen`, else bash when found, else PowerShell when found.
    pub fn used(chosen: Option<Self>) -> Self {
        chosen.unwrap_or(match found("bash") || !found("powershell") {
            true => UserShell::Bash,
            false => UserShell::PowerShell,
        })
    }
}

static USER_SHELL: RwLock<Option<UserShell>> = RwLock::new(None);

/// Sets the settings' `defaultShell` (`None`: not set).
pub fn set_user_shell(shell: Option<UserShell>) {
    *USER_SHELL.write().unwrap_or_else(|e| e.into_inner()) = shell;
}

/// Runs the user's `!` command in the shell `UserShell::used` gives (bash outside Windows),
/// without a time limit.
pub(in crate::agent) fn run_user_command(
    root: &Path,
    command: &str,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&str),
) -> Result<Ran, String> {
    let chosen = USER_SHELL.read().unwrap_or_else(|e| e.into_inner());
    match UserShell::used(chosen.filter(|_| cfg!(windows))) {
        UserShell::Bash => run_command(root, command, None, cancel, progress),
        shell => run_windows_shell(root, shell.name(), command, false, None, cancel, progress),
    }
}

/// The settings' `shellPath` and `shellCommandPrefix`, as Scramjet's: the shell that runs the
/// agent's and the user's commands, and lines run before each. Process-wide, as the settings are.
static SHELL: RwLock<(Option<PathBuf>, Option<String>)> = RwLock::new((None, None));

/// Sets the shell commands run with (`None`: bash, as `os::bash` finds it) and the lines run
/// before each command (`None` or empty: none).
pub fn set_shell(path: Option<PathBuf>, prefix: Option<String>) {
    let prefix = prefix.filter(|prefix| !prefix.trim().is_empty());
    *SHELL.write().unwrap_or_else(|e| e.into_inner()) = (path, prefix);
}

/// The shell commands run with: `shellPath` if set, refused when it is not there, as Scramjet's.
pub(in crate::agent) fn shell_program() -> Result<PathBuf, String> {
    let shell = SHELL.read().unwrap_or_else(|e| e.into_inner());
    match &shell.0 {
        Some(path) if path.is_file() => Ok(path.clone()),
        Some(path) => Err(format!(
            "the settings' shellPath {} is not a file",
            crate::os::tilde(path)
        )),
        None => crate::os::bash(),
    }
}

/// `command` after the settings' `shellCommandPrefix`, on a line of its own as in Scramjet.
fn prefixed(command: &str) -> String {
    let shell = SHELL.read().unwrap_or_else(|e| e.into_inner());
    match &shell.1 {
        Some(prefix) => format!("{prefix}\n{command}"),
        None => command.to_owned(),
    }
}

/// The variable that brings a command to bash, which unsets it before running it.
pub(in crate::agent) const COMMAND_VARIABLE: &str = "SCRAMJET_RS_COMMAND";

/// Gives `process`, bash or a sandbox about to start it, `-c` and `command` in the environment
/// rather than in its arguments, so that no process's command line holds it: a `pkill -f` or
/// `pgrep -f` with a pattern from the command would otherwise find the shell running it. Its `$0`,
/// `scramjet-bash-PID-N`, tells each command's shells apart in `ps`, and lets `pkill -f`
/// find those it left running.
pub(in crate::agent) fn bash_runs(process: &mut Command, command: &str) {
    static SHELLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let number = SHELLS.fetch_add(1, Ordering::Relaxed);
    process
        .arg("-c")
        .arg(format!(
            "eval \"unset {COMMAND_VARIABLE}; ${COMMAND_VARIABLE}\""
        ))
        .arg(format!("scramjet-bash-{}-{number}", std::process::id()))
        .env(COMMAND_VARIABLE, prefixed(command));
}

/// As `run_command`, `command` in PowerShell or cmd (`shell`), each with a console of its own set
/// to UTF-8, so that what they print reads as bash's does; `confined`: in the read-only sandbox.
pub(super) fn run_windows_shell(
    root: &Path,
    shell: &str,
    command: &str,
    confined: bool,
    timeout: Option<Duration>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&str),
) -> Result<Ran, String> {
    let start = |program: PathBuf| -> Result<Command, String> {
        if !confined {
            return Ok(Command::new(program));
        }
        #[cfg(windows)]
        {
            let mut process = sandbox::low(root)?;
            process.arg(program);
            Ok(process)
        }
        #[cfg(not(windows))]
        Err("PowerShell and cmd run confined only on Windows".to_owned())
    };
    let mut process = match shell {
        "powershell" => {
            let program = crate::os::powershell().ok_or("no PowerShell was found")?;
            let mut process = start(program)?;
            (process.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"]))
                .arg(POWERSHELL_BOOTSTRAP)
                .env(COMMAND_VARIABLE, command);
            process
        }
        _ => {
            if command.contains(['\n', '\r']) {
                return Err(
                    "cmd runs one line: join its commands with &, && or ||, or write \
                            them to a batch file and run that"
                        .into(),
                );
            }
            let mut process = start(crate::os::cmd().ok_or("no cmd.exe was found")?)?;
            cmd_runs(&mut process, command);
            process
        }
    };
    process.current_dir(root);
    let program = match confined {
        true => sandbox::PROGRAM,
        false => shell,
    };
    run_process(process, program, true, timeout, cancel, progress)
}

/// What PowerShell runs: the command from `COMMAND_VARIABLE`, after settings that make what it
/// prints and writes UTF-8, as Claude Code's, and then its exit code as Claude Code finds it.
/// Without double quotes, which Windows' quoting of arguments would change.
pub(in crate::agent) const POWERSHELL_BOOTSTRAP: &str = "$scramjetRsCommand = $env:SCRAMJET_RS_COMMAND; \
Remove-Item Env:SCRAMJET_RS_COMMAND; $ProgressPreference = 'SilentlyContinue'; \
try { $PSDefaultParameterValues['Out-File:Encoding'] = 'utf8' } catch {}; \
if ($ExecutionContext.SessionState.LanguageMode -eq 'FullLanguage') { \
try { $OutputEncoding = [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false) } catch {}; \
if ($null -ne $PSStyle) { try { $PSStyle.OutputRendering = 'PlainText' } catch {} } }; \
try { $scramjetRsCommand = [scriptblock]::Create($scramjetRsCommand + [char]10 + \
'; $scramjetRsExit = if ($null -ne $LASTEXITCODE) { $LASTEXITCODE } elseif ($?) { 0 } else { 1 }; \
exit $scramjetRsExit') } \
catch { [Console]::Error.WriteLine($_.Exception.InnerException.Message); exit 1 }; \
. $scramjetRsCommand";

/// Gives cmd `command` as typed at its prompt, in UTF-8 (`chcp 65001`) in its own console. cmd
/// reads the code page as a line starts, so a second cmd started after `chcp` runs the command,
/// from `COMMAND_VARIABLE` through delayed expansion, which the first neither expands further nor
/// parses, so that the second parses it as its own command line: its `%VARIABLES%` expand.
fn cmd_runs(process: &mut Command, command: &str) {
    let line = format!("/d /v:on /s /c \"chcp 65001 >nul & cmd /d /s /c !{COMMAND_VARIABLE}!\"");
    #[cfg(windows)]
    std::os::windows::process::CommandExt::raw_arg(process, line);
    #[cfg(not(windows))]
    process.arg(line);
    let unset = format!("set \"{COMMAND_VARIABLE}=\" & ");
    process.env(COMMAND_VARIABLE, format!("\"{unset}{command}\""));
}

/// As `run_command`, inside the read-only sandbox, on the network if `network` says so.
pub(in crate::agent) fn run_sandboxed(
    root: &Path,
    command: &str,
    hidden: &Hidden,
    network: bool,
    timeout: Option<Duration>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&str),
) -> Result<Ran, String> {
    let process = sandbox::command(root, command, hidden, network)?;
    run_process(process, sandbox::PROGRAM, false, timeout, cancel, progress)
}

/// Runs `process` until it ends, `cancel` is set or, if given, `timeout` passes, in a session of
/// its own; `own_console`: with a console of its own too (`os::own_session_and_console`).
pub(super) fn run_process(
    process: Command,
    program: &str,
    own_console: bool,
    timeout: Option<Duration>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&str),
) -> Result<Ran, String> {
    let shell = (process.get_args().last())
        .map_or_else(String::new, |last| last.to_string_lossy().into_owned());
    let (mut reader, writer) = std::io::pipe().map_err(|e| e.to_string())?;
    let (mut child, group) = {
        let mut process = match own_console {
            true => crate::os::own_session_and_console(process),
            false => crate::os::own_session(process),
        }
        .map_err(|e| format!("cannot start {program}: {e}"))?;
        process
            .stdin(Stdio::null())
            .stdout(writer.try_clone().map_err(|e| e.to_string())?)
            .stderr(writer);
        let spawned = Group::spawn(&mut process);
        // It holds the pipe's write ends, which must close for the output to end.
        drop(process);
        spawned.map_err(|e| format!("cannot start {program}: {e}"))?
    };
    let output = Arc::new(Mutex::new(Vec::new()));
    let total = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let saved = Arc::new(Mutex::new(None::<Saved>));
    let collector = {
        let (output, total, saved) = (output.clone(), total.clone(), saved.clone());
        std::thread::spawn(move || {
            let mut buffer = [0u8; 8192];
            let mut lines = 0;
            let mut tried = false;
            while let Ok(n) = reader.read(&mut buffer) {
                if n == 0 {
                    break;
                }
                let seen = total.fetch_add(n, Ordering::Relaxed) + n;
                lines += buffer[..n].iter().filter(|byte| **byte == b'\n').count();
                let mut output = output.lock().unwrap();
                output.extend_from_slice(&buffer[..n]);
                let mut saved = saved.lock().unwrap();
                match saved.as_mut() {
                    Some(saved) => saved.write(&buffer[..n]),
                    None if !tried && (seen > MAX_BYTES || lines > MAX_LINES) => {
                        // Until now everything read is still in `output`.
                        *saved = Saved::create(&output);
                        tried = true;
                    }
                    None => {}
                }
                drop(saved);
                if output.len() > CAPTURE_BYTES {
                    let excess = output.len() - CAPTURE_BYTES / 2;
                    output.drain(..excess);
                }
            }
        })
    };
    let started = Instant::now();
    let mut stopped = None;
    let mut running = Vec::new();
    let mut reported = (0, started);
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        let seen = total.load(Ordering::Relaxed);
        if seen != reported.0 && reported.1.elapsed() >= OUTPUT_UPDATE {
            reported = (seen, Instant::now());
            let tail = output_tail(&output.lock().unwrap());
            progress(&tail);
        }
        if cancel.load(Ordering::Relaxed) {
            stopped = Some("cancelled by the user");
        } else if timeout.is_some_and(|timeout| started.elapsed() > timeout) {
            stopped = Some("timed out");
        }
        if stopped == Some("timed out") {
            running = still_running(group.0, &shell);
        }
        if stopped.is_some() {
            group.kill();
            break child.wait().map_err(|e| e.to_string())?;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    // Background processes may keep the pipe open; don't wait for them indefinitely.
    let deadline = Instant::now() + Duration::from_secs(2);
    while !collector.is_finished() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    let left = stopped.is_none().then(|| left_running(group.0)).flatten();
    let bytes = output.lock().unwrap().clone();
    let (mut text, truncated) = tail(&String::from_utf8_lossy(&bytes));
    let saved = saved.lock().unwrap().take();
    if truncated || total.load(Ordering::Relaxed) > bytes.len() {
        let whole = saved.map_or_else(String::new, |saved| {
            saved.said(total.load(Ordering::Relaxed))
        });
        text = format!(
            "[Output truncated to the last {} lines/{}KB of {} bytes{whole}]\n{text}",
            MAX_LINES,
            MAX_BYTES / 1024,
            total.load(Ordering::Relaxed)
        );
    } else if let Some(saved) = saved {
        let _ = std::fs::remove_file(&saved.path);
    }
    Ok(Ran {
        output: text,
        stopped,
        status,
        elapsed: started.elapsed(),
        left,
        running,
    })
}

const LISTED: usize = 20;

/// Shortens a listed command line to 200 characters.
#[cfg(unix)]
fn command_line(args: &str) -> String {
    let args = args.trim();
    match args.char_indices().nth(200) {
        Some((at, _)) => format!("{}…", &args[..at]),
        None => args.to_owned(),
    }
}

/// The command lines of what the process `leader` started that still run, itself included,
/// parents first, then what else runs in its process group (orphans adopted by init); those ending
/// with `shell`, the last argument the leader was started with (bash's `scramjet-bash-…` name,
/// which its forks and the sandbox around it share), and a fork with its parent's command line
/// are left out.
#[cfg(unix)]
fn still_running(leader: u32, shell: &str) -> Vec<String> {
    let listed = Command::new("ps")
        .args([
            "-ww", "-A", "-o", "pid=", "-o", "ppid=", "-o", "pgid=", "-o", "args=",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|listed| String::from_utf8_lossy(&listed.stdout).into_owned())
        .unwrap_or_default();
    let processes: Vec<(u32, u32, u32, &str)> = listed
        .lines()
        .filter_map(|line| {
            let (pid, rest) = line.trim_start().split_once(char::is_whitespace)?;
            let (ppid, rest) = rest.trim_start().split_once(char::is_whitespace)?;
            let (pgid, args) = rest.trim_start().split_once(char::is_whitespace)?;
            let pgid = pgid.parse().ok()?;
            Some((pid.parse().ok()?, ppid.parse().ok()?, pgid, args.trim()))
        })
        .collect();
    let args_of = |pid: u32| processes.iter().find(|p| p.0 == pid).map(|p| p.3);
    let the_shell = |args: &str| !shell.is_empty() && args.ends_with(shell);
    let mut running = Vec::new();
    let mut seen = Vec::new();
    let mut next = vec![(leader, None)];
    while let Some((pid, parent_args)) = next.pop() {
        let Some(args) = args_of(pid) else {
            continue;
        };
        seen.push(pid);
        if !the_shell(args) && Some(args) != parent_args {
            running.push(command_line(args));
        }
        let children = processes.iter().filter(|p| p.1 == pid);
        next.extend(children.rev().map(|p| (p.0, Some(args))));
    }
    let orphans = (processes.iter()).filter(|p| p.2 == leader && !seen.contains(&p.0));
    running.extend(
        orphans
            .filter(|p| !the_shell(p.3))
            .map(|p| command_line(p.3)),
    );
    running
}

/// The programs still running in the job of the command that led it.
#[cfg(windows)]
fn still_running(group: u32, _shell: &str) -> Vec<String> {
    crate::os::group_left(group)
        .unwrap_or_default()
        .into_iter()
        .map(|(_, program)| program)
        .collect()
}

/// What still runs in process group `group` after the command that led it ended: the group, and
/// each process's id and command line.
#[cfg(unix)]
pub(super) fn left_running(group: u32) -> Option<String> {
    let pid = rustix::process::Pid::from_raw(i32::try_from(group).ok()?)?;
    if rustix::process::test_kill_process_group(pid) == Err(rustix::io::Errno::SRCH) {
        return None;
    }
    let listed = Command::new("ps")
        .args(["-A", "-o", "pid=", "-o", "pgid=", "-o", "args="])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|listed| String::from_utf8_lossy(&listed.stdout).into_owned())
        .unwrap_or_default();
    let group_text = group.to_string();
    let processes: Vec<String> = listed
        .lines()
        .filter_map(|line| {
            let (pid, rest) = line.trim_start().split_once(char::is_whitespace)?;
            let (pgid, args) = rest.trim_start().split_once(char::is_whitespace)?;
            (pgid == group_text).then(|| format!("{pid} {}", command_line(args)))
        })
        .collect();
    let mut text = format!(
        "Processes it started still run in its process group {group}; \
         `kill -- -{group}` stops them all"
    );
    if !processes.is_empty() {
        text += ":";
    }
    for process in processes.iter().take(LISTED) {
        text += &format!("\n{process}");
    }
    if processes.len() > LISTED {
        text += &format!("\n… and {} more", processes.len() - LISTED);
    }
    Some(text)
}

/// What still runs in the job of the command that led it after it ended: each process's id and
/// program.
#[cfg(windows)]
pub(super) fn left_running(group: u32) -> Option<String> {
    let processes = crate::os::group_left(group).filter(|left| !left.is_empty())?;
    let mut text = "Processes it started still run; `taskkill /F /PID PID` stops one \
                    (`taskkill //F //PID PID` in Git Bash):"
        .to_owned();
    for (pid, program) in processes.iter().take(LISTED) {
        text += &format!("\n{pid} {program}");
    }
    if processes.len() > LISTED {
        text += &format!("\n… and {} more", processes.len() - LISTED);
    }
    Some(text)
}

/// A command that has ended: the end of its output, with a note when earlier output was left out,
/// and how it ended.
/// The file a command's output is saved to once it is too long to show whole.
struct Saved {
    path: PathBuf,
    file: std::fs::File,
    written: u64,
    /// Whether a write failed, leaving the file short.
    short: bool,
}

impl Saved {
    /// A new file in the temporary directory holding `start`; none when it cannot be written.
    fn create(start: &[u8]) -> Option<Self> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("scramjet-output-{}-{number}.log", std::process::id());
        let path = std::env::temp_dir().join(name);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let file = options.open(&path).ok()?;
        let mut saved = Self {
            path,
            file,
            written: 0,
            short: false,
        };
        saved.write(start);
        if saved.short {
            let _ = std::fs::remove_file(&saved.path);
            return None;
        }
        Some(saved)
    }

    fn write(&mut self, bytes: &[u8]) {
        let room = SAVED_BYTES.saturating_sub(self.written) as usize;
        let bytes = &bytes[..bytes.len().min(room)];
        if self.short || bytes.is_empty() {
            return;
        }
        match std::io::Write::write_all(&mut self.file, bytes) {
            Ok(()) => self.written += bytes.len() as u64,
            Err(_) => self.short = true,
        }
    }

    /// What the truncation note says of the file, of a command that wrote `total` bytes.
    fn said(&self, total: usize) -> String {
        let path = self.path.display();
        match self.written < total as u64 {
            true => format!("; its first {} bytes are in {path}", self.written),
            false => format!("; all of it is in {path}"),
        }
    }
}

/// What a command that printed nothing gives the model.
pub(in crate::agent) const NO_OUTPUT: &str = "(no output)";

pub(in crate::agent) struct Ran {
    output: String,
    /// Why it was stopped before it ended: `cancelled by the user` or `timed out`.
    stopped: Option<&'static str>,
    status: ExitStatus,
    elapsed: Duration,
    /// What it started that still runs after it ended (`left_running`).
    left: Option<String>,
    /// What still ran when it timed out (`still_running`).
    running: Vec<String>,
}

impl Ran {
    /// As in Scramjet, a command that succeeds returns just its output; any other ending is a
    /// failure with its reason after the output.
    pub fn tool_output(&self) -> Output {
        let ending = match (self.stopped, self.status.code()) {
            (Some(reason), _) => {
                let mut ending = format!("Command {reason} after {}s", self.elapsed.as_secs());
                if !self.running.is_empty() {
                    ending += "; these still ran and were stopped:";
                }
                for program in self.running.iter().take(LISTED) {
                    ending += &format!("\n{program}");
                }
                if self.running.len() > LISTED {
                    ending += &format!("\n… and {} more", self.running.len() - LISTED);
                }
                ending
            }
            (None, Some(0)) => {
                let mut text = if self.output.is_empty() {
                    NO_OUTPUT.into()
                } else {
                    self.output.clone()
                };
                if let Some(left) = &self.left {
                    text = format!("{}\n\n{left}", text.trim_end_matches('\n'));
                }
                return Output {
                    text,
                    detail: None,
                    failed: false,
                    images: Vec::new(),
                };
            }
            (None, Some(code)) => format!("Command exited with code {code}"),
            (None, None) => format!("Command terminated ({})", self.status),
        };
        let mut text = match self.output.trim_end_matches('\n') {
            "" => ending,
            output => format!("{output}\n\n{ending}"),
        };
        if let Some(left) = &self.left {
            text = format!("{text}\n\n{left}");
        }
        Output {
            text,
            detail: None,
            failed: true,
            images: Vec::new(),
        }
    }

    /// As Scramjet's text for a `!` command: what it ran, its output without escape sequences,
    /// and how it ended.
    pub fn message(&self, command: &str) -> String {
        let mut text = format!("Ran `{command}`\n");
        let output: Vec<String> = self.output.split('\n').map(terminal_line).collect();
        match output.join("\n").trim_end_matches('\n') {
            "" => text += NO_OUTPUT,
            output => text += &format!("```\n{output}\n```"),
        }
        if self.stopped.is_some() {
            text += "\n\n(command cancelled)";
        } else if let Some(code) = self.status.code().filter(|code| *code != 0) {
            text += &format!("\n\nCommand exited with code {code}");
        }
        if let Some(left) = &self.left {
            text += &format!("\n\n{left}");
        }
        text
    }
}

/// A line of output as a terminal shows it: only the text after its last carriage return, without
/// escape sequences or control characters other than tabs.
pub fn terminal_line(line: &str) -> String {
    let line = line
        .split('\r')
        .rfind(|part| !part.is_empty())
        .unwrap_or("");
    let mut text = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\t' => text.push(c),
            '\x1b' => match chars.next() {
                Some('[') => {
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    while let Some(c) = chars.next() {
                        if c == '\x07' || (c == '\x1b' && chars.next().is_some()) {
                            break;
                        }
                    }
                }
                // Intermediate bytes, then one final byte, such as `ESC ( B` from `tput sgr0`.
                Some(' '..='/') => {
                    for c in chars.by_ref() {
                        if !(' '..='/').contains(&c) {
                            break;
                        }
                    }
                }
                _ => {}
            },
            c if c.is_control() => {}
            c => text.push(c),
        }
    }
    text
}

/// The end of a running command's output, from the start of a line where it is cut.
pub(super) fn output_tail(bytes: &[u8]) -> String {
    let start = bytes.len().saturating_sub(OUTPUT_TAIL_BYTES);
    let text = String::from_utf8_lossy(&bytes[start..]);
    match text.split_once('\n') {
        Some((_, rest)) if start > 0 => rest.to_owned(),
        _ => text.into_owned(),
    }
}

/// Keeps the last `MAX_LINES` lines, then at most the last `MAX_BYTES` bytes.
fn tail(text: &str) -> (String, bool) {
    let body = text.strip_suffix('\n').unwrap_or(text);
    let mut start = body
        .rmatch_indices('\n')
        .nth(MAX_LINES - 1)
        .map_or(0, |(index, _)| index + 1)
        .max(text.len().saturating_sub(MAX_BYTES));
    while !text.is_char_boundary(start) {
        start += 1;
    }
    (text[start..].to_owned(), start > 0)
}
