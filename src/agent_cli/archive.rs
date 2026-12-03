//! Package archives (`.tar.gz`, `.tgz` or `.zip`) that `scramjet install FILE|URL` unpacks
//! into Scramjet's data folder, each in a directory of its own holding a marker that says
//! where it came from.
use flate2::read::GzDecoder;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

/// The file in an unpacked package naming the file or URL it came from.
const MARKER: &str = ".scramjet-archive";
const LIMIT: usize = 1 << 30;
const SUFFIXES: [&str; 3] = [".tar.gz", ".tgz", ".zip"];
/// Top directories that name no package: the archive's file names it.
const GENERIC: [&str; 5] = ["package", "dist", "release", "build", "out"];
/// A set's own folders: an archive holding only one of them is a set zipped flat.
const SET_PARTS: [&str; 3] = ["commands", "agents", "skills"];

/// Whether `text` names a package archive: a path or `https://` URL ending in one of the
/// archives' suffixes.
pub(super) fn named(text: &str) -> bool {
    let lower = last_part(text).to_ascii_lowercase();
    SUFFIXES.iter().any(|suffix| lower.ends_with(suffix))
}

/// Where archives are unpacked.
pub(super) fn root() -> Result<PathBuf, String> {
    let data = scramjet::os::base_directory("XDG_DATA_HOME", ".local/share");
    let data = data.ok_or("no directory for packages: neither XDG_DATA_HOME nor HOME is set")?;
    Ok(data.join("scramjet").join("archives"))
}

/// The file or URL the package unpacked in `directory` came from, when it is one.
pub(super) fn source_of(directory: &Path) -> Option<String> {
    let text = fs::read_to_string(directory.join(MARKER)).ok()?;
    Some(text.trim().to_owned()).filter(|source| !source.is_empty())
}

pub(super) fn is_url(source: &str) -> bool {
    source.starts_with("https://")
}

/// The archive `given` names, read or downloaded, and the source to record: the file's
/// absolute path, or the URL.
pub(super) fn fetch(given: &str) -> Result<(Vec<u8>, String), String> {
    if is_url(given) {
        let agent = concat!("scramjet/", env!("CARGO_PKG_VERSION"));
        let headers = [("User-Agent", agent)];
        let timeout = Duration::from_secs(300);
        let bytes = scramjet::agent::download("the download", given, &headers, LIMIT, timeout)
            .map_err(|why| format!("{given}: {why}"))?;
        return Ok((bytes, given.to_owned()));
    }
    if given.contains("://") {
        return Err(format!(
            "{given}: only an https:// URL or a file is installed as an archive"
        ));
    }
    let path = std::path::absolute(given).map_err(|e| format!("{given}: {e}"))?;
    let bytes = fs::read(&path).map_err(|e| format!("{given}: {e}"))?;
    Ok((bytes, path.display().to_string()))
}

/// An archive unpacked beside the others, not yet in place; what is left of it goes when it
/// is dropped.
pub(super) struct Staged {
    pub name: String,
    pub directory: PathBuf,
    staging: PathBuf,
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.staging);
    }
}

/// Unpacks `bytes`, the archive from `source`, under `root`. Its name is that of the archive's
/// one top directory when everything is in one, else the file's (also when that directory is
/// a generic `package/` or `dist/`, or a set's `commands/`, which stays in the package),
/// without a version and platform after it (`tool-1.2.0-x86_64-linux.tar.gz` is `tool`).
pub(super) fn unpack(bytes: &[u8], source: &str, root: &Path) -> Result<Staged, String> {
    let staging = root.join(format!(".unpacking-{}", std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    let raw = staging.join(".raw");
    fs::create_dir_all(&raw).map_err(|e| format!("{}: {e}", raw.display()))?;
    let mut staged = Staged {
        name: String::new(),
        directory: PathBuf::new(),
        staging,
    };
    let written = last_part(source);
    match bytes {
        [0x1f, 0x8b, ..] => untar(bytes, &raw),
        [b'P', b'K', 3, 4, ..] | [b'P', b'K', 5, 6, ..] => unzip(bytes, &raw),
        _ => Err("not a .tar.gz or .zip archive".to_owned()),
    }
    .map_err(|why| format!("{written}: {why}"))?;
    let top: Vec<PathBuf> = fs::read_dir(&raw)
        .and_then(|entries| entries.map(|entry| Ok(entry?.path())).collect())
        .map_err(|e| format!("{}: {e}", raw.display()))?;
    let (top, stem) = match top.as_slice() {
        [one] if one.is_dir() && SET_PARTS.contains(&file_name(one).as_str()) => {
            (raw, stem(written))
        }
        [one]
            if one.is_dir() && GENERIC.contains(&file_name(one).to_ascii_lowercase().as_str()) =>
        {
            (one.clone(), stem(written))
        }
        [one] if one.is_dir() => (one.clone(), file_name(one)),
        _ => (raw, stem(written)),
    };
    let name = package_name(&stem);
    if name.is_empty() || name.starts_with('.') || !name.chars().all(allowed) {
        return Err(format!(
            "{written}: no package name to take from {stem:?}; name the archive NAME.tar.gz \
             or NAME-VERSION.zip, with letters, digits, `.`, `_` or `-` in NAME"
        ));
    }
    staged.directory = staged.staging.join(&name);
    fs::rename(&top, &staged.directory).map_err(|e| format!("{}: {e}", top.display()))?;
    fs::write(staged.directory.join(MARKER), format!("{source}\n"))
        .map_err(|e| format!("{}: {e}", staged.directory.display()))?;
    staged.name = name;
    Ok(staged)
}

/// Moves `staged` to its place under `root`, where an archive of the same name unpacked before
/// is replaced. Returns that place.
pub(super) fn place(staged: &Staged, root: &Path) -> Result<PathBuf, String> {
    let target = root.join(&staged.name);
    let old = staged.staging.join(".old");
    let had = target.exists();
    if had {
        fs::rename(&target, &old).map_err(|e| {
            format!(
                "{} could not be replaced ({e}); is a session using it?",
                target.display()
            )
        })?;
    }
    if let Err(error) = fs::rename(&staged.directory, &target) {
        if had {
            let _ = fs::rename(&old, &target);
        }
        return Err(format!("{}: {error}", target.display()));
    }
    Ok(target)
}

/// Deletes `directory` when it is a package unpacked under `root`.
pub(super) fn delete(directory: &Path, root: &Path) -> Result<(), String> {
    let inside = match (fs::canonicalize(root), fs::canonicalize(directory)) {
        (_, Err(error)) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        (Ok(root), Ok(unpacked)) => unpacked.parent() == Some(root.as_path()),
        _ => false,
    };
    if !inside || source_of(directory).is_none() {
        return Err(format!(
            "{} is not a package unpacked in {}; left as it is",
            directory.display(),
            root.display()
        ));
    }
    fs::remove_dir_all(directory).map_err(|e| format!("{}: {e}", directory.display()))
}

/// Whether `directory` is a package unpacked under `root`.
pub(super) fn unpacked_in(directory: &Path, root: &Path) -> bool {
    directory.parent() == Some(root) && source_of(directory).is_some()
}

fn untar(bytes: &[u8], into: &Path) -> Result<(), String> {
    let mut archive = tar::Archive::new(GzDecoder::new(bytes));
    for entry in archive.entries().map_err(|e| e.to_string())? {
        let mut entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path().map_err(|e| e.to_string())?.into_owned();
        let kind = entry.header().entry_type();
        if kind.is_pax_global_extensions() {
            continue;
        }
        let path = inside(into, &path)?;
        if kind.is_file() && path == into {
            return Err("a file without a name".to_owned());
        } else if kind.is_dir() {
            fs::create_dir_all(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        } else if kind.is_file() {
            let mode = entry.header().mode().unwrap_or(0o644);
            write_file(&path, &mut entry, mode)?;
        } else {
            return Err(format!(
                "{} is a link or a special file",
                shown(into, &path)
            ));
        }
    }
    Ok(())
}

fn unzip(bytes: &[u8], into: &Path) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).map_err(|e| e.to_string())?;
        let name = file.name().map_err(|e| e.to_string())?.into_owned();
        let path = inside(into, Path::new(&name))?;
        if file.is_symlink() {
            return Err(format!("{} is a link", shown(into, &path)));
        }
        if file.is_dir() {
            fs::create_dir_all(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        } else if path == into {
            return Err("a file without a name".to_owned());
        } else {
            let mode = file.unix_mode().unwrap_or(0o644);
            write_file(&path, &mut file, mode)?;
        }
    }
    Ok(())
}

/// `path` from an archive, under `into` (`into` itself for `.`); refused when it would lead
/// out of it.
fn inside(into: &Path, path: &Path) -> Result<PathBuf, String> {
    let mut result = into.to_path_buf();
    for part in path.components() {
        match part {
            Component::Normal(part) => result.push(part),
            Component::CurDir => {}
            _ => {
                return Err(format!(
                    "{} leads out of the archive's folder",
                    path.display()
                ));
            }
        }
    }
    Ok(result)
}

fn write_file(path: &Path, from: &mut impl Read, mode: u32) -> Result<(), String> {
    let failed = |e: io::Error| format!("{}: {e}", path.display());
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(failed)?;
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(
        &mut options,
        match mode & 0o111 {
            0 => 0o644,
            _ => 0o755,
        },
    );
    #[cfg(not(unix))]
    let _ = mode;
    let mut file = options.open(path).map_err(failed)?;
    io::copy(from, &mut file).map_err(failed)?;
    file.flush().map_err(failed)
}

fn shown(into: &Path, path: &Path) -> String {
    path.strip_prefix(into)
        .unwrap_or(path)
        .display()
        .to_string()
}

/// The last part of a path or URL, without a URL's query.
fn last_part(text: &str) -> &str {
    let text = text.split(['?', '#']).next().unwrap_or(text);
    text.rsplit(['/', '\\']).next().unwrap_or(text)
}

fn stem(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    match SUFFIXES.iter().find(|suffix| lower.ends_with(*suffix)) {
        Some(suffix) => name[..name.len() - suffix.len()].to_owned(),
        None => name.to_owned(),
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `stem` up to a `-` followed by a version (`1.2`, `v1.2`).
fn package_name(stem: &str) -> String {
    let bytes = stem.as_bytes();
    let cut = (0..bytes.len()).find(|&at| {
        bytes[at] == b'-'
            && match bytes.get(at + 1) {
                Some(b'v' | b'V') => bytes.get(at + 2).is_some_and(u8::is_ascii_digit),
                Some(next) => next.is_ascii_digit(),
                None => false,
            }
    });
    stem[..cut.unwrap_or(stem.len())].to_owned()
}

fn allowed(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_package_is_named_by_its_file_or_top_directory_without_version_or_platform() {
        assert_eq!(package_name("tool-1.2.0-x86_64-linux"), "tool");
        assert_eq!(package_name("my-tool-v0.3.0"), "my-tool");
        assert_eq!(package_name("x86_64-tools"), "x86_64-tools");
        assert_eq!(package_name("plain"), "plain");
        assert_eq!(stem("Tool-1.0.ZIP"), "Tool-1.0");
        assert_eq!(last_part("https://example.com/a/tool.tgz?x=1"), "tool.tgz");
        assert!(named("https://example.com/a/tool-1.0.tar.gz"));
        assert!(named("C:\\Downloads\\tool.zip"));
        assert!(!named("git:github.com/user/repo"));
        assert!(!named("~/repos/tool"));
    }

    #[test]
    fn a_generic_or_set_part_top_directory_takes_the_file_s_name() {
        let zipped = |files: &[&str]| {
            let mut zip = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
            for file in files {
                zip.start_file(*file, zip::write::SimpleFileOptions::default())
                    .unwrap();
                zip.write_all(b"x\n").unwrap();
            }
            zip.finish().unwrap().into_inner()
        };
        let root = std::env::temp_dir().join(format!("scramjet-archive-{}", std::process::id()));
        let unpacked = |files: &[&str], source: &str| {
            let staged = unpack(&zipped(files), source, &root).unwrap();
            let mut held: Vec<String> = fs::read_dir(&staged.directory)
                .unwrap()
                .map(|entry| file_name(&entry.unwrap().path()))
                .filter(|name| name != MARKER)
                .collect();
            held.sort();
            (staged.name.clone(), held)
        };
        let named = |name: &str, held: &str| (name.to_owned(), vec![held.to_owned()]);
        assert_eq!(
            unpacked(&["package/models.json"], "/d/kit-1.0.tgz"),
            named("kit", "models.json")
        );
        assert_eq!(
            unpacked(&["Dist/commands/a.md"], "/d/kit-1.0.zip"),
            named("kit", "commands")
        );
        assert_eq!(
            unpacked(&["commands/a.md"], "/d/kit-1.0-x86_64.zip"),
            named("kit", "commands")
        );
        assert_eq!(
            unpacked(&["tool/commands/a.md"], "/d/kit-1.0.zip"),
            named("tool", "commands")
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_path_leading_out_of_the_archive_is_refused() {
        let into = Path::new("/x");
        assert_eq!(
            inside(into, Path::new("./a/b")).unwrap(),
            Path::new("/x/a/b")
        );
        assert_eq!(inside(into, Path::new("./")).unwrap(), into);
        for refused in ["../a", "a/../../b", "/etc/passwd"] {
            assert!(inside(into, Path::new(refused)).is_err(), "{refused}");
        }
    }
}
