//! `scramjet update self`: the newest release of the public `LeanAndMean/scramjet` replaces
//! this program, downloaded over HTTPS. The archive is checked against the release's
//! `SHA256SUMS` and the program in it must run and say the release's version before it is
//! renamed into place. A package's programs from a private repository's releases come through
//! `gh` (`download`), run as a program, so its token is never read here.
use flate2::read::GzDecoder;
use semver::Version;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    ffi::OsStr,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
    thread::JoinHandle,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const REPOSITORY: &str = "LeanAndMean/scramjet";
const RELEASES: &str = "https://api.github.com/repos/LeanAndMean/scramjet/releases?per_page=100";
const PROGRAM: &str = if cfg!(windows) {
    "scramjet.exe"
} else {
    "scramjet"
};

const CHECK_EVERY: u64 = 24 * 60 * 60;

/// `SCRAMJET_RELEASES` names another release list, for tests and rehearsals.
fn releases() -> String {
    std::env::var("SCRAMJET_RELEASES").unwrap_or_else(|_| RELEASES.to_owned())
}

/// Whether another user installed `program` for this one, so that it is updated as they did.
fn managed(program: &Path) -> bool {
    #[cfg(unix)]
    return super::writable::managed(program);
    #[cfg(not(unix))]
    {
        let _ = program;
        false
    }
}

/// What the notice of a newer release says to do about it.
fn advice() -> String {
    let program = std::env::current_exe().ok();
    match scramjet::agent::update_hint() {
        Some(hint) => hint,
        None if program.as_deref().is_some_and(managed) => {
            "update it as it was installed".to_owned()
        }
        None => "`scramjet update self` installs it".to_owned(),
    }
}

/// What the full screen's start says of a newer release, from what the last check found in
/// `version.json` (state directory), and a check in the background when that one is a day old,
/// unless `SCRAMJET_OFFLINE` is set. Its finding shows at the next start, as Codex's.
pub(super) fn start_check() -> Option<String> {
    if scramjet::agent::offline() {
        return None;
    }
    let file = scramjet::agent::state_directory()
        .ok()?
        .join("version.json");
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    start_check_in(
        &file,
        &releases(),
        env!("CARGO_PKG_VERSION"),
        now,
        &advice(),
    )
    .0
}

fn start_check_in(
    file: &Path,
    releases: &str,
    current: &str,
    now: u64,
    advice: &str,
) -> (Option<String>, Option<JoinHandle<()>>) {
    let last: Value = fs::read(file)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let due = match last["checked"].as_u64() {
        Some(checked) => checked > now || now - checked >= CHECK_EVERY,
        None => true,
    };
    let check = due.then(|| {
        let (file, releases) = (file.to_owned(), releases.to_owned());
        let latest = last["latest"].clone();
        std::thread::spawn(move || check(&file, &releases, now, latest))
    });
    let newer = || {
        let latest = Version::parse(last["latest"].as_str()?).ok()?;
        let running = Version::parse(current).ok()?;
        latest
            .cmp_precedence(&running)
            .is_gt()
            .then(|| format!("Update available: scramjet {latest} (this is {current}); {advice}"))
    };
    (newer(), check)
}

/// Records the newest release's version; a failed check keeps the version found before and
/// says why, so that it is tried again a day later rather than at each start.
fn check(file: &Path, releases: &str, now: u64, before: Value) {
    let found = listed(releases, Duration::from_secs(10))
        .map(|listed| newest(&listed).map(|(version, _)| version.to_string()));
    let record = match found {
        Ok(latest) => serde_json::json!({"checked": now, "latest": latest}),
        Err(error) => serde_json::json!({"checked": now, "latest": before, "error": error}),
    };
    let _ = scramjet::agent::write_replacing(file, &format!("{record:#}\n"));
}

/// Replaces the program with the newest release when it is newer, or whatever it is if `force`;
/// says how it is updated instead when `SCRAMJET_UPDATE_HINT` says, or another user installed it.
pub(super) fn update_self(force: bool) -> Result<(), String> {
    let program =
        std::env::current_exe().map_err(|error| format!("cannot find this program: {error}"))?;
    let current = env!("CARGO_PKG_VERSION");
    if let Some(hint) = scramjet::agent::update_hint() {
        outln!("This scramjet ({current}) is updated another way here: {hint}");
        return Ok(());
    }
    if managed(&program) {
        let directory = program.parent().unwrap_or(&program);
        outln!(
            "This scramjet ({current}) is managed: {} is another user's, so it is updated as it \
             was installed (or install your own into ~/.local/bin, see install.sh)",
            scramjet::os::tilde(directory)
        );
        return Ok(());
    }
    #[cfg(unix)]
    super::writable::program(&program)?;
    let releases = releases();
    outln!(
        "{}",
        replace(&releases, &program, current, std::env::consts::ARCH, force)?
    );
    Ok(())
}

/// The release archive of `program` for `version` on this platform, as `scripts/package.sh`
/// names scramjet's.
pub(super) fn archive_name(program: &str, version: &str, arch: &str) -> String {
    format!("{program}-{version}-{arch}-{}.tar.gz", std::env::consts::OS)
}

fn get(what: &str, url: &str, limit: usize, timeout: Duration) -> Result<Vec<u8>, String> {
    let agent = concat!("scramjet/", env!("CARGO_PKG_VERSION"));
    let headers = [
        ("User-Agent", agent),
        ("Accept", "application/vnd.github+json"),
    ];
    scramjet::agent::download(what, url, &headers, limit, timeout)
}

fn replace(
    releases: &str,
    program: &Path,
    current: &str,
    arch: &str,
    force: bool,
) -> Result<String, String> {
    let running =
        Version::parse(current).map_err(|error| format!("this version {current:?}: {error}"))?;
    let listed = listed(releases, Duration::from_secs(30))?;
    let Some((newest, release)) = newest(&listed) else {
        return Ok(format!(
            "scramjet {current} is up to date ({REPOSITORY} has no release)"
        ));
    };
    let tag = release["tag_name"].as_str().unwrap_or_default();
    if !force && newest.cmp_precedence(&running).is_le() {
        return Ok(format!(
            "scramjet {current} is up to date (newest release {tag})"
        ));
    }
    let latest = newest.to_string();
    let name = archive_name("scramjet", &latest, arch);
    let asset = |file: &str| {
        let assets = release["assets"].as_array().into_iter().flatten();
        let mut found = assets.filter(|asset| asset["name"] == file);
        found.find_map(|asset| asset["browser_download_url"].as_str())
    };
    let Some(url) = asset(&name) else {
        return Err(format!(
            "release {tag} of {REPOSITORY} has no {name} for this platform"
        ));
    };
    let sums = asset("SHA256SUMS")
        .ok_or_else(|| format!("release {tag} has no SHA256SUMS; nothing was replaced"))?;
    let sums = get(
        &format!("SHA256SUMS of release {tag}"),
        sums,
        1 << 20,
        Duration::from_secs(30),
    )?;
    let archive = get(
        &format!("{name} of release {tag}"),
        url,
        256 << 20,
        Duration::from_secs(600),
    )?;
    checked(&String::from_utf8_lossy(&sums), &archive, &name, tag)?;
    let bytes = unpacked(&archive, PROGRAM)
        .ok_or_else(|| format!("{name} holds no {PROGRAM}; nothing was replaced"))?;
    let new = program.with_file_name(format!(".{PROGRAM}.new-{}", std::process::id()));
    let result = write_program(&new, &bytes)
        .map_err(|error| format!("cannot write {}: {error}", new.display()))
        .and_then(|()| check_version(&new, &latest))
        .and_then(|()| swap(&new, program));
    if result.is_err() {
        let _ = fs::remove_file(&new);
    }
    result?;
    Ok(format!(
        "Updated scramjet: {current}..{latest} ({}); What's new opens at its next start",
        program.display()
    ))
}

/// The release list at `releases`, with the release its `latest` names: GitHub's list has gone on
/// naming an older release as newest for minutes after `latest` named the new one. `latest`
/// failing, as it does while every release is a prerelease, leaves the list as it is.
fn listed(releases: &str, timeout: Duration) -> Result<Value, String> {
    let what = format!("{REPOSITORY}'s release list");
    let listed = get(&what, releases, 16 << 20, timeout)?;
    let mut listed: Value =
        serde_json::from_slice(&listed).map_err(|error| format!("{what} is not JSON: {error}"))?;
    let url = format!("{}/latest", releases.split('?').next().unwrap_or(releases));
    let latest = get(
        &format!("{REPOSITORY}'s latest release"),
        &url,
        1 << 20,
        timeout,
    );
    if let Some(latest) = latest
        .ok()
        .and_then(|latest| serde_json::from_slice(&latest).ok())
        && let Some(listed) = listed.as_array_mut()
    {
        listed.push(latest);
    }
    Ok(listed)
}

/// The newest of the `listed` releases with its version, prereleases included: the alphas before
/// the stable 2.449.0 are prereleases.
fn newest(listed: &Value) -> Option<(Version, &Value)> {
    let releases = listed
        .as_array()?
        .iter()
        .filter(|release| release["draft"] != true);
    let versions = releases.filter_map(|release| {
        let tag = release["tag_name"].as_str()?;
        Some((
            Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()?,
            release,
        ))
    });
    versions.max_by(|a, b| a.0.cmp_precedence(&b.0))
}

/// Fails unless `archive`'s SHA-256 is the one `sums` lists for `name`.
fn checked(sums: &str, archive: &[u8], name: &str, tag: &str) -> Result<(), String> {
    let expected = sums
        .lines()
        .find_map(|line| {
            let (hash, file) = line.split_once(char::is_whitespace)?;
            (file.trim_start().trim_start_matches('*') == name).then(|| hash.to_ascii_lowercase())
        })
        .ok_or_else(|| format!("SHA256SUMS of release {tag} does not list {name}"))?;
    let actual: String = Sha256::digest(archive)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    match actual == expected {
        true => Ok(()),
        false => Err(format!(
            "{name} does not match its checksum in SHA256SUMS; nothing was replaced"
        )),
    }
}

/// The archive `name` of `repository`'s release `tag`, downloaded through `gh` and checked
/// against the release's `SHA256SUMS`.
pub(super) fn download(
    gh: &Path,
    repository: &str,
    tag: &str,
    name: &str,
) -> Result<Vec<u8>, String> {
    let assets = [
        "release",
        "view",
        tag,
        "--repo",
        repository,
        "--json",
        "assets",
        "--jq",
        ".assets[].name",
    ];
    let assets = run_gh(gh, repository, assets)?;
    if !assets.lines().any(|asset| asset.trim() == name) {
        return Err(format!(
            "release {tag} of {repository} has no {name} for this platform"
        ));
    }
    let scratch = Scratch::new()?;
    let download = [
        OsStr::new("release"),
        OsStr::new("download"),
        OsStr::new(tag),
        OsStr::new("--repo"),
        OsStr::new(repository),
        OsStr::new("--pattern"),
        OsStr::new(name),
        OsStr::new("--pattern"),
        OsStr::new("SHA256SUMS"),
        OsStr::new("--dir"),
        scratch.0.as_os_str(),
    ];
    run_gh(gh, repository, download)?;
    let read = |file: &str| {
        fs::read(scratch.0.join(file))
            .map_err(|error| format!("{file} of release {tag} did not download: {error}"))
    };
    let sums = String::from_utf8_lossy(&read("SHA256SUMS")?).into_owned();
    let archive = read(name)?;
    checked(&sums, &archive, name, tag)?;
    Ok(archive)
}

fn run_gh<I: IntoIterator<Item = S>, S: AsRef<OsStr>>(
    gh: &Path,
    repository: &str,
    args: I,
) -> Result<String, String> {
    let args: Vec<S> = args.into_iter().collect();
    let what = args
        .iter()
        .take(2)
        .map(|arg| arg.as_ref().to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ");
    let output = Command::new(gh).args(&args).stdin(Stdio::null()).output();
    match output {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Err(format!(
            "GitHub's CLI, `gh`, is not installed, and downloads from {repository}'s releases go \
             through it while it is private: install it (https://cli.github.com), then run \
             `gh auth login` with an account that can read {repository}"
        )),
        Err(error) => Err(format!("gh: {error}")),
        Ok(output) if !output.status.success() => Err(gh_failed(gh, repository, &what, &output)),
        Ok(output) => Ok(String::from_utf8_lossy(&output.stdout).into_owned()),
    }
}

/// Why `gh` failed on `repository`, with the step that fixes it: not signed in, or signed in to
/// an account that cannot read it; else what `gh` said.
fn gh_failed(gh: &Path, repository: &str, what: &str, failed: &Output) -> String {
    let said = |output: &Output| String::from_utf8_lossy(&output.stderr).into_owned();
    // gh exits with 4 when it has no login; a token no longer valid answers 401.
    let signed_out = |output: &Output| {
        let said = said(output);
        output.status.code() == Some(4)
            || said.contains("HTTP 401")
            || said.contains("401 Unauthorized")
    };
    let ask = |args: &[&str]| {
        Command::new(gh)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .ok()
    };
    let user = match signed_out(failed) {
        true => None,
        false => ask(&["api", "user", "--jq", ".login"]),
    };
    if signed_out(failed) || user.as_ref().is_some_and(signed_out) {
        return format!(
            "`gh` is not signed in to GitHub: run `gh auth login`, with an account that can read \
             {repository}"
        );
    }
    if let Some(user) = user.filter(|user| user.status.success()) {
        let login = String::from_utf8_lossy(&user.stdout).trim().to_owned();
        let read = ask(&["api", &format!("repos/{repository}"), "--silent"]);
        if read.is_some_and(|read| !read.status.success() && said(&read).contains("HTTP 404")) {
            return format!(
                "`gh` is signed in as {login}, who cannot read {repository}: run `gh auth login` \
                 with an account that can, or ask its owners for access"
            );
        }
    }
    let said = said(failed);
    match said.lines().map(str::trim).rfind(|line| !line.is_empty()) {
        Some(line) => format!("gh {what} failed: {line}"),
        None => format!("gh {what} failed ({})", failed.status),
    }
}

/// The file `name` in a gzipped tar archive, at its top or in a directory.
pub(super) fn unpacked(archive: &[u8], name: &str) -> Option<Vec<u8>> {
    let mut tar = Vec::new();
    GzDecoder::new(archive).read_to_end(&mut tar).ok()?;
    let mut rest = tar.as_slice();
    while rest.len() >= 512 && rest[..512].iter().any(|&byte| byte != 0) {
        let (header, after) = rest.split_at(512);
        let field = |range: std::ops::Range<usize>| {
            let bytes = &header[range];
            let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            String::from_utf8_lossy(&bytes[..end]).into_owned()
        };
        let size = u64::from_str_radix(field(124..136).trim(), 8).ok()? as usize;
        let path = match field(345..500) {
            prefix if prefix.is_empty() => field(0..100),
            prefix => format!("{prefix}/{}", field(0..100)),
        };
        let regular = matches!(header[156], b'0' | 0);
        let data = after.get(..size)?;
        if regular && path.rsplit('/').next() == Some(name) {
            return Some(data.to_vec());
        }
        rest = after.get(size.div_ceil(512) * 512..)?;
    }
    None
}

pub(super) fn write_program(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o755);
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn check_version(new: &Path, latest: &str) -> Result<(), String> {
    // A process another thread forks while the file is open for writing keeps it busy until it
    // execs.
    let mut tries = 0;
    let output = loop {
        let ran = Command::new(new)
            .arg("--version")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        match ran {
            Err(error) if cfg!(unix) && error.raw_os_error() == Some(26) && tries < 20 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            ran => {
                break ran.map_err(|error| {
                    format!("the downloaded program does not run here: {error}")
                })?;
            }
        }
    };
    let said = String::from_utf8_lossy(&output.stdout);
    match output.status.success() && said.trim() == latest {
        true => Ok(()),
        false => Err(format!(
            "the downloaded program says {:?} rather than {latest}; nothing was replaced",
            said.trim()
        )),
    }
}

/// Renames `new` over `program`; Windows keeps a running `.exe` from being replaced or removed,
/// not from being renamed, so it is moved aside first to a free `.old` name. Those left by
/// earlier updates are removed here once no session still runs them.
fn swap(new: &Path, program: &Path) -> Result<(), String> {
    let failed = |error: io::Error| format!("cannot replace {}: {error}", program.display());
    if cfg!(windows) {
        let name = program.file_name().unwrap_or_default().to_string_lossy();
        let aside = |n: usize| match n {
            0 => program.with_file_name(format!("{name}.old")),
            n => program.with_file_name(format!("{name}.old-{n}")),
        };
        for n in 0..100 {
            let _ = fs::remove_file(aside(n));
        }
        let old = (0..100)
            .map(aside)
            .find(|old| fs::symlink_metadata(old).is_err())
            .ok_or_else(|| {
                format!(
                    "cannot replace {}: 100 earlier copies still run",
                    program.display()
                )
            })?;
        fs::rename(program, &old).map_err(failed)?;
        if let Err(error) = fs::rename(new, program) {
            let _ = fs::rename(&old, program);
            return Err(failed(error));
        }
        return Ok(());
    }
    fs::rename(new, program).map_err(failed)
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self, String> {
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let made = MADE.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("scramjet-rs-update-{}-{made}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir(&path)
            .map_err(|error| format!("cannot make {}: {error}", path.display()))?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(all(test, unix))]
mod tests;

#[cfg(all(test, windows))]
mod windows_tests;
