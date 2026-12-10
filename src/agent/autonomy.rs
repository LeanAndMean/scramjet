//! Scramjet's `autonomy.yaml`, as its `autonomy-settings.ts` reads it: `edges` say whether a
//! completed command's recommended next command runs at once (`chain`) or waits for the user
//! (`pause`), from the project's `.scramjet/autonomy.yaml`, then the global one; their
//! `publications` say whether a command's publication with a tool asks the user first, for the
//! command or all its set's commands (`<set>:*`). A command
//! set's `autonomy-defaults.yaml` gives its own commands' publication defaults, and edges it
//! suggests, which hold once the user applies them. `/settings` shows the edges of each
//! command's next steps (`NextSteps`) and its publications (`Approvals`), and changes them.

use super::Problem;
use super::commands::{Commands, Policy};
use super::tools::{shortened, write_replacing};
use super::yaml;
use std::path::{Path, PathBuf};
use yaml_rust2::Yaml;

mod lock;

/// The project's file, under its root.
const PROJECT_FILE: &str = ".scramjet/autonomy.yaml";

/// Whether a completed command's recommended next command runs at once or waits for the user.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
    Chain,
    Pause,
}

/// Whether a publication asks the user to approve it first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Publication {
    Ask,
    Auto,
}

/// One file's edges: each source command with its targets' settings, in the file's order.
pub(super) type Layer = Vec<(String, Vec<(String, Edge)>)>;

/// What a command set suggests to follow one of its commands' next steps, in its
/// `autonomy-defaults.yaml`. It holds only once the user applies it, as in Scramjet.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub edge: Edge,
    /// The set whose file suggests it.
    pub set: String,
}

/// Publication settings: each command with its tools' settings, in the file's order.
pub(super) type Publications = Vec<(String, Vec<(String, Publication)>)>;

/// The tools whose publications these settings are about.
const PUBLICATION_TOOLS: [&str; 4] = [
    "create_issue",
    "create_pr",
    "add_issue_comment",
    "add_pr_comment",
];

/// What an `autonomy.yaml` file says.
#[derive(Debug, Default, PartialEq)]
struct File {
    edges: Layer,
    publications: Publications,
}

/// The edge settings of both files, project first.
#[derive(Debug, Default)]
pub(super) struct Edges {
    layers: Vec<Layer>,
    /// Why a file was not used (then, as in Scramjet, neither is), and the commands a file names
    /// that are not registered.
    pub diagnostics: Vec<Problem>,
}

/// The project's file, under its `root`.
pub(super) fn project_path(root: &Path) -> PathBuf {
    crate::os::join(root, PROJECT_FILE)
}

/// Scramjet's global file: `$XDG_CONFIG_HOME/scramjet/autonomy.yaml`, else under `~/.config`.
pub(super) fn global_path() -> Option<PathBuf> {
    let config = crate::os::base_directory("XDG_CONFIG_HOME", ".config")?;
    Some(crate::os::join(&config, "scramjet/autonomy.yaml"))
}

impl Edges {
    /// Reads the project's file under `root`, then the global one; a missing file has no edges.
    /// Names that are not among `commands` are warned about, as Scramjet does.
    pub fn load(global: Option<&Path>, root: &Path, commands: &Commands) -> Self {
        let project = crate::os::join(root, PROJECT_FILE);
        let mut edges = Self::default();
        let mut invalid = false;
        for (scope, path) in [("project", Some(project.as_path())), ("global", global)] {
            let Some(path) = path else { continue };
            let note = |message: &str| {
                let text = format!("scramjet: {scope} ({}): {message}", path.display());
                Problem::in_file(text, path)
            };
            let ignored =
                |message: &str| note(&format!("{message}; edge settings ignored this dispatch"));
            if scope == "project"
                && let Some(owner) = crate::os::stranger(path, root)
            {
                let text = crate::os::left_out(path, owner);
                edges.diagnostics.push(Problem::in_file(text, path));
                continue;
            }
            match read(path) {
                Ok(None) => {}
                Ok(Some(file)) => {
                    let unknown = unknown_commands(&file, commands);
                    edges
                        .diagnostics
                        .extend(unknown.iter().map(|warning| note(warning)));
                    edges.layers.push(file.edges);
                }
                Err(message) => {
                    invalid = true;
                    edges.diagnostics.push(ignored(&message));
                }
            }
        }
        if invalid {
            edges.layers.clear();
        }
        edges
    }

    /// The setting for `source` → `target`: the project's before the global one, an exact
    /// target before `*`.
    pub fn resolve(&self, source: &str, target: &str) -> Option<Edge> {
        self.layers.iter().find_map(|layer| {
            let (_, targets) = layer.iter().find(|(name, _)| name == source)?;
            let setting = |wanted: &str| targets.iter().find(|(name, _)| name == wanted);
            setting(target)
                .or_else(|| setting("*"))
                .map(|(_, edge)| *edge)
        })
    }

    #[cfg(test)]
    pub fn parse(text: &str) -> Self {
        Self {
            layers: vec![parse(text).unwrap().edges],
            diagnostics: Vec::new(),
        }
    }
}

/// Which file a next step's setting is in: the project's, or the global one, for all projects.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scope {
    Project,
    Global,
}

/// The setting a next step goes by, and where it is from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setting {
    pub edge: Edge,
    pub scope: Scope,
    /// It is the file's setting for any other command (`*`).
    pub any_other: bool,
}

/// A command's next step, as `/settings` shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct NextStep {
    pub source: String,
    /// `None`: any other command, the files' `*`.
    pub target: Option<String>,
    /// The command always runs it next (`mode: forced`), whatever the files say.
    pub forced: bool,
    /// What the step goes by; `None`: autopilot decides.
    pub setting: Option<Setting>,
    /// The project's file has a setting of its own for it.
    pub in_project: bool,
    /// The global file has a setting of its own for it.
    pub in_global: bool,
    /// What a command set suggests for it.
    pub suggested: Option<Suggestion>,
}

impl NextStep {
    /// What its set suggests, when applying that would change what follows: neither file has a
    /// setting of its own for it, and what applies now is not that.
    pub fn suggestion(&self) -> Option<&Suggestion> {
        let suggested = self.suggested.as_ref()?;
        let own = self.forced || self.in_project || self.in_global;
        let applies = self.setting.map(|setting| setting.edge);
        (!own && applies != Some(suggested.edge)).then_some(suggested)
    }
}

/// The next steps of the commands that have them, and the files their settings are in.
#[derive(Debug)]
pub struct NextSteps {
    pub steps: Vec<NextStep>,
    pub project: PathBuf,
    pub global: Option<PathBuf>,
    /// Why a file cannot be used, shortened; then neither is, as in Scramjet.
    pub problems: Vec<String>,
}

impl NextSteps {
    /// Each candidate of each command's `next:` policy (its target when forced) and, where a
    /// file sets or a set suggests one, its `*`, with the setting that applies to it, read
    /// afresh.
    pub(super) fn load(global: Option<&Path>, root: &Path, commands: &Commands) -> Self {
        let project = crate::os::join(root, PROJECT_FILE);
        let mut problems = Vec::new();
        let mut load = |path: Option<&Path>, in_project| {
            let path = path?;
            if in_project && let Some(owner) = crate::os::stranger(path, root) {
                problems.push(crate::os::left_out(Path::new(&shown_path(path)), owner));
                return None;
            }
            read(path).unwrap_or_else(|message| {
                problems.push(format!("{}: {message}", shown_path(path)));
                None
            })
        };
        let in_project = &load(Some(&project), true).unwrap_or_default();
        let in_global = &load(global, false).unwrap_or_default();
        let mut steps = Vec::new();
        for command in commands.list() {
            let source = &command.name;
            let candidates = match &command.next {
                Some(Policy::Forced { target }) => {
                    steps.push(NextStep {
                        source: source.clone(),
                        target: Some(target.clone()),
                        forced: true,
                        setting: None,
                        in_project: false,
                        in_global: false,
                        suggested: None,
                    });
                    continue;
                }
                Some(Policy::Closed { candidates } | Policy::Open { candidates, .. }) => candidates,
                Some(Policy::Ask { .. }) | None => continue,
            };
            let mut targets: Vec<Option<&str>> = Vec::new();
            for candidate in candidates {
                if !targets.contains(&Some(candidate.name.as_str())) {
                    targets.push(Some(&candidate.name));
                }
            }
            if [in_project, in_global]
                .iter()
                .any(|file| exact(file, source, "*").is_some())
                || commands.suggested(source, "*").is_some()
            {
                targets.push(None);
            }
            for target in targets {
                let key = target.unwrap_or("*");
                let setting = problems.is_empty().then(|| {
                    [(in_project, Scope::Project), (in_global, Scope::Global)]
                        .into_iter()
                        .find_map(|(file, scope)| {
                            let own = exact(file, source, key).map(|edge| (edge, false));
                            let other = || exact(file, source, "*").map(|edge| (edge, true));
                            let (edge, any_other) = own.or_else(other)?;
                            Some(Setting {
                                edge,
                                scope,
                                any_other,
                            })
                        })
                });
                steps.push(NextStep {
                    source: source.clone(),
                    target: target.map(str::to_owned),
                    forced: false,
                    setting: setting.flatten(),
                    in_project: exact(in_project, source, key).is_some(),
                    in_global: exact(in_global, source, key).is_some(),
                    suggested: commands.suggested(source, key).cloned(),
                });
            }
        }
        Self {
            steps,
            project,
            global: global.map(Path::to_path_buf),
            problems,
        }
    }

    /// The steps whose suggestion would change what follows them, none while a file cannot be
    /// used.
    pub fn suggested(&self) -> Vec<&NextStep> {
        match self.problems.is_empty() {
            true => (self.steps.iter())
                .filter(|step| step.suggestion().is_some())
                .collect(),
            false => Vec::new(),
        }
    }
}

/// The key of a publication setting for every top-level command of `set`.
pub(super) fn whole_set(set: &str) -> String {
    format!("{set}:*")
}

/// The command set a command is from, which its name begins with.
pub(super) fn set_of(command: &str) -> &str {
    command.split_once(':').map_or(command, |(set, _)| set)
}

/// The user's publication setting that applies, and where it is from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chosen {
    pub publication: Publication,
    pub scope: Scope,
    /// It is the user's setting for all the set's commands (`<set>:*`).
    pub whole_set: bool,
}

/// The publications with one tool of one command, or of all a set's commands, as `/settings`
/// shows them.
#[derive(Clone, Debug, PartialEq)]
pub struct Approval {
    pub set: String,
    /// `None`: all the set's top-level commands.
    pub command: Option<String>,
    pub tool: &'static str,
    /// The user's setting that applies.
    pub setting: Option<Chosen>,
    /// The project's file has a setting of its own for it.
    pub in_project: bool,
    /// The global file has a setting of its own for it.
    pub in_global: bool,
    /// What the command's set says; with no setting of the user's either, the publication asks.
    pub default: Option<Publication>,
}

impl Approval {
    /// What applies to a publication in the project's own repository, as the publication tools
    /// decide it: the user's setting, else the set's, else ask.
    pub fn applies(&self) -> Publication {
        (self.setting.map(|chosen| chosen.publication))
            .or(self.default)
            .unwrap_or(Publication::Ask)
    }

    /// The key its own setting has in the files.
    pub fn key(&self) -> String {
        self.command.clone().unwrap_or_else(|| whole_set(&self.set))
    }
}

/// The publications of every loaded set's top-level commands (not helpers), whatever their
/// `allowed-tools` say: for each set, each tool for all its commands, then each command's.
#[derive(Debug)]
pub struct Approvals {
    pub list: Vec<Approval>,
    /// The project's file.
    pub project: PathBuf,
    /// The file for all projects.
    pub global: Option<PathBuf>,
    /// Why a file cannot be used, shortened; then every publication asks.
    pub problems: Vec<String>,
}

/// The publication settings of the project's file and the global one, as they are used: a
/// project file another user owns is left out, as the edges leave it out.
struct Files {
    project: Publications,
    global: Publications,
    problems: Vec<String>,
}

impl Files {
    fn read(global: Option<&Path>, root: &Path) -> Self {
        let project = crate::os::join(root, PROJECT_FILE);
        let mut problems = Vec::new();
        let mut load = |path: Option<&Path>, in_project: bool| {
            let path = path?;
            if in_project && let Some(owner) = crate::os::stranger(path, root) {
                problems.push(crate::os::left_out(Path::new(&shown_path(path)), owner));
                return None;
            }
            read(path).unwrap_or_else(|message| {
                problems.push(format!("{}: {message}", shown_path(path)));
                None
            })
        };
        let project = load(Some(&project), true).unwrap_or_default();
        let global = load(global, false).unwrap_or_default();
        Self {
            project: project.publications,
            global: global.publications,
            problems,
        }
    }

    /// The user's setting for `command`'s publications with `tool`: the project's before the
    /// global one, in each the command's own before its set's.
    fn resolve(&self, command: &str, tool: &str) -> Option<Chosen> {
        let set = whole_set(set_of(command));
        [
            (&self.project, Scope::Project),
            (&self.global, Scope::Global),
        ]
        .into_iter()
        .find_map(|(file, scope)| {
            let own = lookup(file, command, tool).map(|publication| (publication, false));
            let set = || lookup(file, &set, tool).map(|publication| (publication, true));
            let (publication, whole_set) = own.or_else(set)?;
            Some(Chosen {
                publication,
                scope,
                whole_set,
            })
        })
    }
}

/// The user's setting for `command`'s publications with `tool` in the project's own repository,
/// read afresh from the project's file under `root` and the `global` one; an error when either
/// cannot be used.
pub(super) fn publication_setting(
    global: Option<&Path>,
    root: &Path,
    command: &str,
    tool: &str,
) -> Result<Option<Publication>, String> {
    let files = Files::read(global, root);
    if !files.problems.is_empty() {
        return Err(files.problems.join("; "));
    }
    Ok(files
        .resolve(command, tool)
        .map(|chosen| chosen.publication))
}

impl Approvals {
    /// Read afresh, as the publication tools read the settings at each call.
    pub(super) fn load(global: Option<&Path>, root: &Path, commands: &Commands) -> Self {
        let files = Files::read(global, root);
        let usable = files.problems.is_empty();
        let mut list = Vec::new();
        let top: Vec<_> = (commands.list().iter())
            .filter(|command| !command.helper)
            .collect();
        let mut sets: Vec<&str> = Vec::new();
        for command in &top {
            if !sets.contains(&set_of(&command.name)) {
                sets.push(set_of(&command.name));
            }
        }
        for set in sets {
            let key = whole_set(set);
            for tool in PUBLICATION_TOOLS {
                let setting = (usable.then(|| {
                    [
                        (&files.project, Scope::Project),
                        (&files.global, Scope::Global),
                    ]
                    .into_iter()
                    .find_map(|(file, scope)| {
                        Some(Chosen {
                            publication: lookup(file, &key, tool)?,
                            scope,
                            whole_set: true,
                        })
                    })
                }))
                .flatten();
                list.push(Approval {
                    set: set.to_owned(),
                    command: None,
                    tool,
                    setting,
                    in_project: lookup(&files.project, &key, tool).is_some(),
                    in_global: lookup(&files.global, &key, tool).is_some(),
                    default: None,
                });
            }
            for command in top.iter().filter(|command| set_of(&command.name) == set) {
                for tool in PUBLICATION_TOOLS {
                    let name = &command.name;
                    list.push(Approval {
                        set: set.to_owned(),
                        command: Some(name.clone()),
                        tool,
                        setting: (usable.then(|| files.resolve(name, tool))).flatten(),
                        in_project: lookup(&files.project, name, tool).is_some(),
                        in_global: lookup(&files.global, name, tool).is_some(),
                        default: commands.publication_default(name, tool),
                    });
                }
            }
        }
        Self {
            list,
            project: crate::os::join(root, PROJECT_FILE),
            global: global.map(Path::to_path_buf),
            problems: files.problems,
        }
    }

    /// The commands' rows, without the sets'.
    pub fn commands(&self) -> impl Iterator<Item = &Approval> {
        self.list
            .iter()
            .filter(|approval| approval.command.is_some())
    }
}

/// Sets whether the publications with `tool` of the command or set (`<set>:*`) `key` names ask
/// first: in the file of the chosen scope, and for all projects without the project's own
/// setting, which would hide it here; with no choice, neither file keeps a setting for it.
pub(super) fn choose_publication(
    global: Option<&Path>,
    root: &Path,
    key: &str,
    tool: &str,
    choice: Option<(Publication, Scope)>,
) -> Result<(), String> {
    let project = crate::os::join(root, PROJECT_FILE);
    let global = || global.ok_or("no file for all projects: HOME is not set");
    let change = |path: &Path, publication: Option<Publication>| {
        update(path, |file| {
            if lookup(&file.publications, key, tool) == publication {
                return false;
            }
            set(&mut file.publications, key, tool, publication);
            true
        })
    };
    match choice {
        Some((publication, Scope::Project)) => change(&project, Some(publication)),
        Some((publication, Scope::Global)) => {
            change(global()?, Some(publication))?;
            change(&project, None)
        }
        None => {
            change(&project, None)?;
            match global() {
                Ok(path) => change(path, None),
                Err(_) => Ok(()),
            }
        }
    }
}

/// The setting `file` has for `source` → `target` itself.
fn exact(file: &File, source: &str, target: &str) -> Option<Edge> {
    let (_, targets) = file.edges.iter().find(|(name, _)| name == source)?;
    let (_, edge) = targets.iter().find(|(name, _)| name == target)?;
    Some(*edge)
}

/// Sets what follows `source` when it recommends `target` (`None`: any other command): `edge`
/// in the file of `scope`, and for all projects without the project's own setting, which would
/// hide it here; with no edge, neither file keeps a setting for it, and autopilot decides.
pub(super) fn choose(
    global: Option<&Path>,
    root: &Path,
    (source, target): (&str, Option<&str>),
    choice: Option<(Edge, Scope)>,
) -> Result<(), String> {
    let project = crate::os::join(root, PROJECT_FILE);
    let target = target.unwrap_or("*");
    let global = || global.ok_or("no file for all projects: HOME is not set");
    match choice {
        Some((edge, Scope::Project)) => change(&project, source, target, Some(edge)),
        Some((edge, Scope::Global)) => {
            change(global()?, source, target, Some(edge))?;
            change(&project, source, target, None)
        }
        None => {
            change(&project, source, target, None)?;
            match global() {
                Ok(path) => change(path, source, target, None),
                Err(_) => Ok(()),
            }
        }
    }
}

/// Saves the suggestions of `steps` in the file of `scope` where it has no setting of its own
/// for them, as Scramjet's `applyRecommendations` adds only what is missing; how many it saved.
pub(super) fn apply(
    global: Option<&Path>,
    root: &Path,
    steps: &[&NextStep],
    scope: Scope,
) -> Result<usize, String> {
    let path = match scope {
        Scope::Project => crate::os::join(root, PROJECT_FILE),
        Scope::Global => {
            let global = global.ok_or("no file for all projects: HOME is not set")?;
            global.to_path_buf()
        }
    };
    let mut applied = 0;
    update(&path, |file| {
        for step in steps {
            let target = step.target.as_deref().unwrap_or("*");
            if let Some(suggestion) = step.suggestion()
                && exact(file, &step.source, target).is_none()
            {
                set(&mut file.edges, &step.source, target, Some(suggestion.edge));
                applied += 1;
            }
        }
        applied > 0
    })?;
    Ok(applied)
}

/// Sets `source` → `target` to `edge` in the file at `path`, or takes it out.
fn change(path: &Path, source: &str, target: &str, edge: Option<Edge>) -> Result<(), String> {
    update(path, |file| {
        if exact(file, source, target) == edge {
            return false;
        }
        set(&mut file.edges, source, target, edge);
        true
    })
}

/// Sets `name`'s setting for `key` among `entries` to `value`, or takes it out, with a command
/// left with none.
fn set<T>(entries: &mut Vec<(String, Vec<(String, T)>)>, name: &str, key: &str, value: Option<T>) {
    let at = match entries.iter().position(|(known, _)| known == name) {
        Some(at) => at,
        None => {
            entries.push((name.to_owned(), Vec::new()));
            entries.len() - 1
        }
    };
    let settings = &mut entries[at].1;
    match (settings.iter_mut().find(|(known, _)| known == key), value) {
        (Some((_, known)), Some(value)) => *known = value,
        (None, Some(value)) => settings.push((key.to_owned(), value)),
        (_, None) => settings.retain(|(known, _)| known != key),
    }
    entries.retain(|(_, settings)| !settings.is_empty());
}

/// Changes the file at `path` as `change` does, when it says it changed it. A file that would
/// not change is not written, and one left with no settings is removed, as Scramjet removes it.
fn update(path: &Path, change: impl FnOnce(&mut File) -> bool) -> Result<(), String> {
    let shown = shown_path(path);
    lock::locked(path, || {
        let mut file = read(path)?.unwrap_or_default();
        if !change(&mut file) {
            return Ok(());
        }
        let written = match file.edges.is_empty() && file.publications.is_empty() {
            true => std::fs::remove_file(path),
            false => write_replacing(path, &serialized(&file)),
        };
        written.map_err(|error| error.to_string())
    })
    .map_err(|message| format!("{shown}: {message}"))
}

/// A file's settings in Scramjet's layout, in their order.
fn serialized(file: &File) -> String {
    fn section<T>(
        name: &str,
        entries: &[(String, Vec<(String, T)>)],
        value: fn(&T) -> &str,
    ) -> String {
        let mut text = String::new();
        for (command, settings) in entries.iter().filter(|(_, settings)| !settings.is_empty()) {
            text += &format!("  {}:\n", yaml_scalar(command));
            for (name, setting) in settings {
                text += &format!("    {}: {}\n", yaml_scalar(name), value(setting));
            }
        }
        match text.is_empty() {
            true => text,
            false => format!("{name}:\n{text}"),
        }
    }
    let edge = |edge: &Edge| match edge {
        Edge::Chain => "chain",
        Edge::Pause => "pause",
    };
    let publication = |publication: &Publication| match publication {
        Publication::Ask => "always-ask",
        Publication::Auto => "auto-approve",
    };
    section("edges", &file.edges, edge) + &section("publications", &file.publications, publication)
}

/// `name` as a YAML key that reads back as it is: plain when it is a name such as `rs:loop` or
/// `create_pr`, else double-quoted (JSON's quoting is YAML's).
fn yaml_scalar(name: &str) -> String {
    let plain = name.starts_with(|c: char| c.is_ascii_alphabetic())
        && (name.chars()).all(|c| c.is_ascii_alphanumeric() || "_-.:/".contains(c))
        && !name.ends_with(':')
        && !["true", "false", "null", "yes", "no", "on", "off", "y", "n"]
            .contains(&name.to_ascii_lowercase().as_str());
    match plain {
        true => name.to_owned(),
        false => serde_json::to_string(name).unwrap_or_default(),
    }
}

fn shown_path(path: &Path) -> String {
    shortened(&path.display().to_string())
}

/// The setting for `command` and `tool` among `publications`.
pub(super) fn lookup(
    publications: &Publications,
    command: &str,
    tool: &str,
) -> Option<Publication> {
    let (_, tools) = publications.iter().find(|(name, _)| name == command)?;
    tools
        .iter()
        .find(|(name, _)| name == tool)
        .map(|(_, setting)| *setting)
}

/// The edges an `autonomy-defaults.yaml` file suggests and its publication defaults, as
/// Scramjet's `parseAutonomyRecommendations` reads them: what it cannot use is skipped, with a
/// warning where Scramjet gives one.
pub(super) fn defaults(
    text: &str,
    warnings: &mut Vec<String>,
) -> Result<(Layer, Publications), String> {
    let document = load(text)?;
    if !matches!(document, Yaml::Hash(_)) {
        return Ok(Default::default());
    }
    let mut edges = Vec::new();
    if let Yaml::Hash(sources) = &document["edges"] {
        for (source, targets) in sources {
            let Yaml::Hash(targets) = targets else {
                continue;
            };
            let source = yaml_key(source);
            let mut settings = Vec::new();
            for (target, setting) in targets {
                let target = yaml_key(target);
                match setting.as_str() {
                    Some("chain") => settings.push((target, Edge::Chain)),
                    Some("pause") => settings.push((target, Edge::Pause)),
                    Some("default") | None => {}
                    Some(value) => warnings.push(format!(
                        "unknown autonomy recommendation value \"{value}\" for edge {source} → \
                         {target} (expected: chain, pause, default)"
                    )),
                }
            }
            if !settings.is_empty() {
                edges.push((source, settings));
            }
        }
    }
    let values = [
        ("require-approval", Publication::Ask),
        ("auto-approve", Publication::Auto),
    ];
    let publications = publications(&document["publications"], values, &mut |message| {
        warnings.push(message);
        Ok(())
    })?;
    Ok((edges, publications))
}

/// The file at `path`, `None` when there is none, or why it cannot be used.
fn read(path: &Path) -> Result<Option<File>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(&text).map(Some),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("autonomy.yaml: failed to load config: {error}")),
    }
}

/// The commands a file names that are not registered, as Scramjet's `validateConfig` words them.
fn unknown_commands(file: &File, commands: &Commands) -> Vec<String> {
    let mut warnings = unknown_in_edges(&file.edges, commands);
    for (command, _) in &file.publications {
        let known = match command.strip_suffix(":*") {
            Some(set) => (commands.list().iter()).any(|known| set_of(&known.name) == set),
            None => commands.get(command).is_some(),
        };
        if !known {
            warnings.push(format!("unknown publication command \"{command}\""));
        }
    }
    warnings
}

/// The commands `edges` name that are not registered.
pub(super) fn unknown_in_edges(edges: &Layer, commands: &Commands) -> Vec<String> {
    let unknown = |name: &str| commands.get(name).is_none();
    let mut warnings = Vec::new();
    for (source, targets) in edges {
        if unknown(source) {
            warnings.push(format!("unknown source command \"{source}\""));
        }
        for (target, _) in targets {
            if target != "*" && unknown(target) {
                warnings.push(format!("unknown target command \"{target}\" (in {source})"));
            }
        }
    }
    warnings
}

fn load(text: &str) -> Result<Yaml, String> {
    yaml::first(text).map_err(|error| format!("autonomy.yaml: failed to load config: {error}"))
}

/// A file's settings, with Scramjet's errors for what it rejects.
fn parse(text: &str) -> Result<File, String> {
    let document = load(text)?;
    let root = match &document {
        Yaml::Null => return Ok(File::default()),
        Yaml::Hash(root) => root,
        _ => return Err("autonomy.yaml: root must be a map".into()),
    };
    let key = |yaml: &Yaml| yaml_key(yaml);
    if let Some(unknown) = root
        .keys()
        .map(key)
        .find(|k| k != "edges" && k != "publications")
    {
        return Err(format!("autonomy.yaml: unknown top-level key {unknown}"));
    }
    let values = [
        ("always-ask", Publication::Ask),
        ("auto-approve", Publication::Auto),
    ];
    let publications = publications(&document["publications"], values, &mut |message| {
        Err(format!("autonomy.yaml: {message}"))
    })?;
    let sources = match &document["edges"] {
        Yaml::BadValue | Yaml::Null => {
            return Ok(File {
                edges: Vec::new(),
                publications,
            });
        }
        Yaml::Hash(sources) => sources,
        _ => return Err("autonomy.yaml: edges must be a command map".into()),
    };
    let mut edges = Vec::new();
    for (source, targets) in sources {
        let source = key(source);
        let Yaml::Hash(targets) = targets else {
            return Err(format!(
                "autonomy.yaml: edge settings for {source} must be a target map"
            ));
        };
        let mut settings = Vec::new();
        for (target, setting) in targets {
            let target = key(target);
            let edge = match setting.as_str() {
                Some("chain") => Edge::Chain,
                Some("pause") => Edge::Pause,
                _ => {
                    return Err(format!(
                        "autonomy.yaml: invalid edge setting {} for {source} → {target}",
                        shown(setting)
                    ));
                }
            };
            settings.push((target, edge));
        }
        edges.push((source, settings));
    }
    Ok(File {
        edges,
        publications,
    })
}

/// A `publications` map whose settings are named as `values` names them, as Scramjet's
/// `parsePublicationMap` reads it; `invalid` decides whether what it cannot use is an error.
fn publications(
    value: &Yaml,
    values: [(&str, Publication); 2],
    invalid: &mut dyn FnMut(String) -> Result<(), String>,
) -> Result<Publications, String> {
    let commands = match value {
        Yaml::BadValue | Yaml::Null => return Ok(Vec::new()),
        Yaml::Hash(commands) => commands,
        _ => {
            invalid("publications must be a command map".into())?;
            return Ok(Vec::new());
        }
    };
    let mut publications = Vec::new();
    for (command, tools) in commands {
        let command = yaml_key(command);
        let Yaml::Hash(tools) = tools else {
            invalid(format!(
                "publication settings for {command} must be a tool map"
            ))?;
            continue;
        };
        let mut settings = Vec::new();
        for (tool, setting) in tools {
            let tool = yaml_key(tool);
            if !PUBLICATION_TOOLS.contains(&tool.as_str()) {
                invalid(format!("unknown publication tool {tool} for {command}"))?;
                continue;
            }
            match values
                .iter()
                .find(|(name, _)| setting.as_str() == Some(name))
            {
                Some((_, publication)) => settings.push((tool, *publication)),
                None => invalid(format!(
                    "invalid publication setting {} for {command} → {tool}",
                    shown(setting)
                ))?,
            }
        }
        if !settings.is_empty() {
            publications.push((command, settings));
        }
    }
    Ok(publications)
}

/// A setting's value as Scramjet's messages show it.
fn shown(setting: &Yaml) -> String {
    setting
        .as_str()
        .map_or_else(|| format!("{setting:?}"), str::to_owned)
}

/// A map key as JavaScript's object keys see it: its text.
pub(super) fn yaml_key(key: &Yaml) -> String {
    match key {
        Yaml::String(text) | Yaml::Real(text) => text.clone(),
        Yaml::Integer(number) => number.to_string(),
        Yaml::Boolean(value) => value.to_string(),
        _ => "null".into(),
    }
}

#[cfg(test)]
mod tests;
