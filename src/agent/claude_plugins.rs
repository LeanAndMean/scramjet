//! Claude Code's installed plugins, as Claude Code 2.1.259 finds them: `installed_plugins.json` in
//! its `plugins` directory names where each is, by `NAME@MARKETPLACE`, and the `enabledPlugins` of
//! the user's `settings.json`, then of the project's `.claude/settings.json` and
//! `.claude/settings.local.json` (the later winning), says which are on: `true` or a list.
use super::Problem;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Plugin {
    /// The part of its key before `@`, which names its commands, agents and skills.
    pub name: String,
    pub directory: PathBuf,
    /// The directories its skills are found in, when its marketplace entry or `plugin.json`
    /// lists some; else its `skills` directory.
    pub skills: Option<Vec<PathBuf>>,
    /// Its `${CLAUDE_PLUGIN_DATA}`.
    pub data: Option<PathBuf>,
}

/// Claude Code's data directory for the plugin `key` (`NAME@MARKETPLACE`, `NAME@inline` for
/// `--plugin-dir`): `plugins/data/<key>`, all but letters, digits, `_` and `-` made `-`.
fn data(claude: Option<&Path>, key: &str) -> Option<PathBuf> {
    let id: String = (key.chars())
        .map(
            |c| match c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                true => c,
                false => '-',
            },
        )
        .collect();
    Some(claude?.join("plugins").join("data").join(id))
}

/// The plugins on in a session in `root`, in the order `installed_plugins.json` lists them, with
/// Claude Code's directory `claude`.
pub(super) fn enabled(claude: &Path, root: &Path, problems: &mut Vec<Problem>) -> Vec<Plugin> {
    let path = claude.join("plugins").join("installed_plugins.json");
    let Some(installed) = read(&path, problems) else {
        return Vec::new();
    };
    let Some(plugins) = installed.get("plugins").and_then(Value::as_object) else {
        let text = format!("{}: no `plugins` object; no plugins loaded", path.display());
        problems.push(Problem::in_file(text, &path));
        return Vec::new();
    };
    let mut on = Map::new();
    let settings = [
        claude.join("settings.json"),
        root.join(".claude").join("settings.json"),
        root.join(".claude").join("settings.local.json"),
    ];
    for settings in settings {
        let read = read(&settings, problems);
        if let Some(Value::Object(enabled)) = read.as_ref().and_then(|s| s.get("enabledPlugins")) {
            on.extend(enabled.clone());
        }
    }
    let root = crate::os::canonicalize(root).unwrap_or(root.to_path_buf());
    let mut found = Vec::new();
    for (key, entries) in plugins {
        if !on
            .get(key)
            .is_some_and(|value| value == true || value.is_array())
        {
            continue;
        }
        let entries = match entries {
            Value::Array(entries) => entries.iter().collect(),
            entry => vec![entry],
        };
        let Some(entry) = chosen(&entries, &root) else {
            continue;
        };
        let name = key.split('@').next().unwrap_or(key);
        if name.is_empty() || name.contains([':', '/', '\\', ' ']) {
            let text = format!("skipping Claude Code plugin {key}: its name is not usable here");
            problems.push(Problem::in_file(text, &path));
            continue;
        }
        let Some(directory) = entry.get("installPath").and_then(Value::as_str) else {
            let text = format!("skipping Claude Code plugin {key}: no installPath");
            problems.push(Problem::in_file(text, &path));
            continue;
        };
        if !Path::new(directory).is_dir() {
            let text = format!("skipping Claude Code plugin {key}: {directory} is not a directory");
            problems.push(Problem::in_file(text, &path));
            continue;
        }
        let directory = PathBuf::from(directory);
        let market = key.split_once('@').map_or("", |(_, market)| market);
        let entry = marketplace_entry(claude, market, name, problems);
        let skills = skill_directories(&directory, entry.as_ref(), problems);
        found.push(Plugin {
            name: name.to_owned(),
            directory,
            skills,
            data: data(Some(claude), key),
        });
    }
    found
}

/// The plugin in `directory`, as `--plugin-dir` loads it: named by its `plugin.json`'s `name`,
/// else by the directory's.
pub(super) fn at(
    claude: Option<&Path>,
    directory: &Path,
    problems: &mut Vec<Problem>,
) -> Option<Plugin> {
    let manifest = directory.join(".claude-plugin").join("plugin.json");
    let declared = read(&manifest, problems)
        .and_then(|manifest| manifest.get("name")?.as_str().map(str::to_owned));
    let name = declared.or_else(|| Some(directory.file_name()?.to_str()?.to_owned()));
    let Some(name) = name.filter(|name| !name.is_empty() && !name.contains([':', '/', '\\', ' ']))
    else {
        let text = format!(
            "--plugin-dir {}: its name is not usable here; not loaded",
            directory.display()
        );
        problems.push(Problem::in_file(text, directory));
        return None;
    };
    let skills = skill_directories(directory, None, problems);
    Some(Plugin {
        data: data(claude, &format!("{name}@inline")),
        name,
        directory: directory.to_path_buf(),
        skills,
    })
}

/// The entry naming `plugin` in the `.claude-plugin/marketplace.json` of the marketplace
/// `market`, where `known_marketplaces.json` says it is.
fn marketplace_entry(
    claude: &Path,
    market: &str,
    plugin: &str,
    problems: &mut Vec<Problem>,
) -> Option<Value> {
    let known = claude.join("plugins").join("known_marketplaces.json");
    let known = read(&known, problems)?;
    let location = known.get(market)?.get("installLocation")?.as_str()?;
    let file = Path::new(location)
        .join(".claude-plugin")
        .join("marketplace.json");
    let mut marketplace = read(&file, problems)?;
    let plugins = marketplace.get_mut("plugins")?.as_array_mut()?;
    let named = |entry: &Value| entry.get("name").and_then(Value::as_str) == Some(plugin);
    let at = plugins.iter().position(named)?;
    Some(plugins.swap_remove(at))
}

/// Where the plugin in `directory` has its skills, as Claude Code 2.1.259 finds them: a
/// marketplace `entry` whose `source` is the plugin's own directory (`./`) and which lists
/// `skills` names its only skill directories, its `skills` among them only when listed; else
/// the `skills` of its `plugin.json` are looked in after its `skills` directory. Each listed path
/// is a skill's directory or a directory of skills, inside the plugin's.
fn skill_directories(
    directory: &Path,
    entry: Option<&Value>,
    problems: &mut Vec<Problem>,
) -> Option<Vec<PathBuf>> {
    use std::path::Component;
    let listed = |value: Option<&Value>| -> Option<Vec<String>> {
        let paths = match value? {
            Value::String(path) => vec![path.clone()],
            Value::Array(paths) => (paths.iter())
                .filter_map(|path| path.as_str().map(str::to_owned))
                .collect(),
            _ => return None,
        };
        (!paths.is_empty()).then_some(paths)
    };
    let own_source = |entry: &&Value| {
        let source = entry.get("source").and_then(Value::as_str);
        source.is_some_and(|source| {
            (source.split(['/', '\\'])).all(|part| part.is_empty() || part == ".")
        })
    };
    let from_entry = entry
        .filter(own_source)
        .and_then(|entry| listed(entry.get("skills")));
    let (paths, replace) = match from_entry {
        Some(paths) => (paths, true),
        None => {
            let manifest = directory.join(".claude-plugin").join("plugin.json");
            let manifest = std::fs::read_to_string(manifest).ok();
            let manifest = manifest.and_then(|text| serde_json::from_str::<Value>(&text).ok());
            (
                listed(manifest.as_ref().and_then(|m| m.get("skills")))?,
                false,
            )
        }
    };
    let default = directory.join("skills");
    let mut keep_default = !replace;
    let (mut others, mut outside) = (Vec::new(), false);
    for path in paths {
        let relative = Path::new(&path);
        let inside = (relative.components())
            .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
        if !inside {
            let text = format!(
                "{}: skill path {path} is outside the plugin; not looked in",
                directory.display()
            );
            problems.push(Problem::in_file(text, directory));
            outside = true;
            continue;
        }
        let joined = (relative.components())
            .filter(|part| matches!(part, Component::Normal(_)))
            .fold(directory.to_path_buf(), |path, part| path.join(part));
        if !joined.is_dir() {
            continue;
        }
        if joined == default || joined == directory {
            keep_default = true;
        } else if !others.contains(&joined) {
            others.push(joined);
        }
    }
    if replace && !keep_default && others.is_empty() {
        return outside.then(Vec::new);
    }
    Some(
        keep_default
            .then_some(default)
            .into_iter()
            .chain(others)
            .collect(),
    )
}

/// The install used here: one made for this project (`local`, then `project`), else the user's.
fn chosen<'a>(entries: &[&'a Value], root: &Path) -> Option<&'a Value> {
    let scope = |entry: &Value| {
        entry
            .get("scope")
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    let here = |entry: &Value| {
        let project = entry.get("projectPath").and_then(Value::as_str)?;
        let project = crate::os::canonicalize(Path::new(project)).ok()?;
        Some(project == root)
    };
    let of = |wanted: &str| {
        (entries.iter().copied()).find(|entry| {
            scope(entry).as_deref() == Some(wanted)
                && (wanted == "user" || here(entry) == Some(true))
        })
    };
    of("local").or_else(|| of("project")).or_else(|| of("user"))
}

/// The JSON object in `path`; `None` when there is none, said in `problems` when it does not
/// read.
fn read(path: &Path, problems: &mut Vec<Problem>) -> Option<Value> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => {
            let text = format!(
                "{}: {error}; Claude Code's plugins not read",
                path.display()
            );
            problems.push(Problem::in_file(text, path));
            return None;
        }
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(value @ Value::Object(_)) => Some(value),
        Ok(_) | Err(_) => {
            let text = format!("{}: not a JSON object; Claude Code's plugins not read", {
                path.display()
            });
            problems.push(Problem::in_file(text, path));
            None
        }
    }
}

#[cfg(test)]
mod tests;
