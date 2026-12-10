//! Skills, as Pi loads them (Scramjet's `docs/skills.md`): a directory with a `SKILL.md`, or a
//! `.md` file at the top of a `.scramjet/skills` directory. The instructions list them for the
//! model to read when a task matches, and `/skill:<name> args` sends one's instructions.
use super::Problem;
use super::claude_commands::{self, Variables};
use super::commands::{Origin, Set, split_frontmatter};
use super::yaml;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};
use yaml_rust2::Yaml;

/// The Agent Skills standard's limits, which Pi only warns about.
const MAX_NAME: usize = 64;
const MAX_DESCRIPTION: usize = 1024;

#[derive(Clone, Debug)]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub path: PathBuf,
    /// Listed in the instructions; `disable-model-invocation: true` leaves it to `/skill:`.
    pub listed: bool,
    /// Found in one of Claude Code's `skills` directories, so `/skill:` expands it as Claude Code
    /// does: arguments and variables substituted, its shell commands run.
    pub claude: bool,
}

/// What the command line says about skills, as Scramjet's `--skill` and `--no-skills`.
#[derive(Clone, Debug, Default)]
pub struct SkillOptions {
    /// `--skill`: files and directories looked in after all the others.
    pub paths: Vec<PathBuf>,
    /// `--no-skills`: only those `paths`, none found by default or listed in the settings.
    pub no_skills: bool,
}

/// The skills a session has, in order of precedence, and why files were skipped.
#[derive(Clone, Debug, Default)]
pub struct Skills {
    list: Vec<Skill>,
    warnings: Vec<Problem>,
}

/// A place skills are looked for.
#[derive(Debug, PartialEq)]
enum Place {
    /// Looked for when it exists; `.md` files at its top are skills when `top_files`.
    Directory { top_files: bool },
    /// One of Claude Code's `skills` directories, looked for when it exists.
    Claude,
    /// The `skills` directory of a Claude Code plugin, as `Claude`, each skill named
    /// `PLUGIN:NAME` by the plugin's name.
    Plugin(String),
    /// A file or directory the settings' `skills` list, which should exist.
    Listed,
    /// A file or directory `--skill` names, which should exist.
    Given,
}

/// The directories other agents read skills from, in a project and its parents and in the home
/// directory: the Agent Skills standard's (Pi's and Codex's) and Claude Code's.
const AGENTS: &str = ".agents/skills";
const CLAUDE: &str = ".claude/skills";

/// `places_of` with Claude Code's directory in `home`.
#[cfg(test)]
fn places(
    listed: &[PathBuf],
    sets: &[PathBuf],
    options: &SkillOptions,
    root: &Path,
    agent_directory: Option<&Path>,
    home: Option<&Path>,
) -> Vec<(PathBuf, Place)> {
    let claude = home.map(|home| crate::os::join(home, ".claude"));
    let user = User {
        home,
        claude: claude.as_deref(),
    };
    let sets: Vec<(Vec<PathBuf>, Option<String>)> = (sets.iter())
        .map(|set| (vec![crate::os::join(set, "skills")], None))
        .collect();
    places_of(listed, &sets, options, root, agent_directory, user, true)
}

/// The user's home directory and Claude Code's, `~/.claude` unless `CLAUDE_CONFIG_DIR` moves it.
#[derive(Clone, Copy)]
struct User<'a> {
    home: Option<&'a Path>,
    claude: Option<&'a Path>,
}

/// Where Pi looks, first wins: the project's `.scramjet/skills`, then the `.agents/skills` and
/// Claude Code's `.claude/skills` of the project and the directories above it up to its Git
/// root, the settings' `listed` paths, the `skills` directories of the command sets (as a Claude
/// Code plugin's; those of Claude Code's plugins where their marketplace entry or `plugin.json`
/// says, named with a plugin's name), then the user's `skills` in Scramjet's agent directory, `~/.agents/skills`
/// and the `skills` of Claude Code's directory (with `--bare`, none of them, and never as a
/// project's); then, as Scramjet's, the paths `--skill` gives, which are all with `--no-skills`.
/// Without `claude`, none of Claude Code's own `skills` directories.
fn places_of(
    listed: &[PathBuf],
    sets: &[(Vec<PathBuf>, Option<String>)],
    options: &SkillOptions,
    root: &Path,
    agent_directory: Option<&Path>,
    user: User,
    claude: bool,
) -> Vec<(PathBuf, Place)> {
    let given = (options.paths.iter()).map(|path| (path.clone(), Place::Given));
    if options.no_skills {
        return given.collect();
    }
    let nested = |path| (path, nested_place());
    let theirs = |home: Option<&Path>, claude: Option<&Path>| -> Vec<PathBuf> {
        let agents = home.map(|home| crate::os::join(home, AGENTS));
        let claude = claude.map(|claude| crate::os::join(claude, "skills"));
        agents.into_iter().chain(claude).collect()
    };
    let users = theirs(user.home, user.claude);
    // The project's path is the real one, which a home reached through a symlink is not.
    let real = |path: Option<&Path>| {
        let path = path?;
        (crate::os::canonicalize(path).ok()).or_else(|| {
            let parent = crate::os::canonicalize(path.parent()?).ok()?;
            Some(parent.join(path.file_name()?))
        })
    };
    let (real_home, real_claude) = (real(user.home), real(user.claude));
    let reals = theirs(real_home.as_deref(), real_claude.as_deref());
    let mut places = vec![(
        crate::os::join(root, ".scramjet/skills"),
        Place::Directory { top_files: true },
    )];
    for directory in root.ancestors() {
        for (shared, place) in [(AGENTS, nested_place()), (CLAUDE, Place::Claude)] {
            let skills = crate::os::join(directory, shared);
            if !users.contains(&skills) && !reals.contains(&skills) {
                places.push((skills, place));
            }
        }
        if directory.join(".git").exists() {
            break;
        }
    }
    places.extend(listed.iter().map(|path| (path.clone(), Place::Listed)));
    for (skills, plugin) in sets {
        places.extend(skills.iter().map(|skills| match plugin {
            Some(plugin) => (skills.clone(), Place::Plugin(plugin.clone())),
            None => nested(skills.clone()),
        }));
    }
    if let Some(directory) = agent_directory {
        places.push((
            directory.join("skills"),
            Place::Directory { top_files: true },
        ));
    }
    if !super::bare() {
        let places_of = [nested_place(), Place::Claude];
        places.extend(users.into_iter().zip(places_of));
    }
    places.extend(given);
    if !claude {
        places.retain(|(_, place)| *place != Place::Claude);
    }
    places
}

fn nested_place() -> Place {
    Place::Directory { top_files: false }
}

impl Skills {
    /// The skills of a session in `root`, with the settings' `listed` files and directories,
    /// the command `sets`' own and the command line's `options`, and with `claude` those of
    /// Claude Code's own `skills` directories.
    pub fn discover(
        listed: &[PathBuf],
        sets: &[Set],
        options: &SkillOptions,
        root: &Path,
        own: bool,
    ) -> Self {
        let agent_directory = super::login::config_directory().filter(|_| !super::bare());
        let (home, claude) = (std::env::home_dir(), super::login::claude_directory());
        let sets: Vec<(Vec<PathBuf>, Option<String>)> = (sets.iter())
            .map(|set| {
                let plugin = (set.origin == Origin::ClaudeCode).then(|| set.name.clone());
                let skills = (set.skills.clone())
                    .unwrap_or_else(|| vec![crate::os::join(&set.directory, "skills")]);
                (skills, plugin)
            })
            .collect();
        let user = User {
            home: home.as_deref(),
            claude: claude.as_deref(),
        };
        Self::load(
            &places_of(
                listed,
                &sets,
                options,
                root,
                agent_directory.as_deref(),
                user,
                own,
            ),
            root,
        )
    }

    fn load(places: &[(PathBuf, Place)], root: &Path) -> Self {
        let mut found = Self::default();
        let mut loaded = HashSet::new();
        for (path, place) in places {
            let files = match place {
                Place::Directory { .. } | Place::Claude | Place::Plugin(_)
                    if let Some(owner) = crate::os::stranger(path, root) =>
                {
                    let text = crate::os::left_out(path, owner);
                    found.warnings.push(Problem::in_file(text, path));
                    continue;
                }
                Place::Directory { top_files } => skill_files(path, *top_files),
                Place::Claude | Place::Plugin(_) => skill_files(path, false),
                _ if path.is_dir() => skill_files(path, true),
                _ if path.is_file() && path.extension() == Some("md".as_ref()) => {
                    vec![path.clone()]
                }
                _ => {
                    let wrong = match path.exists() {
                        true => "is not a markdown file",
                        false => "does not exist",
                    };
                    let shown = path.display();
                    found.warnings.push(match place {
                        Place::Given => {
                            Problem::new(format!("skill path given with --skill {wrong}: {shown}"))
                        }
                        _ => Problem::in_settings(format!("skill path {wrong}: {shown}")),
                    });
                    continue;
                }
            };
            for file in files {
                // The same file reached again, through a link or another place, is no collision.
                if !loaded.insert(file.canonicalize().unwrap_or_else(|_| file.clone())) {
                    continue;
                }
                let mut warnings = Vec::new();
                let claude = matches!(place, Place::Claude | Place::Plugin(_));
                let mut loaded = load_skill(&file, claude, &mut warnings);
                if let (Place::Plugin(plugin), Some(skill)) = (place, &mut loaded) {
                    skill.name = format!("{plugin}:{}", skill.name);
                }
                let in_file = |text| Problem::in_file(text, &file);
                found.warnings.extend(warnings.into_iter().map(in_file));
                let Some(skill) = loaded else {
                    continue;
                };
                match found.list.iter().find(|known| known.name == skill.name) {
                    // A copy, as a project keeps for Codex in `.agents` and Claude Code in
                    // `.claude`, is no collision either.
                    Some(known) if same_content(&known.path, &file) => {}
                    Some(known) => found.warnings.push(Problem::in_file(
                        format!(
                            "skipping skill {} at {}: name already loaded from {}",
                            skill.name,
                            file.display(),
                            known.path.display()
                        ),
                        &file,
                    )),
                    None => found.list.push(skill),
                }
            }
        }
        found
    }

    /// The skills in `directory`, as found in a `.scramjet/skills` directory.
    #[cfg(test)]
    pub(super) fn in_directory(directory: &Path) -> Self {
        Self::load(
            &[(
                directory.to_path_buf(),
                Place::Directory { top_files: true },
            )],
            directory,
        )
    }

    /// The skills in `directory`, as found in a `.claude/skills` directory.
    #[cfg(test)]
    pub(super) fn of_claude(directory: &Path) -> Self {
        Self::load(&[(directory.to_path_buf(), Place::Claude)], directory)
    }

    /// The skills in the `skills` directory of the command set in `directory`.
    pub(super) fn of_set(directory: &Path) -> Self {
        let skills = crate::os::join(directory, "skills");
        Self::load(
            &[(skills, Place::Directory { top_files: false })],
            directory,
        )
    }

    pub fn list(&self) -> &[Skill] {
        &self.list
    }

    /// Why skill files were skipped, and where they break the standard's rules.
    pub fn warnings(&self) -> &[Problem] {
        &self.warnings
    }

    /// Pi's skills section of the instructions, empty without skills the model may load.
    pub(super) fn catalog(&self) -> String {
        let listed: Vec<String> = (self.list.iter())
            .filter(|skill| skill.listed)
            .map(|skill| {
                format!(
                    "  <skill>\n    <name>{}</name>\n    <description>{}</description>\n    \
<location>{}</location>\n  </skill>\n",
                    escape(&skill.name),
                    escape(&skill.description),
                    escape(&skill.path.display().to_string())
                )
            })
            .collect();
        if listed.is_empty() {
            return String::new();
        }
        format!(
            "The following skills provide specialized instructions for specific tasks.
Use the read tool to load a skill's file when the task matches its description.
When a skill file references a relative path, resolve it against the skill directory (parent of \
SKILL.md / dirname of the path) and use that absolute path in tool commands.

<available_skills>
{}</available_skills>
",
            listed.concat()
        )
    }

    /// The skill `/skill:<name> args` names.
    pub(super) fn named(&self, prompt: &str) -> Option<&Skill> {
        let rest = prompt.strip_prefix("/skill:")?;
        let name = rest.split(char::is_whitespace).next().unwrap_or(rest);
        self.list.iter().find(|skill| skill.name == name)
    }

    /// The text `/skill:<name> args` sends, as Pi's: the skill's instructions, read now, then
    /// the arguments. One of Claude Code's has them substituted as Claude Code does, then its
    /// `${CLAUDE_SKILL_DIR}` and `session`'s variables; its shell commands are left for the
    /// caller to run. `None` when the prompt names no skill; an error when its file cannot be
    /// read.
    pub(super) fn expand(
        &self,
        prompt: &str,
        session: &Variables,
    ) -> Option<Result<String, String>> {
        let skill = self.named(prompt)?;
        let name = &skill.name;
        let rest = &prompt["/skill:".len()..];
        let args = rest
            .split_once(char::is_whitespace)
            .map_or("", |(_, args)| args);
        let path = skill.path.display();
        let content = match fs::read_to_string(&skill.path) {
            Ok(content) => content,
            Err(error) => {
                return Some(Err(format!(
                    "skill {name}: cannot read {path} ({error}); the prompt was sent as typed"
                )));
            }
        };
        let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
        let directory = skill.path.parent().unwrap_or(Path::new("/"));
        let (frontmatter, body) = split_frontmatter(content);
        let (body, args) = match skill.claude {
            true => {
                let names = yaml::frontmatter(&frontmatter)
                    .map(|frontmatter| claude_commands::argument_names(&frontmatter["arguments"]))
                    .unwrap_or_default();
                let body = claude_commands::substitute(body.trim(), args.trim(), &names);
                let directory = directory.display().to_string();
                let body = body.replace("${CLAUDE_SKILL_DIR}", &directory);
                (session.substitute(&body), "")
            }
            false => (body.trim().to_owned(), args.trim()),
        };
        let block = format!(
            "<skill name=\"{name}\" location=\"{path}\">\nReferences are relative to \
{}.\n\n{body}\n</skill>",
            directory.display()
        );
        Some(Ok(match args {
            "" => block,
            args => format!("{block}\n\n{args}"),
        }))
    }
}

fn same_content(one: &Path, other: &Path) -> bool {
    matches!((fs::read(one), fs::read(other)), (Ok(one), Ok(other)) if one == other)
}

/// The skill files under `directory`, as Pi finds them: its `SKILL.md`, which ends the search
/// there, else the `.md` files at its top when `top_files`, and those found in its directories,
/// leaving out hidden entries, `node_modules` and what the `.gitignore`, `.ignore` and
/// `.fdignore` files met on the way ignore. Links are followed, each directory once.
fn skill_files(directory: &Path, top_files: bool) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut walk = Walk {
        seen: HashSet::new(),
        ignores: Vec::new(),
        files: &mut files,
    };
    walk.directory(directory, top_files);
    files
}

struct Walk<'a> {
    seen: HashSet<PathBuf>,
    ignores: Vec<Gitignore>,
    files: &'a mut Vec<PathBuf>,
}

impl Walk<'_> {
    fn directory(&mut self, directory: &Path, top_files: bool) {
        let Ok(real) = directory.canonicalize() else {
            return;
        };
        if !self.seen.insert(real) {
            return;
        }
        let mut rules = GitignoreBuilder::new(directory);
        for name in [".gitignore", ".ignore", ".fdignore"] {
            let file = directory.join(name);
            if file.is_file() {
                rules.add(file);
            }
        }
        let rules = rules.build().ok().filter(|rules| !rules.is_empty());
        let pushed = rules.is_some();
        self.ignores.extend(rules);
        self.entries(directory, top_files);
        if pushed {
            self.ignores.pop();
        }
    }

    fn entries(&mut self, directory: &Path, top_files: bool) {
        let skill = directory.join("SKILL.md");
        if skill.is_file() {
            if !self.ignored(&skill, false) {
                self.files.push(skill);
            }
            return;
        }
        let Ok(entries) = fs::read_dir(directory) else {
            return;
        };
        let mut entries: Vec<(String, PathBuf)> = entries
            .filter_map(Result::ok)
            .filter_map(|entry| Some((entry.file_name().into_string().ok()?, entry.path())))
            .filter(|(name, _)| !name.starts_with('.') && name != "node_modules")
            .collect();
        entries.sort();
        for (name, path) in entries {
            if path.is_dir() {
                if !self.ignored(&path, true) {
                    self.directory(&path, false);
                }
            } else if top_files
                && name.ends_with(".md")
                && path.is_file()
                && !self.ignored(&path, false)
            {
                self.files.push(path);
            }
        }
    }

    /// Whether the deepest rule matching `path` ignores it, as git and Pi decide.
    fn ignored(&self, path: &Path, is_dir: bool) -> bool {
        self.ignores
            .iter()
            .rev()
            .map(|rules| rules.matched(path, is_dir))
            .find(|found| !found.is_none())
            .is_some_and(|found| found.is_ignore())
    }
}

/// The skill in `path`, with warnings where it breaks the standard's rules, as Pi loads it
/// regardless; `None`, with a warning, when it cannot be read or has no description.
fn load_skill(path: &Path, claude: bool, warnings: &mut Vec<String>) -> Option<Skill> {
    let shown = path.display();
    let content = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) => {
            warnings.push(format!("skipping skill {shown}: {error}"));
            return None;
        }
    };
    let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
    let frontmatter = match yaml::frontmatter(&split_frontmatter(content).0) {
        Ok(frontmatter) => frontmatter,
        Err(error) => {
            warnings.push(format!(
                "skipping skill {shown}: malformed frontmatter — {error}"
            ));
            return None;
        }
    };
    let text = |key: &str| {
        frontmatter[key]
            .as_str()
            .filter(|text| !text.trim().is_empty())
    };
    let directory = path.parent().and_then(Path::file_name);
    let name = text("name").map(str::to_owned).unwrap_or_else(|| {
        directory.map_or_else(String::new, |name| name.to_string_lossy().into_owned())
    });
    for problem in name_problems(&name) {
        warnings.push(format!("skill {shown}: {problem}"));
    }
    let Some(description) = text("description") else {
        warnings.push(format!("skipping skill {shown}: description is required"));
        return None;
    };
    let length = description.chars().count();
    if length > MAX_DESCRIPTION {
        warnings.push(format!(
            "skill {shown}: description exceeds the Agent Skills limit of {MAX_DESCRIPTION} \
characters ({length}); it is kept whole"
        ));
    }
    Some(Skill {
        name,
        description: description.to_owned(),
        path: path.to_path_buf(),
        listed: frontmatter["disable-model-invocation"] != Yaml::Boolean(true),
        claude,
    })
}

/// Where `name` breaks the Agent Skills standard's naming rules.
fn name_problems(name: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let length = name.chars().count();
    if length > MAX_NAME {
        problems.push(format!("name exceeds {MAX_NAME} characters ({length})"));
    }
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if name.is_empty() || !name.chars().all(allowed) {
        problems.push(
            "name contains invalid characters (must be lowercase a-z, 0-9, hyphens only)".into(),
        );
    }
    if name.starts_with('-') || name.ends_with('-') {
        problems.push("name must not start or end with a hyphen".into());
    }
    if name.contains("--") {
        problems.push("name must not contain consecutive hyphens".into());
    }
    problems
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests;
