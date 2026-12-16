//! Command sets: directories with `commands/<command>.md` and `agents/<agent>.md` (or, as in
//! Scramjet, `<set>:<command>.md` and `<set>:<agent>.md`), installed by reference or found in the project's `.scramjet`
//! directory. A prompt `/<set>:<command> args` runs one of their commands as Scramjet sends it:
//! the arguments are substituted into the body and the result is wrapped in `<scramjet-command>`.

use super::Problem;
use super::autonomy::{self, Publication, Publications, Suggestion};
use super::claude_plugins;
use super::yaml;
use std::{
    fs,
    path::{Path, PathBuf},
};
use yaml_rust2::Yaml;

/// Where a command set was found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Origin {
    /// Installed by reference (`scramjet install`), listed in the settings.
    Installed,
    /// Under the project's `.scramjet` directory.
    Project,
    /// Carried by the program (`builtin`).
    BuiltIn,
    /// One of Claude Code's installed plugins, on in its settings (`claude_plugins`).
    ClaudeCode,
}

impl Origin {
    pub fn name(self) -> &'static str {
        match self {
            Self::Installed => "installed",
            Self::Project => "project",
            Self::BuiltIn => "built in",
            Self::ClaudeCode => "Claude Code plugin",
        }
    }
}

/// A command set: its commands are named `<name>:…`, and so are its agents.
#[derive(Clone, Debug, PartialEq)]
pub struct Set {
    /// `set.yaml`'s `name`, else the directory's name, as Scramjet names a set.
    pub name: String,
    pub directory: PathBuf,
    pub origin: Origin,
    /// A Claude Code plugin's own skill directories (`claude_plugins::Plugin::skills`); else
    /// its `skills`.
    pub skills: Option<Vec<PathBuf>>,
    /// The `${CLAUDE_PLUGIN_DATA}` of its hooks: a Claude Code plugin's in Claude Code's
    /// directory, else `$XDG_DATA_HOME/scramjet/set-data/<name>`.
    pub data: Option<PathBuf>,
}

impl Set {
    /// Whether the set brings providers (a `models.json`) and no commands, agents or skills.
    pub fn providers_only(&self) -> bool {
        let directory = &self.directory;
        directory.join("models.json").is_file()
            && !markdown_in(directory, "commands")
            && !markdown_in(directory, "agents")
            && super::Skills::of_set(directory).list().is_empty()
    }

    /// The set in `directory`, or why it is none: it must have a `commands` or an `agents`
    /// directory, or, when installed, a `models.json` of providers (`Providers`).
    pub fn at(directory: &Path, origin: Origin) -> Result<Self, String> {
        let shown = directory.display();
        if !directory.is_dir() {
            return Err(match directory.exists() {
                true => format!("{shown} is not a directory"),
                false => format!("{shown} does not exist"),
            });
        }
        let providers = origin == Origin::Installed && directory.join("models.json").is_file();
        if !directory.join("commands").is_dir() && !directory.join("agents").is_dir() && !providers
        {
            return Err(format!(
                "{shown} is not a command set: it has no commands or agents directory{}",
                if origin == Origin::Installed {
                    ", nor a models.json"
                } else {
                    ""
                }
            ));
        }
        let name = match declared_name(directory)? {
            Some(name) => name,
            None => {
                directory_name(directory).ok_or_else(|| format!("{shown} has no usable name"))?
            }
        };
        let data = crate::os::base_directory("XDG_DATA_HOME", ".local/share")
            .map(|data| data.join("scramjet").join("set-data").join(&name));
        Ok(Self {
            name,
            directory: directory.to_path_buf(),
            origin,
            skills: None,
            data,
        })
    }
}

impl Set {
    /// The name the set in `directory` is listed by: its `set.yaml`'s `name`, else the
    /// directory's (`directory_name`).
    pub fn name_of(directory: &Path) -> Option<String> {
        match declared_name(directory) {
            Ok(Some(name)) => Some(name),
            _ => directory_name(directory),
        }
    }
}

/// The name a set or package in `directory` takes from it: the directory's, or its parent's when
/// the directory is named as a version (`tools/0.7.0`, as a site's modules lay packages out).
pub fn directory_name(directory: &Path) -> Option<String> {
    let name = directory.file_name()?.to_str()?;
    match is_version(name) {
        true => Some(directory.parent()?.file_name()?.to_str()?.to_owned()),
        false => Some(name.to_owned()),
    }
}

/// Whether `name` reads as a version: two or more dot-separated numbers, after an optional `v`
/// and before an optional `-` or `+` suffix (`0.7.0`, `v2.1`, `1.2.0-rc1`).
fn is_version(name: &str) -> bool {
    let name = name.strip_prefix(['v', 'V']).unwrap_or(name);
    let core = name.split(['-', '+']).next().unwrap_or_default();
    let numbers: Vec<&str> = core.split('.').collect();
    numbers.len() >= 2
        && (numbers.iter()).all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// The `name` of the `set.yaml` in `directory`, `None` without one or without a `name`.
fn declared_name(directory: &Path) -> Result<Option<String>, String> {
    let path = directory.join("set.yaml");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("could not read {}: {error}", path.display())),
    };
    let shown = path.display();
    let yaml = yaml::first(&text).map_err(|error| format!("{shown}: {error}"))?;
    match &yaml["name"] {
        Yaml::BadValue | Yaml::Null => Ok(None),
        Yaml::String(name) if !name.is_empty() && !name.contains([':', '/', '\\', ' ']) => {
            Ok(Some(name.clone()))
        }
        _ => Err(format!(
            "{shown}: name must be a word without spaces, ':' or slashes"
        )),
    }
}

/// The command sets in a package's directory `root`: `root` itself when it is one; else the
/// sets at its top that have markdown in their `commands` or `agents`, a `models.json` or a
/// `set.yaml` and, deeper, those holding Scramjet's `set.yaml`, as LeanAndMean/scramjet keeps
/// Mach 12 in `packages/scramjet/mach12` beside test fixtures that look like sets and code in
/// `src/commands`. Hidden directories, `node_modules`, links and the inside of a set are not
/// searched. In path order.
pub fn sets_in(root: &Path) -> Vec<PathBuf> {
    if Set::at(root, Origin::Installed).is_ok() {
        return vec![root.to_path_buf()];
    }
    let mut found = Vec::new();
    let mut pending = vec![(root.to_path_buf(), 0)];
    while let Some((directory, depth)) = pending.pop() {
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let name = entry.file_name();
            let searched = !name.to_string_lossy().starts_with('.') && name != "node_modules";
            if !searched || !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let path = entry.path();
            let marked = path.join("set.yaml").is_file() || depth == 0 && has_markdown(&path);
            match marked && Set::at(&path, Origin::Installed).is_ok() {
                true => found.push(path),
                false => pending.push((path, depth + 1)),
            }
        }
    }
    found.sort();
    found
}

/// Whether `set` has a `models.json`, or markdown files in its `commands` or `agents`.
fn has_markdown(set: &Path) -> bool {
    set.join("models.json").is_file() || markdown_in(set, "commands") || markdown_in(set, "agents")
}

fn markdown_in(set: &Path, directory: &str) -> bool {
    (fs::read_dir(set.join(directory))
        .into_iter()
        .flatten()
        .flatten())
    .any(|entry| entry.path().extension().is_some_and(|e| e == "md"))
}

/// The command sets of a session, in the order their commands and agents are registered.
#[derive(Clone, Debug, Default)]
pub struct Sets {
    list: Vec<Set>,
    warnings: Vec<Problem>,
}

impl Sets {
    /// The `installed` sets in their order, then the sets under `project` (the project's
    /// `.scramjet` directory), each by name; other directories there are not sets. A project set
    /// whose name an installed set has is skipped with a warning, as is an installed one that is
    /// missing.
    pub fn find(installed: &[PathBuf], project: &Path) -> Self {
        Self::find_besides(installed, &[], project, None)
    }

    /// As `find`, never taking `scramjet_1`, Scramjet 1's agent directory, for a project set:
    /// in the home directory, the project's `.scramjet` is Scramjet 1's, and its `agent`
    /// directory, with its `agents`, looks like one. Claude Code's `plugins` follow the
    /// installed sets, but for one whose name an installed set has.
    fn find_besides(
        installed: &[PathBuf],
        plugins: &[claude_plugins::Plugin],
        project: &Path,
        scramjet_1: Option<&Path>,
    ) -> Self {
        let scramjet_1 = scramjet_1.map(|v1| std::fs::canonicalize(v1).unwrap_or(v1.to_path_buf()));
        let mut sets = Self::default();
        for directory in installed {
            match Set::at(directory, Origin::Installed) {
                Ok(set) => match sets.list.iter().find(|known| known.name == set.name) {
                    Some(known) => sets.warnings.push(Problem::in_settings(format!(
                        "skipping installed command set {}: {} is installed from {}",
                        directory.display(),
                        set.name,
                        known.directory.display()
                    ))),
                    None => sets.list.push(set),
                },
                Err(error) => (sets.warnings).push(Problem::in_settings(format!(
                    "skipping installed command set: {error}"
                ))),
            }
        }
        for plugin in plugins {
            if sets.list.iter().all(|known| known.name != plugin.name) {
                sets.list.push(Set {
                    name: plugin.name.clone(),
                    directory: plugin.directory.clone(),
                    origin: Origin::ClaudeCode,
                    skills: plugin.skills.clone(),
                    data: plugin.data.clone(),
                });
            }
        }
        let installed = sets.list.len();
        for name in set_directories(project) {
            let directory = project.join(name);
            if scramjet_1.as_deref().is_some_and(|v1| {
                directory == v1 || std::fs::canonicalize(&directory).is_ok_and(|d| d == v1)
            }) {
                continue;
            }
            let Ok(set) = Set::at(&directory, Origin::Project) else {
                continue;
            };
            if let Some(owner) =
                crate::os::stranger(&directory, project.parent().unwrap_or(project))
            {
                let text = crate::os::left_out(&directory, owner);
                sets.warnings.push(Problem::in_file(text, &directory));
                continue;
            }
            match sets.list[..installed]
                .iter()
                .find(|known| known.name == set.name)
            {
                Some(known) => sets.warnings.push(Problem::new(format!(
                    "skipping project command set {}: {} is installed from {}",
                    set.directory.display(),
                    set.name,
                    known.directory.display()
                ))),
                None => sets.list.push(set),
            }
        }
        sets
    }

    /// The sets of a session in `root`: the `installed` ones, then Claude Code's plugins on
    /// there when `claude_plugins` (not with `--bare`), then those in the project's `.scramjet` directory, then the
    /// program's own `scramjet` set unless one of them has its name, as one installed from a
    /// checkout does. Sets left in Scramjet 1's global root are not read, each said in a
    /// warning.
    pub fn for_project(installed: &[PathBuf], root: &Path, claude_plugins: bool) -> Self {
        let project = root.join(".scramjet");
        let scramjet_1 = scramjet_1_directory();
        let mut problems = Vec::new();
        let claude = super::login::claude_directory();
        let plugins = match &claude {
            Some(claude) if claude_plugins && !cfg!(test) && !super::bare() => {
                claude_plugins::enabled(claude, root, &mut problems)
            }
            _ => Vec::new(),
        };
        let given = super::plugin_dirs();
        let (installed, plugins) =
            with_given(given, claude.as_deref(), installed, plugins, &mut problems);
        let mut sets = Self::find_besides(&installed, &plugins, &project, scramjet_1.as_deref());
        sets.warnings.extend(problems);
        if let Some(global) = global_root() {
            let unread = sets.unread(&global);
            sets.warnings.extend(unread);
        }
        if cfg!(test) {
            return sets;
        }
        match super::builtin::set().and_then(|directory| Set::at(&directory, Origin::BuiltIn)) {
            Ok(set) if sets.list.iter().all(|known| known.name != set.name) => sets.list.push(set),
            Ok(_) => {}
            Err(error) => sets.warnings.push(Problem::new(format!(
                "the built-in scramjet command set is not loaded: {error}"
            ))),
        }
        sets
    }

    /// What to do about each set under `root`, Scramjet 1's global root, which Scramjet 2 does
    /// not read: an old npm install of Scramjet 1 seeded Mach 12 there, a snapshot that would
    /// otherwise run in place of the current one.
    fn unread(&self, root: &Path) -> Vec<Problem> {
        let mut problems = Vec::new();
        for name in set_directories(root) {
            let directory = root.join(name);
            let Ok(set) = Set::at(&directory, Origin::Project) else {
                continue;
            };
            let known = self.list.iter().find(|known| known.name == set.name);
            let instead = match (known, set.name.as_str()) {
                (Some(known), _) => format!(
                    "{} is loaded from {}, so this copy can be removed",
                    set.name,
                    known.directory.display()
                ),
                (None, "scramjet") => {
                    "the scramjet set comes with the program, so this copy can be removed".into()
                }
                (None, "mach12") => {
                    "install Mach 12 with `scramjet install git:github.com/LeanAndMean/mach12`"
                        .into()
                }
                (None, _) => {
                    "install it with `scramjet install DIR`, from where you keep it".into()
                }
            };
            problems.push(Problem::new(format!(
                "command set {} is not read: no command sets are read from Scramjet 1's {}; {instead}",
                directory.display(),
                root.display()
            )));
        }
        problems
    }

    /// `set` alone, as if installed by itself.
    pub(super) fn only(set: Set) -> Self {
        Self {
            list: vec![set],
            warnings: Vec::new(),
        }
    }

    pub fn list(&self) -> &[Set] {
        &self.list
    }

    /// Why sets were skipped.
    pub fn warnings(&self) -> &[Problem] {
        &self.warnings
    }

    /// The set whose namespace `name` (`<set>:…`) is in.
    pub(super) fn owner(&self, name: &str) -> Option<&Set> {
        let (prefix, _) = name.split_once(':')?;
        self.list.iter().find(|set| set.name == prefix)
    }
}

/// The `given` directories (`--plugin-dir`) ahead of the `installed` sets and Claude Code's
/// `plugins`: one with a `set.yaml` as a command set, any other as a Claude Code plugin. An
/// installed set or a plugin of a given one's name is left out, so a checkout given replaces
/// the release installed.
fn with_given(
    given: &[PathBuf],
    claude: Option<&Path>,
    installed: &[PathBuf],
    plugins: Vec<claude_plugins::Plugin>,
    problems: &mut Vec<Problem>,
) -> (Vec<PathBuf>, Vec<claude_plugins::Plugin>) {
    let (sets, others): (Vec<&PathBuf>, _) =
        (given.iter()).partition(|directory| directory.join("set.yaml").is_file());
    let others: Vec<_> = (others.into_iter())
        .filter_map(|directory| claude_plugins::at(claude, directory, problems))
        .collect();
    let names: Vec<String> = (sets.iter().filter_map(|set| Set::name_of(set)))
        .chain(others.iter().map(|plugin| plugin.name.clone()))
        .collect();
    let unnamed = |name: Option<String>| name.is_none_or(|name| !names.contains(&name));
    let installed = (sets.into_iter().cloned())
        .chain(
            (installed.iter())
                .filter(|set| unnamed(Set::name_of(set)))
                .cloned(),
        )
        .collect();
    let plugins = (others.into_iter())
        .chain(
            plugins
                .into_iter()
                .filter(|plugin| unnamed(Some(plugin.name.clone()))),
        )
        .collect();
    (installed, plugins)
}

/// A command a prompt can run.
#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    /// `<set>:<command>`, which is also what the prompt names.
    pub name: String,
    pub path: PathBuf,
    /// The frontmatter's, else the body's first line, as Scramjet's autocomplete shows it.
    pub description: String,
    /// Whether `description` is the frontmatter's.
    described: bool,
    pub argument_hint: Option<String>,
    /// Its set's directory, its `${CLAUDE_PLUGIN_ROOT}`.
    set_root: PathBuf,
    /// Its instructions are for other commands to get (`user-invocable: false`, or the older
    /// `delegate-only: true`): neither listed for the model nor run as a next step, and left out
    /// of the `/` list, though typed in full it runs.
    pub helper: bool,
    body: String,
    /// What may follow it, from the frontmatter's `next:` block.
    pub(super) next: Option<Policy>,
}

/// A command's `next:` policy, as Scramjet's `parseNextStepPolicy` reads it: which commands the
/// model may offer as next steps when it reports the command completed.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Policy {
    /// `target` runs after the command completes.
    Forced { target: String },
    /// Only these commands may follow.
    Closed { candidates: Vec<Candidate> },
    /// Any command may follow except the blacklisted ones; the candidates are suggestions.
    Open {
        candidates: Vec<Candidate>,
        blacklist: Vec<String>,
    },
    /// The user chooses; the model offers nothing.
    Ask { hint: Option<String> },
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Candidate {
    pub name: String,
    pub hint: Option<String>,
}

/// The commands of a session's sets, by name.
#[derive(Clone, Debug, Default)]
pub struct Commands {
    list: Vec<Command>,
    warnings: Vec<Problem>,
    /// Whether their publications ask first, from their sets' `autonomy-defaults.yaml`.
    publications: Publications,
    /// What follows their next steps as their sets suggest it there: source, target (`*`: any
    /// other) and the suggestion, the first set's for each.
    suggestions: Vec<(String, String, Suggestion)>,
}

/// Scramjet 1's directory: `SCRAMJET_CODING_AGENT_DIR` (a leading `~` expanded, as Scramjet 1
/// does), else `~/.scramjet/agent`.
pub fn scramjet_1_directory() -> Option<PathBuf> {
    let home = std::env::home_dir();
    match std::env::var("SCRAMJET_CODING_AGENT_DIR") {
        Ok(set) if !set.is_empty() => match crate::os::after_tilde(&set).zip(home) {
            Some((rest, home)) => Some(crate::os::join(&home, rest)),
            None => Some(PathBuf::from(set)),
        },
        _ => home.map(|home| home.join(".scramjet").join("agent")),
    }
}

/// Scramjet 1's global root for command sets: `$SCRAMJET_CACHE`, else `$XDG_DATA_HOME/scramjet`,
/// else `~/.local/share/scramjet`.
fn global_root() -> Option<PathBuf> {
    if let Some(cache) = std::env::var_os("SCRAMJET_CACHE") {
        return Some(PathBuf::from(cache));
    }
    let data = crate::os::base_directory("XDG_DATA_HOME", ".local/share")?;
    Some(data.join("scramjet"))
}

impl Commands {
    /// The commands of `sets`, with their warnings first. The first file registered under a
    /// name wins, so an installed command shadows a project one of the same name, as in Scramjet.
    /// Files that are not `<set>:` commands, or whose frontmatter Scramjet would reject, are
    /// skipped with a warning.
    pub fn discover(sets: &Sets) -> Self {
        let mut found = Self {
            list: Vec::new(),
            warnings: sets.warnings.clone(),
            publications: Vec::new(),
            suggestions: Vec::new(),
        };
        // A Claude Code plugin's commands run as Claude Code's (`ClaudeCommands`).
        for set in sets
            .list
            .iter()
            .filter(|set| set.origin != Origin::ClaudeCode)
        {
            let directory = set.directory.join("commands");
            for (file, content) in command_files(&directory) {
                let path = directory.join(&file);
                let mut notices = Vec::new();
                let parsed = parse(&set.name, &file, &content, &mut notices);
                let in_file = |text| Problem::in_file(text, &path);
                found.warnings.extend(notices.into_iter().map(in_file));
                let command = match parsed {
                    Ok(command) => Command {
                        path: path.clone(),
                        set_root: set.directory.clone(),
                        ..command
                    },
                    Err(error) => {
                        let text = format!("skipping {}: {error}", path.display());
                        found.warnings.push(Problem::in_file(text, &path));
                        continue;
                    }
                };
                match found.list.iter().find(|known| known.name == command.name) {
                    Some(known) => found.warnings.push(Problem::in_file(
                        format!(
                            "skipping {} command {} at {}: name already registered from {}",
                            set.origin.name(),
                            command.name,
                            command.path.display(),
                            known.path.display()
                        ),
                        &path,
                    )),
                    None => found.list.push(command),
                }
            }
        }
        found.list.sort_by(|a, b| a.name.cmp(&b.name));
        for set in &sets.list {
            found.add_defaults(set);
        }
        found
    }

    /// The suggested edges and publication defaults of `set`'s `autonomy-defaults.yaml`, as
    /// Scramjet keeps them: edges for any command, a set before it suggesting one first, and
    /// publication defaults only for the set's own top-level commands, whatever their
    /// `allowed-tools` (Scramjet keeps them to the tools named). A project's sets may approve
    /// their own publications, as in Scramjet.
    fn add_defaults(&mut self, set: &Set) {
        let path = set.directory.join("autonomy-defaults.yaml");
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
            Err(error) => {
                let text = format!("could not read {}: {error}", path.display());
                return self.warnings.push(Problem::in_file(text, &path));
            }
        };
        let mut warnings = Vec::new();
        let (edges, defaults) = match autonomy::defaults(&text, &mut warnings) {
            Ok(defaults) => defaults,
            Err(error) => {
                let text = format!("could not parse {}: {error}", path.display());
                return self.warnings.push(Problem::in_file(text, &path));
            }
        };
        let shown = path.display();
        warnings.extend(autonomy::unknown_in_edges(&edges, self));
        self.warnings.extend(
            (warnings.into_iter())
                .map(|warning| Problem::in_file(format!("{shown}: {warning}"), &path)),
        );
        for (source, targets) in edges {
            for (target, edge) in targets {
                if self.suggested(&source, &target).is_none() {
                    let set = set.name.clone();
                    let suggestion = Suggestion { edge, set };
                    (self.suggestions).push((source.clone(), target, suggestion));
                }
            }
        }
        for (name, tools) in defaults {
            let owned = self
                .get(&name)
                .is_some_and(|command| !command.helper && command.path.starts_with(&set.directory));
            if !owned {
                self.warnings.push(Problem::in_file(
                    format!(
                        "{shown}: ignored publication defaults for non-owned top-level command \
                         \"{name}\""
                    ),
                    &path,
                ));
                continue;
            }
            if !tools.is_empty() {
                self.publications.push((name, tools));
            }
        }
    }

    /// What a set suggests to follow `source` when it recommends `target` (`*`: any other).
    pub(super) fn suggested(&self, source: &str, target: &str) -> Option<&Suggestion> {
        let suggested =
            |(known, to, _): &&(String, String, Suggestion)| known == source && to == target;
        self.suggestions
            .iter()
            .find(suggested)
            .map(|(_, _, suggestion)| suggestion)
    }

    /// Whether `command`'s publications with `tool` ask first by its set's default.
    pub(super) fn publication_default(&self, command: &str, tool: &str) -> Option<Publication> {
        autonomy::lookup(&self.publications, command, tool)
    }

    pub fn list(&self) -> &[Command] {
        &self.list
    }

    /// Why command files were skipped, as Scramjet warns about them.
    pub fn warnings(&self) -> &[Problem] {
        &self.warnings
    }

    /// Scramjet's `# Available commands` section of the instructions, empty without commands.
    pub(super) fn catalog(&self) -> String {
        let lines: Vec<String> = self
            .list
            .iter()
            .filter(|command| !command.helper)
            .map(|command| {
                let prefix = match &command.argument_hint {
                    Some(hint) => format!("/{} {hint}", command.name),
                    None => format!("/{}", command.name),
                };
                match command.described {
                    true => format!("- {prefix}: {}", command.description),
                    false => format!("- {prefix}"),
                }
            })
            .collect();
        if lines.is_empty() {
            return String::new();
        }
        format!(
            "# Available commands\n\nThe following slash commands can be invoked directly:\n\n{}",
            lines.join("\n")
        )
    }

    /// Commands from `(file, content)` pairs, each in the set its name starts with.
    #[cfg(test)]
    pub(super) fn parsed(files: &[(&str, &str)]) -> Self {
        let list = files.iter().map(|(file, content)| {
            let set = file.split(':').next().unwrap();
            parse(set, file, content, &mut Vec::new()).unwrap()
        });
        Self {
            list: list.collect(),
            warnings: Vec::new(),
            publications: Vec::new(),
            suggestions: Vec::new(),
        }
    }

    pub(super) fn get(&self, name: &str) -> Option<&Command> {
        self.list.iter().find(|command| command.name == name)
    }

    /// The command a prompt runs: `/<name> args` names it, and a name of `SHORT` the built-in
    /// set's command it stands for.
    pub(super) fn named(&self, prompt: &str) -> Option<&Command> {
        let rest = prompt.strip_prefix('/')?;
        let name = rest.split(char::is_whitespace).next().unwrap_or(rest);
        let short = SHORT.iter().find(|(_, names)| names.contains(&name));
        self.get(short.map_or(name, |(command, _)| command))
    }

    /// Whether `/<name>` runs one of these commands, by its name or a short one.
    pub fn takes(&self, name: &str) -> bool {
        self.named(&format!("/{name}")).is_some()
    }

    /// Takes the command `prompt` names again from its file, so that one edited since start or
    /// `/reload` runs as edited, its `next:` block included; one whose file no longer reads as
    /// that command stays as found.
    pub(super) fn refresh(&mut self, prompt: &str) {
        let Some(found) = self.named(prompt) else {
            return;
        };
        let name = found.name.clone();
        if let Some(current) = found.current() {
            let at = self.list.iter().position(|command| command.name == name);
            self.list[at.expect("named")] = current;
        }
    }

    /// The text a prompt sends when it runs a command, `None` when it runs none: `/<name> args`
    /// names a command, whose body takes the arguments.
    pub fn expand(&self, prompt: &str) -> Option<String> {
        let command = self.named(prompt)?;
        let rest = &prompt[1..];
        let args = rest
            .split_once(char::is_whitespace)
            .map_or("", |(_, args)| args);
        Some(command.framed(command.body_with(args)))
    }
}

/// The built-in set's commands typed without the set, as Claude Code and Codex name them: the
/// first name is the one the `/` list shows, the others are accepted too.
const SHORT: [(&str, &[&str]); 1] = [("scramjet:bug", &["bug", "feedback", "report-issue"])];

impl Command {
    /// The name the `/` list shows it by: its first name in `SHORT`, else its own.
    pub fn listed_name(&self) -> &str {
        SHORT
            .iter()
            .find(|(command, _)| *command == self.name)
            .map_or(&self.name, |(_, names)| names[0])
    }

    /// The command as its file says now, `None` when the file cannot be read or no longer
    /// parses as this command.
    pub(super) fn current(&self) -> Option<Command> {
        let content = fs::read_to_string(&self.path).ok()?;
        let (set, _) = self.name.split_once(':')?;
        let file = self.path.file_name()?.to_str()?;
        let command = parse(set, file, &content, &mut Vec::new()).ok()?;
        (command.name == self.name).then(|| Command {
            path: self.path.clone(),
            set_root: self.set_root.clone(),
            ..command
        })
    }

    /// Its body with its set's directory put for `${CLAUDE_PLUGIN_ROOT}`, then `args` split as
    /// Scramjet splits them and substituted.
    pub(super) fn body_with(&self, args: &str) -> String {
        substitute(
            &with_set_root(&self.body, &self.set_root),
            &split_args(args),
        )
    }

    /// `text` in a `<scramjet-command>` block naming it, unless it starts with one.
    pub(super) fn framed(&self, text: String) -> String {
        if text.starts_with("<scramjet-command") {
            return text;
        }
        format!(
            "<scramjet-command name=\"{}\">\n{text}\n</scramjet-command>",
            self.name
        )
    }
}

/// `text` with `directory` put for each `${CLAUDE_PLUGIN_ROOT}`, written with `/` on Windows too,
/// as a set's commands and agents name the scripts it ships.
pub(super) fn with_set_root(text: &str, directory: &Path) -> String {
    text.replace(
        "${CLAUDE_PLUGIN_ROOT}",
        &crate::os::forward_slashes(directory),
    )
}

/// The directories under `root`, by name. Links count as what they point to.
fn set_directories(root: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort();
    names
}

/// `name` in set `set`: `<set>:<name>` for a bare one, as given when it already starts with
/// `<set>:`, `None` when it names another set.
pub(super) fn qualified(set: &str, name: &str) -> Option<String> {
    match name.split_once(':') {
        None => Some(format!("{set}:{name}")),
        Some((prefix, _)) if prefix == set => Some(name.to_owned()),
        Some(_) => None,
    }
}

/// The `.md` files in `directory` with their contents, by file name. Unreadable files are skipped.
fn command_files(directory: &Path) -> Vec<(String, String)> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut files: Vec<(String, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let file = entry.file_name().into_string().ok()?;
            let path = entry.path();
            (file.ends_with(".md") && path.is_file()).then_some((file, path))
        })
        .collect();
    files.sort();
    files
        .into_iter()
        .filter_map(|(file, path)| Some((file, fs::read_to_string(path).ok()?)))
        .collect()
}

/// The command in `content`, the file `file` of set `set`, with Scramjet's notices about fields
/// it ignores added to `notices`; otherwise why Scramjet's loader rejects it, in its words.
fn parse(
    set: &str,
    file: &str,
    content: &str,
    notices: &mut Vec<String>,
) -> Result<Command, String> {
    let name = qualified(set, file.strip_suffix(".md").unwrap_or(file))
        .ok_or_else(|| format!("{file}: filename must not name another set than \"{set}\""))?;
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let (frontmatter, body) = split_frontmatter(content);
    let frontmatter = yaml::first(&frontmatter)
        .map_err(|error| format!("{file}: malformed frontmatter — {error}"))?;
    let next = Policy::parse(&frontmatter["next"])
        .map_err(|error| format!("{file}: invalid next block — {error}"))?;
    let field = |key: &str| {
        frontmatter[key]
            .as_str()
            .filter(|value| !value.trim().is_empty())
            .map(str::to_owned)
    };
    let described = field("description");
    let description = described.clone().unwrap_or_else(|| {
        let first = body.lines().find(|line| !line.trim().is_empty());
        let first = first.unwrap_or_default();
        match first.char_indices().nth(60) {
            Some((at, _)) => format!("{}...", &first[..at]),
            None => first.to_owned(),
        }
    });
    let delegate_only = match &frontmatter["delegate-only"] {
        Yaml::BadValue => false,
        Yaml::Boolean(true) => true,
        other => {
            notices.push(format!(
                "{file}: \"delegate-only\" must be exactly true when present (got {}; treated as \
 absent)",
                json(other)
            ));
            false
        }
    };
    let hidden = match &frontmatter["user-invocable"] {
        Yaml::BadValue => false,
        Yaml::Boolean(invocable) => !invocable,
        other => {
            notices.push(format!(
                "{file}: \"user-invocable\" must be true or false when present (got {}; \
 treated as absent)",
                json(other)
            ));
            false
        }
    };
    Ok(Command {
        name,
        path: PathBuf::from(file),
        description,
        described: described.is_some(),
        argument_hint: field("argument-hint").map(|hint| hint.trim().to_owned()),
        helper: hidden || delegate_only,
        body,
        next,
        set_root: PathBuf::new(),
    })
}

/// A YAML value as JavaScript's `JSON.stringify` writes it.
fn json(value: &Yaml) -> serde_json::Value {
    use serde_json::Value;
    match value {
        Yaml::String(text) => Value::String(text.clone()),
        Yaml::Integer(number) => Value::from(*number),
        Yaml::Real(text) => text
            .parse::<f64>()
            .ok()
            .and_then(serde_json::Number::from_f64)
            .map_or(Value::Null, Value::Number),
        Yaml::Boolean(value) => Value::Bool(*value),
        Yaml::Array(items) => items.iter().map(json).collect(),
        Yaml::Hash(entries) => entries
            .iter()
            .map(|(key, value)| (super::autonomy::yaml_key(key), json(value)))
            .collect(),
        _ => Value::Null,
    }
}

impl Policy {
    /// The policy of a `next:` value; `None` when there is none.
    fn parse(raw: &Yaml) -> Result<Option<Self>, String> {
        match raw {
            Yaml::BadValue | Yaml::Null => return Ok(None),
            Yaml::Hash(_) => {}
            _ => return Err("next must be a mapping".into()),
        }
        let mode = raw["mode"].as_str().ok_or("next.mode must be a string")?;
        let policy = match mode {
            "forced" => {
                let target = non_blank(&raw["target"])
                    .ok_or("next.target must be a non-empty string for mode: forced")?;
                Self::Forced { target }
            }
            "closed" => {
                let candidates = candidates(&raw["candidates"]).map_err(|e| format!("next.{e}"))?;
                if candidates.is_empty() {
                    return Err("next.candidates must not be empty for mode: closed".into());
                }
                Self::Closed { candidates }
            }
            "open" => {
                let candidates = candidates(&raw["candidates"]).map_err(|e| format!("next.{e}"))?;
                let blacklist = match &raw["blacklist"] {
                    Yaml::BadValue => Vec::new(),
                    Yaml::Array(entries) => entries
                        .iter()
                        .enumerate()
                        .map(|(index, entry)| {
                            non_blank(entry).ok_or_else(|| {
                                format!("next.blacklist[{index}] must be a non-empty string")
                            })
                        })
                        .collect::<Result<_, _>>()?,
                    _ => return Err("next.blacklist must be a list".into()),
                };
                Self::Open {
                    candidates,
                    blacklist,
                }
            }
            "ask" => Self::Ask {
                hint: optional_text(&raw["hint"]).map_err(|e| format!("next.{e}"))?,
            },
            other => return Err(format!("unknown next.mode: {other}")),
        };
        Ok(Some(policy))
    }
}

fn candidates(raw: &Yaml) -> Result<Vec<Candidate>, String> {
    let Yaml::Array(entries) = raw else {
        return Err("candidates must be a list".into());
    };
    let mut candidates = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        if !matches!(entry, Yaml::Hash(_)) {
            return Err(format!("candidates[{index}] must be a mapping"));
        }
        let name = non_blank(&entry["name"])
            .ok_or_else(|| format!("candidates[{index}].name must be a non-empty string"))?;
        let hint = optional_text(&entry["hint"]).map_err(|e| format!("candidates[{index}].{e}"))?;
        candidates.push(Candidate { name, hint });
    }
    Ok(candidates)
}

/// A string with more than blanks in it.
fn non_blank(value: &Yaml) -> Option<String> {
    value
        .as_str()
        .filter(|text| !text.trim().is_empty())
        .map(str::to_owned)
}

/// A `hint`: absent, or a string with more than blanks in it.
fn optional_text(value: &Yaml) -> Result<Option<String>, String> {
    match value {
        Yaml::BadValue => Ok(None),
        Yaml::String(text) if text.trim().is_empty() => {
            Err("hint must be a non-empty string when set".into())
        }
        Yaml::String(text) => Ok(Some(text.clone())),
        _ => Err("hint must be a string when set".into()),
    }
}

/// The frontmatter and the body after it, trimmed, as Scramjet's `parseFrontmatter` splits
/// them: the text must start with `---` and the frontmatter ends at the next line starting with
/// `---`. Otherwise the whole text is the body, as it is.
pub(super) fn split_frontmatter(content: &str) -> (String, String) {
    let content = content.replace("\r\n", "\n").replace('\r', "\n");
    match content.get(3..).and_then(|rest| rest.find("\n---")) {
        Some(end) if content.starts_with("---") => {
            let end = end + 3;
            let frontmatter = content.get(4..end).unwrap_or_default().to_owned();
            (frontmatter, content[end + 4..].trim().to_owned())
        }
        _ => (String::new(), content),
    }
}

/// The arguments of a command as Scramjet splits them: at spaces and tabs, where quotes group
/// words and are removed.
pub(super) fn split_args(text: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    for character in text.chars() {
        match quote {
            Some(open) if character == open => quote = None,
            Some(_) => current.push(character),
            None if character == '"' || character == '\'' => quote = Some(character),
            None if character == ' ' || character == '\t' => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            None => current.push(character),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

/// Scramjet's substitution: `$1`… first, then `${@:N}` and `${@:N:L}`, then `$ARGUMENTS` and `$@`.
/// Each pass runs over the whole text, as Scramjet's does.
fn substitute(body: &str, args: &[String]) -> String {
    let all = args.join(" ");
    let positional = replace_positional(body, args);
    let sliced = replace_slices(&positional, args);
    sliced.replace("$ARGUMENTS", &all).replace("$@", &all)
}

/// `$N` for the N-th argument (1-based); `$0` and arguments beyond the last are empty.
fn replace_positional(text: &str, args: &[String]) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('$') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            out.push('$');
            rest = after;
            continue;
        }
        let index: usize = after[..digits].parse().unwrap_or(0);
        if let Some(arg) = index.checked_sub(1).and_then(|index| args.get(index)) {
            out.push_str(arg);
        }
        rest = &after[digits..];
    }
    out.push_str(rest);
    out
}

/// `${@:N}` and `${@:N:L}`, bash-style: from the N-th argument (1-based, 0 meaning the first)
/// on, or L of them from there.
fn replace_slices(text: &str, args: &[String]) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("${@:") {
        out.push_str(&rest[..at]);
        let after = &rest[at + "${@:".len()..];
        match slice_spec(after) {
            Some((start, length, tail)) => {
                let end = length.map_or(args.len(), |length| start.saturating_add(length));
                let from = start.min(args.len());
                let to = end.min(args.len());
                out.push_str(&args[from..to].join(" "));
                rest = tail;
            }
            None => {
                out.push_str("${@:");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The `N` or `N:L` of a `${@:` slice and the text after its `}`; `start` is 0-based.
fn slice_spec(text: &str) -> Option<(usize, Option<usize>, &str)> {
    let (first, tail) = split_number(text)?;
    let (length, tail) = match tail.strip_prefix(':') {
        Some(after) => {
            let (length, tail) = split_number(after)?;
            (Some(length), tail)
        }
        None => (None, tail),
    };
    let tail = tail.strip_prefix('}')?;
    Some((first.saturating_sub(1), length, tail))
}

/// The decimal number at the start of `text` and the rest after it.
fn split_number(text: &str) -> Option<(usize, &str)> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let number = text[..digits].parse().unwrap_or(usize::MAX);
    Some((number, &text[digits..]))
}

#[cfg(test)]
mod tests;
