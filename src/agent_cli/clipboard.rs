//! The desktop's clipboard as Scramjet uses it. Copying: with `pbcopy` on macOS, else with a
//! PowerShell kept running on Windows and under WSL (`powershell.rs`) outside a remote session,
//! then the Wayland compositor itself (`wayland.rs`) or `wl-copy` under Wayland, then the X server
//! itself (`x11.rs`), `xclip` or `xsel`; else through the terminal with OSC 52. In a remote session
//! OSC 52 alone, as the desktop there is reached back over the network (a forwarded X display
//! took over a second a copy); the desktop's routes only for text too long for it. Pasting: with that PowerShell, `pbpaste` on macOS, else from the Wayland compositor
//! itself, then from the X server itself, then with `wl-paste`, `xclip` or `xsel`;
//! never in a remote session, whose clipboard is the terminal's. When no route reads it, the first
//! failure names the key that pastes through the terminal itself.
//! An image is pasted as Scramjet pastes it, as the path of a file it is saved to; on macOS as PNG
//! through `osascript`, as Claude Code reads it.

use std::{
    env,
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::Path,
    process::{self, Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant, SystemTime},
};

mod powershell;
#[cfg(all(unix, not(target_os = "macos")))]
mod wayland;
/// Wayland is looked for on Linux and the BSDs only.
#[cfg(not(all(unix, not(target_os = "macos"))))]
mod wayland {
    pub(super) const SERVE: &str = "__wayland-selection-owner";
    const NONE: &str = "no Wayland clipboard here";
    pub(super) fn copy(_text: &str) -> Result<(), String> {
        Err(NONE.into())
    }
    pub(super) fn serve() -> Result<(), String> {
        Err(NONE.into())
    }
    pub(super) fn text(_max: usize) -> Result<Option<String>, String> {
        Err(NONE.into())
    }
    pub(super) fn image(_max: usize) -> Result<Option<(Vec<u8>, &'static str)>, String> {
        Err(NONE.into())
    }
}
#[cfg(unix)]
mod x11;
/// No X server is looked for on Windows.
#[cfg(not(unix))]
mod x11 {
    pub(super) const SERVE: &str = "__x11-selection-owner";
    const NONE: &str = "no X11 clipboard on Windows";
    pub(super) fn copy(_text: &str) -> Result<(), String> {
        Err(NONE.into())
    }
    pub(super) fn serve(_selection: &str) -> Result<(), String> {
        Err(NONE.into())
    }
    pub(super) fn text(_max: usize) -> Result<Option<String>, String> {
        Err(NONE.into())
    }
    pub(super) fn image(_max: usize) -> Result<Option<(Vec<u8>, &'static str)>, String> {
        Err(NONE.into())
    }
}

/// How long a clipboard tool may take, as Scramjet's.
const TIMEOUT: Duration = Duration::from_secs(5);
/// The longest OSC 52 payload sent, as Scramjet's: longer ones can upset a terminal.
const OSC52_MAX: usize = 100_000;
/// The most text a paste takes, as Scramjet's.
const PASTE_MAX: usize = 10 * 1024 * 1024;
/// The most image bytes a paste takes, as Scramjet's.
const IMAGE_MAX: usize = 50 * 1024 * 1024;
/// The image types taken, in Scramjet's order of preference, with the extension each is saved
/// with: those `read` sends to the model.
const IMAGE_TYPES: [(&str, &str); 4] = [
    ("image/png", "png"),
    ("image/jpeg", "jpg"),
    ("image/webp", "webp"),
    ("image/gif", "gif"),
];

/// Whether a failed paste has named the terminal's own paste key in this run.
static KEY_NAMED: AtomicBool = AtomicBool::new(false);

/// Runs the command line's `command` if it is the clipboard's own: scramjet-rs started again to
/// own a copy (`x11::copy`, `wayland::copy`).
pub(super) fn run(command: &str, arguments: &[String]) -> Option<Result<(), String>> {
    match (command, arguments) {
        (x11::SERVE, [selection]) => Some(x11::serve(selection)),
        (wayland::SERVE, []) => Some(wayland::serve()),
        _ => None,
    }
}

/// Copies `text`. `Ok(Some(sequence))`: write `sequence` to the terminal, which copies it; never
/// without a `terminal` to write it to.
pub(super) fn copy(text: &str, terminal: bool) -> Result<Option<String>, String> {
    copied(text, terminal, remote(), directly)
}

/// `copy`, in a session `remote` or not, with `directly` the desktop's routes.
fn copied(
    text: &str,
    terminal: bool,
    remote: bool,
    directly: impl FnOnce(&str) -> bool,
) -> Result<Option<String>, String> {
    let sequence = osc52(text).filter(|_| terminal);
    if remote && sequence.is_some() {
        return Ok(sequence);
    }
    match (directly(text), sequence) {
        (true, _) => Ok(None),
        (false, Some(sequence)) => Ok(Some(sequence)),
        (false, None) => Err("Failed to copy to clipboard".to_owned()),
    }
}

/// On Windows and under WSL, starts what reads and writes Windows' clipboard, for the first paste or copy not to
/// wait for it.
pub(super) fn warm() {
    if windows(set) && !remote() {
        powershell::warm();
    }
}

/// The text on the clipboard: on Windows and under WSL Windows', else read with the first of the platform's
/// tools that succeeds.
pub(super) fn paste() -> Result<String, String> {
    let failed = |why: String| unreadable(why, &KEY_NAMED);
    if remote() {
        return Err(failed(
            "Remote sessions paste only through the terminal".to_owned(),
        ));
    }
    if windows(set) {
        return match powershell::read("text", PASTE_MAX) {
            Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
            Err(error) => Err(failed(format!("Cannot read clipboard text ({error})"))),
        };
    }
    let built_in = [
        (wayland(set), wayland::text as fn(usize) -> _),
        (x11(set), x11::text),
    ];
    let built_in = match first(built_in.map(|(on, read)| (on, move || read(PASTE_MAX)))) {
        Ok(text) => return Ok(text),
        Err(outcome) => outcome,
    };
    let mut tools = readers(set).into_iter();
    if let Some(text) = tools.find_map(|(program, arguments)| read(program, arguments)) {
        return Ok(text);
    }
    Err(match built_in {
        Some(Ok(())) => "No text on the clipboard".to_owned(),
        Some(Err(error)) => failed(format!("Cannot read clipboard text ({error})")),
        None => failed("Cannot read clipboard text".to_owned()),
    })
}

/// What the first of the built-in `routes` that is on and reads something read; else whether one
/// found the clipboard empty (`Some(Ok(()))`), else the first one's error.
fn first<T, F: FnOnce() -> Result<Option<T>, String>>(
    routes: impl IntoIterator<Item = (bool, F)>,
) -> Result<T, Option<Result<(), String>>> {
    let mut outcome = None;
    for (_, read) in routes.into_iter().filter(|(on, _)| *on) {
        match read() {
            Ok(Some(read)) => return Ok(read),
            Ok(None) => outcome = Some(Ok(())),
            Err(error) => {
                outcome.get_or_insert(Err(error));
            }
        }
    }
    Err(outcome)
}

/// `why` no route read the clipboard's text, followed the first time (`named`) by the key that
/// pastes through the terminal itself.
fn unreadable(why: String, named: &AtomicBool) -> String {
    if named.swap(true, Ordering::Relaxed) {
        return why;
    }
    let var = |name: &str| env::var(name).unwrap_or_default();
    format!("{why}; {}", paste_key(var, remote(), cfg!(windows)))
}

/// Which key pastes through the terminal itself, as the terminal the variables (`var`) name binds
/// it by default, else as most do; a `remote` session's terminal may be a Mac's. A native
/// (`windows`) program no other terminal names runs in the Windows console, where neither Ctrl+V
/// nor Ctrl+Shift+V nor Shift+Insert pastes, but a right click does (the user, 2026-12-01).
fn paste_key(var: impl Fn(&str) -> String, remote: bool, windows: bool) -> &'static str {
    let unnamed = ["WT_SESSION", "TERM_PROGRAM", "TERM", "ConEmuPID"];
    if windows && !remote && unnamed.iter().all(|name| var(name).is_empty()) {
        "the Windows console pastes with a right click"
    } else if var("LC_TERMINAL") == "iTerm2" || var("TERM_PROGRAM") == "iTerm.app" {
        "iTerm2 pastes with Command+V"
    } else if var("TERM_PROGRAM") == "Apple_Terminal" {
        "Apple's Terminal pastes with Command+V"
    } else if !var("WT_SESSION").is_empty() {
        "Windows Terminal pastes with Ctrl+Shift+V"
    } else if !var("XTERM_VERSION").is_empty() {
        "xterm pastes only selected text, with Shift+Insert"
    } else if cfg!(target_os = "macos") && !remote {
        "paste with Command+V"
    } else if remote {
        "most terminals paste with Ctrl+Shift+V, a Mac's with Command+V"
    } else {
        "most terminals paste with Ctrl+Shift+V"
    }
}

/// Saves the clipboard's image to a new file only the user can read, for its path to be pasted.
pub(super) fn paste_image() -> Result<String, String> {
    if remote() {
        return Err("Images cannot be pasted from the clipboard in remote sessions".to_owned());
    }
    if cfg!(target_os = "macos") {
        let script = MAC_IMAGE.iter().flat_map(|line| ["-e", line]);
        let arguments: Vec<&str> = script.collect();
        return saved_by("osascript", &arguments, &env::temp_dir().to_string_lossy())?
            .ok_or_else(no_image);
    }
    let (bytes, extension) = image(set)?.ok_or_else(no_image)?;
    save(&bytes, extension, &env::temp_dir().to_string_lossy())
}

/// That the clipboard holds no image, with the key that pastes its text through the terminal.
fn no_image() -> String {
    let var = |name: &str| env::var(name).unwrap_or_default();
    format!(
        "No image on the clipboard; for text, {}",
        paste_key(var, false, cfg!(windows))
    )
}

/// The AppleScript that writes the clipboard's image as PNG, as Claude Code reads it, into the file
/// its argument names; it says `none` when the clipboard has no image.
const MAC_IMAGE: [&str; 11] = [
    "on run argv",
    "try",
    "set png to the clipboard as «class PNGf»",
    "on error",
    "return \"none\"",
    "end try",
    "set fp to open for access (POSIX file (item 1 of argv)) with write permission",
    "write png to fp",
    "close access fp",
    "return \"saved\"",
    "end run",
];

/// The path of a new PNG file in `directory` that `program`, given `arguments` and that path,
/// wrote the clipboard's image into, saying `saved`; `None` when it says `none`.
fn saved_by(program: &str, arguments: &[&str], directory: &str) -> Result<Option<String>, String> {
    let path = save(&[], "png", directory)?;
    let said = output(program, &[arguments, &[path.as_str()]].concat(), PASTE_MAX);
    let size = fs::metadata(&path).map_or(0, |metadata| metadata.len());
    let said = said.map(|said| String::from_utf8_lossy(&said).trim().to_owned());
    let saved = match said.as_deref() {
        Some("saved") if size == 0 => Ok(None),
        Some("saved") if size > IMAGE_MAX as u64 => Err(format!(
            "The clipboard's image is over {} MB",
            IMAGE_MAX >> 20
        )),
        Some("saved") => return Ok(Some(path)),
        Some("none") => Ok(None),
        _ => Err(format!(
            "Cannot read the clipboard's image ({program} failed)"
        )),
    };
    let _ = fs::remove_file(&path);
    saved
}

/// The clipboard's image, if any, and its extension, given which variables are `set`: under WSL
/// (and on Windows) Windows' as PNG, as for text; else from the X server, then with `wl-paste` under Wayland, then
/// `xclip` under X11, in a type offered among `IMAGE_TYPES`.
fn image(set: impl Fn(&str) -> bool) -> Result<Option<(Vec<u8>, &'static str)>, String> {
    let nonempty = |read: Option<(Vec<u8>, _)>| read.filter(|(bytes, _)| !bytes.is_empty());
    if windows(&set) {
        return match powershell::read("image", IMAGE_MAX) {
            Ok(png) => Ok(nonempty(Some((png, "png")))),
            Err(error) => Err(format!("Cannot read the clipboard's image ({error})")),
        };
    }
    let listed = |program: &str, arguments: &[&str]| {
        preferred(&String::from_utf8_lossy(&output(
            program, arguments, PASTE_MAX,
        )?))
    };
    let wl_paste = || {
        let (kind, extension) = listed("wl-paste", &["--list-types"])?;
        let bytes = output("wl-paste", &["--type", kind, "--no-newline"], IMAGE_MAX)?;
        Some((bytes, extension))
    };
    let xclip = || {
        let (kind, extension) =
            listed("xclip", &["-selection", "clipboard", "-t", "TARGETS", "-o"])?;
        let bytes = output(
            "xclip",
            &["-selection", "clipboard", "-t", kind, "-o"],
            IMAGE_MAX,
        )?;
        Some((bytes, extension))
    };
    let built_in = [
        (wayland(&set), wayland::image as fn(usize) -> _),
        (x11(&set), x11::image),
    ];
    let built_in = built_in.map(|(on, read)| (on, move || read(IMAGE_MAX).map(nonempty)));
    let built_in = match first(built_in) {
        Ok(image) => return Ok(Some(image)),
        Err(outcome) => outcome,
    };
    let tools = nonempty(set("WAYLAND_DISPLAY").then(wl_paste).flatten())
        .or_else(|| nonempty(set("DISPLAY").then(xclip).flatten()));
    match (tools, built_in) {
        (None, Some(Err(error))) => Err(format!("Cannot read the clipboard's image ({error})")),
        (tools, _) => Ok(tools),
    }
}

/// The first of `IMAGE_TYPES` among the types a tool lists, one a line, ignoring parameters such
/// as `;charset=`.
fn preferred(listed: &str) -> Option<(&'static str, &'static str)> {
    let base = |line: &str| line.split(';').next().unwrap_or_default().trim().to_owned();
    let listed: Vec<String> = listed.lines().map(base).collect();
    IMAGE_TYPES
        .into_iter()
        .find(|(kind, _)| listed.iter().any(|line| line.eq_ignore_ascii_case(kind)))
}

/// Writes `bytes` to a new `scramjet-clipboard-…` file in `directory`; never to one that
/// exists, which in a shared `/tmp` may be another user's.
pub(super) fn save(bytes: &[u8], extension: &str, directory: &str) -> Result<String, String> {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let name = format!("scramjet-clipboard-{}-{stamp:x}.{extension}", process::id());
    let path = Path::new(directory)
        .join(name)
        .to_string_lossy()
        .into_owned();
    let failed = |error| format!("Cannot save the image to {path}: {error}");
    let mut file = scramjet::os::private_file(OpenOptions::new().write(true).create_new(true))
        .open(&path)
        .map_err(failed)?;
    if let Err(error) = file.write_all(bytes) {
        let _ = fs::remove_file(&path);
        return Err(failed(error));
    }
    Ok(path)
}

pub(super) fn remote() -> bool {
    ["SSH_CONNECTION", "SSH_CLIENT", "MOSH_CONNECTION"]
        .into_iter()
        .any(set)
}

fn set(name: &str) -> bool {
    env::var_os(name).is_some_and(|value| !value.is_empty())
}

/// Whether the clipboard is Windows', used through PowerShell: on Windows, and under WSL.
fn windows(set: impl Fn(&str) -> bool) -> bool {
    cfg!(windows) || set("WSL_DISTRO_NAME") || set("WSL_INTEROP")
}

/// Whether the clipboard is read from a Wayland compositor: on Linux, outside WSL, with a
/// `WAYLAND_DISPLAY`.
fn wayland(set: impl Fn(&str) -> bool) -> bool {
    !cfg!(target_os = "macos") && !windows(&set) && set("WAYLAND_DISPLAY")
}

/// Whether the clipboard is read from an X server: on Linux, outside WSL, with a `DISPLAY`.
fn x11(set: impl Fn(&str) -> bool) -> bool {
    !cfg!(target_os = "macos") && !windows(&set) && set("DISPLAY")
}

/// The tools that read the clipboard outside Windows and WSL, in Scramjet's order, given which
/// variables are `set`.
fn readers(set: impl Fn(&str) -> bool) -> Vec<(&'static str, &'static [&'static str])> {
    if cfg!(target_os = "macos") {
        return vec![("pbpaste", &[])];
    }
    let mut readers: Vec<(&str, &[&str])> = Vec::new();
    if set("WAYLAND_DISPLAY") {
        readers.push(("wl-paste", &["--no-newline", "--type", "text"]));
    }
    if set("DISPLAY") {
        readers.push(("xclip", &["-selection", "clipboard", "-o"]));
        readers.push(("xsel", &["--clipboard", "--output"]));
    }
    readers
}

/// What `program` writes, if it succeeds within the time allowed and writes at most `PASTE_MAX`
/// bytes.
fn read(program: &str, arguments: &[&str]) -> Option<String> {
    output(program, arguments, PASTE_MAX).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// What `program` writes, if it succeeds within the time allowed and writes at most `max` bytes.
fn output(program: &str, arguments: &[&str], max: usize) -> Option<Vec<u8>> {
    let mut child = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let (done, output) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let read = (&mut stdout).take(max as u64 + 1).read_to_end(&mut bytes);
        let _ = done.send(read.map(|_| bytes));
    });
    let deadline = Instant::now() + TIMEOUT;
    // Read apart, so that a tool that keeps writing cannot hold the paste past its time.
    let bytes = match output.recv_timeout(TIMEOUT) {
        Ok(Ok(bytes)) if bytes.len() <= max => Some(bytes),
        _ => None,
    };
    let Some(bytes) = bytes else {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    };
    finished(&mut child, deadline).then_some(bytes)
}

/// Copies `text` to the desktop's clipboard, not through the terminal; whether it did.
fn directly(text: &str) -> bool {
    if cfg!(target_os = "macos") {
        return give("pbcopy", &[], text);
    }
    (windows(set) && !remote() && powershell::write(text).is_ok())
        || (wayland(set) && wayland::copy(text).is_ok())
        || (set("WAYLAND_DISPLAY") && give("wl-copy", &[], text))
        || x11(set) && x11::copy(text).is_ok()
        || set("DISPLAY")
            && (give("xclip", &["-selection", "clipboard"], text)
                || give("xsel", &["--clipboard", "--input"], text))
}

/// Gives `text` to `program`; whether it took it and succeeded within the time allowed.
fn give(program: &str, arguments: &[&str], text: &str) -> bool {
    let child = Command::new(program)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return false;
    };
    // Written apart, so that a tool that stops reading cannot hold the copy past its time.
    let writer = child.stdin.take().map(|mut stdin| {
        let text = text.to_owned();
        std::thread::spawn(move || stdin.write_all(text.as_bytes()).is_ok())
    });
    let succeeded = finished(&mut child, Instant::now() + TIMEOUT);
    let written = writer.is_some_and(|writer| writer.join().unwrap_or(false));
    succeeded && written
}

/// Whether `child` exits successfully before `deadline`; past it, it is killed.
fn finished(child: &mut Child, deadline: Instant) -> bool {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

/// The OSC 52 sequence that copies `text`, unless it is too long to send.
fn osc52(text: &str) -> Option<String> {
    let encoded = base64(text.as_bytes());
    (encoded.len() <= OSC52_MAX).then(|| format!("\x1b]52;c;{encoded}\x07"))
}

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let byte = |index: usize| u32::from(chunk.get(index).copied().unwrap_or(0));
        let bits = byte(0) << 16 | byte(1) << 8 | byte(2);
        for index in 0..4 {
            encoded.push(match index <= chunk.len() {
                true => char::from(DIGITS[(bits >> (18 - 6 * index) & 63) as usize]),
                false => '=',
            });
        }
    }
    encoded
}

#[cfg(test)]
mod tests;
