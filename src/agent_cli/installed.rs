//! `/settings`' Installed: what the session loaded, each with where it comes from, and what is
//! wrong there, so that the user can find and fix it. Launch says at most one line about it.
use super::keymap::{self, Binding};
use scramjet::agent::{
    AgentFile, AgentSource, Command, Installed, Origin, Problem, ProblemFile, ProjectApproval, Set,
    Skill, shortened,
};
use std::path::{Path, PathBuf};
use unicode_width::UnicodeWidthStr;

/// What is loaded besides `Installed`: the commands, the skills, and the settings file with
/// what is wrong in it.
pub(super) struct Loaded<'a> {
    pub installed: &'a Installed,
    pub commands: &'a [Command],
    pub skills: &'a [Skill],
    pub settings: Option<&'a Path>,
    /// Every problem, the settings' first, as `problems` gives them.
    pub problems: &'a [Problem],
    /// The hooks the session runs.
    pub hooks: Vec<scramjet::agent::ListedHook>,
    /// The settings' warnings about their hooks.
    pub hook_warnings: &'a [String],
    /// The directories of the packages the site offers (`SCRAMJET_PACKAGES`) that are loaded.
    pub site: &'a [PathBuf],
}

/// Rows under headings, with a note for each row and the file it shows, if any, which Enter
/// opens in the user's editor, or offers to remove when it is a link that leads nowhere.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Listing {
    pub rows: Vec<String>,
    pub headings: Vec<bool>,
    pub notes: Vec<String>,
    pub files: Vec<Option<PathBuf>>,
    /// The rows of project agents the user's approval covers, as they are or were, which Enter
    /// also offers to forget.
    pub approved: Vec<bool>,
    /// The rows of a project's own hooks, with whether the user's approval covers them, which
    /// Enter offers to approve or to forget.
    pub project_hooks: Vec<Option<ProjectApproval>>,
}

/// A row's columns, its note and its file.
type Row = (Vec<String>, String, Option<PathBuf>);

impl Listing {
    /// `heading` over `rows`, the columns but the last as wide as the widest of the section;
    /// nothing without rows.
    fn section(&mut self, heading: &str, rows: Vec<Row>) {
        if rows.is_empty() {
            return;
        }
        self.rows.push(heading.to_owned());
        self.headings.push(true);
        self.notes.push(String::new());
        self.files.push(None);
        self.approved.push(false);
        self.project_hooks.push(None);
        let columns = rows.iter().map(|(columns, ..)| columns.len()).max();
        let widths: Vec<usize> = (0..columns.unwrap_or(0).saturating_sub(1))
            .map(|at| {
                let width = |(columns, ..): &Row| columns.get(at).map(|c| c.width());
                rows.iter().filter_map(width).max().unwrap_or(0)
            })
            .collect();
        for (columns, note, file) in rows {
            let mut row = String::from(" ");
            for (at, column) in columns.iter().enumerate() {
                row.push(' ');
                row.push_str(column);
                if let Some(width) = widths.get(at) {
                    row.push_str(&" ".repeat(width - column.width() + 1));
                }
            }
            self.rows.push(row.trim_end().to_owned());
            self.headings.push(false);
            self.notes.push(note);
            self.files.push(file);
            self.approved.push(false);
            self.project_hooks.push(None);
        }
    }

    /// The row showing `file` nearest `near`, as a file can have a problem's row and its own.
    pub(super) fn row_of(&self, file: &Path, near: usize) -> Option<usize> {
        (self.files.iter().enumerate())
            .filter(|(_, row)| row.as_deref() == Some(file))
            .map(|(at, _)| at)
            .min_by_key(|at| at.abs_diff(near))
    }
}

/// How many `.md` files are under `directory`, as a Claude Code plugin's commands.
fn markdown_files(directory: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return 0;
    };
    (entries.filter_map(Result::ok).map(|entry| entry.path()))
        .map(|path| match path.is_dir() {
            true => markdown_files(&path),
            false => usize::from(path.extension().is_some_and(|e| e == "md")),
        })
        .sum()
}

/// The problems, the command sets, commands, agents, skills, system prompt, context and settings
/// files.
pub(super) fn listing(loaded: &Loaded) -> Listing {
    let installed = loaded.installed;
    let mut listing = Listing::default();
    let problems = (loaded.problems.iter())
        .map(|problem| problem_row(problem, loaded.settings))
        .collect();
    listing.section("Needs attention", problems);
    let settings = loaded.settings.map(shown);
    let sets = (installed.sets.iter())
        .map(|set| {
            let commands = match set.origin {
                Origin::ClaudeCode => markdown_files(&set.directory.join("commands")),
                _ => (loaded.commands.iter())
                    .filter(|command| command.path.starts_with(&set.directory))
                    .count(),
            };
            let agents = (installed.agents.iter())
                .filter(|agent| agent.source == AgentSource::Set(set.name.clone()))
                .count();
            let skills = match (loaded.skills.iter())
                .filter(|skill| skill.path.starts_with(&set.directory))
                .count()
            {
                0 => String::new(),
                n => format!(", {}", count(n, "skill")),
            };
            let providers = match set.directory.join("models.json").is_file() {
                true => " Its models.json adds providers.",
                false => "",
            };
            let contents = format!(
                "{}, {}{skills}.{providers}",
                count(commands, "command"),
                count(agents, "agent")
            );
            let directory = shown(&set.directory);
            let site = (loaded.site.iter()).find(|site| set.directory.starts_with(site));
            let found = match set.origin {
                Origin::Installed if let Some(site) = site => format!(
                    "From {}, a package the site offers (SCRAMJET_PACKAGES); disabledPackages in \
                     the settings turns it off.",
                    shown(site)
                ),
                Origin::Installed => match &settings {
                    Some(settings) => format!(
                        "Installed by reference, listed in {settings} (commandSets); `scramjet \
                         remove {}` takes it out.",
                        set.name
                    ),
                    None => "Installed by reference.".to_owned(),
                },
                Origin::Project => "Found in this project's .scramjet directory.".to_owned(),
                Origin::BuiltIn => {
                    "Comes with Scramjet; a set installed under its name replaces it.".to_owned()
                }
                Origin::ClaudeCode => format!(
                    "Installed in Claude Code and on in its settings; its commands run as \
                     /{}:NAME, as Claude Code's own.",
                    set.name
                ),
            };
            let origin = match site {
                Some(_) => "site",
                None => set.origin.name(),
            };
            let columns = vec![set.name.clone(), origin.to_owned(), directory.clone()];
            (columns, format!("{directory}\n{contents} {found}"), None)
        })
        .collect();
    listing.section("Command sets", sets);
    let commands = (loaded.commands.iter())
        .map(|command| {
            let delegated = match command.helper {
                true => "Run by other commands, so not in the / list; typed in full, it runs.\n",
                false => "",
            };
            let note = format!(
                "{}\n{delegated}{}",
                shown(&command.path),
                command.description
            );
            let columns = vec![format!("/{}", command.name), command.description.clone()];
            (columns, note, Some(command.path.clone()))
        })
        .collect();
    listing.section("Commands", commands);
    agents_section(&mut listing, installed);
    let skills = (loaded.skills.iter())
        .map(|skill| {
            let path = shown(&skill.path);
            let note = format!(
                "{path}\n{}; /skill:{} runs it. {}",
                offered(skill),
                skill.name,
                skill.description
            );
            (
                vec![skill.name.clone(), path],
                note,
                Some(skill.path.clone()),
            )
        })
        .collect();
    listing.section("Skills", skills);
    let prompt = (installed.prompt_files.iter())
        .map(|(path, opening)| {
            let (what, note) = match opening {
                true => (
                    "replaces the opening",
                    "In the instructions in place of their opening (the tools and guidelines), as \
                     --system-prompt does; /reload reads it again.",
                ),
                false => (
                    "after the opening",
                    "In the instructions after their opening, as \
                     --append-system-prompt does; /reload reads it again.",
                ),
            };
            let columns = vec![shown(path), what.to_owned()];
            (
                columns,
                format!("{}\n{note}", shown(path)),
                Some(path.clone()),
            )
        })
        .collect();
    listing.section("System prompt", prompt);
    let context = (installed.context_files.iter())
        .map(|path| {
            let note = "In the instructions as the project's context, outermost first; /reload \
                        reads them again.";
            (vec![shown(path)], note.to_owned(), Some(path.clone()))
        })
        .collect();
    listing.section("Context files", context);
    let (project, global) = &installed.autonomy;
    let keybindings = loaded.settings.map(super::keymap::path);
    let mut files = Vec::new();
    if let Some(path) = loaded.settings {
        let what = "Scramjet's settings: those in this list, saved as you change them.";
        files.push((path, "settings", what, "a setting"));
    }
    if let Some(path) = &keybindings {
        let what = "Scramjet's keys: those /hotkeys changes.";
        files.push((path, "keys", what, "a key in /hotkeys"));
    }
    if let Some(path) = global {
        let what = "What follows each command, and whether its publications ask first, in all \
                    projects; Scramjet 1 reads it too.";
        let label = "next steps and publishing, all projects";
        files.push((
            path,
            label,
            what,
            "a next step or publishing for all projects",
        ));
    }
    let what = "What follows each command in this project; Scramjet 1 reads it too.";
    files.push((
        project,
        "next steps, this project",
        what,
        "a next step for this project",
    ));
    let files = (files.into_iter())
        .map(|(path, label, what, change)| {
            let (missing, file) = match path.exists() {
                true => (String::new(), Some(path.to_path_buf())),
                false => (
                    format!(" Not there yet: changing {change} writes it."),
                    None,
                ),
            };
            let note = format!("{}\n{what}{missing}", shown(path));
            (vec![shown(path), label.to_owned()], note, file)
        })
        .collect();
    listing.section("Settings files", files);
    listing
}

/// `/hooks`' list of what `loaded` has: its hooks, after the problems in them, the settings'
/// and the sets'.
pub(super) fn hooks_listing(loaded: &Loaded) -> Listing {
    let problems: Vec<Problem> = (loaded.problems.iter())
        .filter(|problem| {
            problem.text.starts_with("hooks: ")
                || (problem.text.strip_prefix("settings: "))
                    .is_some_and(|text| loaded.hook_warnings.iter().any(|w| w == text))
        })
        .cloned()
        .collect();
    hooks_list(
        &loaded.hooks,
        &problems,
        loaded.settings,
        &loaded.installed.sets,
    )
}

/// `/hooks`' rows: what is wrong in the hooks, then each hook under its event, with its
/// matcher, where it comes from and its command; Enter opens the file that gives it.
pub(super) fn hooks_list(
    listed: &[scramjet::agent::ListedHook],
    problems: &[Problem],
    settings: Option<&Path>,
    sets: &[Set],
) -> Listing {
    let mut listing = Listing::default();
    let rows = (problems.iter())
        .map(|problem| problem_row(problem, settings))
        .collect();
    listing.section("Needs attention", rows);
    let enter = keymap::key(Binding::SelectConfirm);
    for event in scramjet::agent::HOOK_EVENTS {
        let hooks: Vec<_> = listed.iter().filter(|hook| hook.event == event).collect();
        let rows = (hooks.iter())
            .map(|hook| {
                let file = hook.file.as_deref().or(settings);
                let set = (hook.file.as_deref())
                    .and_then(|file| sets.iter().find(|set| file.starts_with(&set.directory)));
                let (source, from) = match (set, hook.approval) {
                    (_, Some(approval)) => project_source(set, hook.file.as_deref(), approval),
                    (Some(set), _) if set.origin == Origin::ClaudeCode => (
                        set.name.clone(),
                        format!("From the Claude Code plugin {}.", set.name),
                    ),
                    (Some(set), _) => (
                        set.name.clone(),
                        format!("From the command set {}.", set.name),
                    ),
                    (None, _) if hook.file.is_some() => (
                        "Claude Code".to_owned(),
                        "From Claude Code's settings.".to_owned(),
                    ),
                    (None, _) => ("settings".to_owned(), "From your settings.".to_owned()),
                };
                let unread = match (hook.matcher.is_empty(), hook.matched) {
                    (false, false) => format!(" Its matcher is not read for {event} hooks."),
                    _ => String::new(),
                };
                let opens = match (file, &enter, hook.approval) {
                    (Some(file), Some(key), None) => format!("\n{key} opens {}.", shown(file)),
                    (Some(file), key, Some(approval)) => {
                        let does = match (key, approval) {
                            (None, _) => String::new(),
                            (Some(key), ProjectApproval::Approved) => {
                                format!(" {key} opens its file or forgets the approval.")
                            }
                            (Some(key), _) => format!(" {key} approves them or opens its file."),
                        };
                        format!("{does}\n{}", shown(file))
                    }
                    _ => String::new(),
                };
                let note = format!(
                    "{from} Runs for at most {}.{unread}{opens}",
                    seconds(hook.limit)
                );
                let command = hook.command.shown();
                let columns = match (hook.matched, hook.matcher.as_str()) {
                    (false, _) => vec![source, command],
                    (true, "") => vec!["*".to_owned(), source, command],
                    (true, matcher) => vec![matcher.to_owned(), source, command],
                };
                (columns, note, file.map(Path::to_path_buf))
            })
            .collect();
        let first = listing.rows.len() + 1;
        listing.section(event, rows);
        for (at, hook) in hooks.iter().enumerate() {
            if hook.approval.is_some() {
                listing.project_hooks[first + at] = hook.approval;
            }
        }
    }
    listing
}

/// A project's own hook's source column and where its note says it comes from, with whether
/// it runs.
fn project_source(
    set: Option<&Set>,
    file: Option<&Path>,
    approval: ProjectApproval,
) -> (String, String) {
    let name = |path: Option<&Path>| {
        (path.and_then(Path::file_name))
            .map_or_else(String::new, |name| name.to_string_lossy().into())
    };
    let file = match (set, file) {
        (Some(set), _) => format!("this project's command set {}", set.name),
        (None, Some(file)) => format!(
            "this project's {}/{}",
            name(file.parent()),
            name(Some(file))
        ),
        (None, None) => "this project's .scramjet/hooks.json".to_owned(),
    };
    let (state, says) = match approval {
        ProjectApproval::Approved => ("project", "You approved this project's hooks as they are."),
        ProjectApproval::Changed => (
            "project, changed",
            "Changed since you approved this project's hooks: it does not run until you approve \
             them again.",
        ),
        ProjectApproval::NotApproved => (
            "project, not approved",
            "Project hooks are repo-controlled and run as you, outside the sandbox: it does not \
             run until you approve this project's hooks.",
        ),
    };
    (state.to_owned(), format!("From {file}. {says}"))
}

/// `600 s`, `1.5 s`.
fn seconds(limit: std::time::Duration) -> String {
    let seconds = limit.as_secs_f64();
    match seconds.fract() == 0.0 {
        true => format!("{seconds:.0} s"),
        false => format!("{seconds} s"),
    }
}

/// The agents section of `installed`, marking the rows of project agents the approval covers.
fn agents_section(listing: &mut Listing, installed: &Installed) {
    let agents = (installed.agents.iter())
        .map(|agent| {
            let mut columns = vec![agent.name.clone()];
            let from = match &agent.source {
                AgentSource::Set(name) => {
                    columns.push(name.clone());
                    format!("From the command set {name}.")
                }
                AgentSource::User => {
                    columns.push("user".to_owned());
                    "In your agent directory.".to_owned()
                }
                AgentSource::Project(approval) => {
                    let enter = keymap::key(Binding::SelectConfirm);
                    let opens = |key: &String| format!("{key} opens it or forgets the approval");
                    let (state, from) = match approval {
                        ProjectApproval::Approved => (
                            "approved",
                            format!(
                                "In this project's .scramjet/agents. You approved running this \
                                 project's agents with this file as it is{}.",
                                enter.map_or_else(String::new, |key| format!("; {}", opens(&key)))
                            ),
                        ),
                        ProjectApproval::Changed => (
                            "changed since approved",
                            format!(
                                "In this project's .scramjet/agents, changed since you approved \
                                 running this project's agents: a subagent call naming one asks \
                                 again.{}",
                                enter.map_or_else(String::new, |key| format!(" {}.", opens(&key)))
                            ),
                        ),
                        ProjectApproval::NotApproved => (
                            "not approved",
                            "In this project's .scramjet/agents, not approved: a subagent call \
                             naming one of this project's agents asks before it runs."
                                .to_owned(),
                        ),
                    };
                    columns.extend(["project".to_owned(), state.to_owned()]);
                    from
                }
            };
            let note = format!(
                "{}\n{from} {}\n{}",
                shown(&agent.path),
                agent.description,
                asks(agent)
            );
            (columns, note, Some(agent.path.clone()))
        })
        .collect();
    let first = listing.rows.len() + 1;
    listing.section("Agents", agents);
    for (at, agent) in installed.agents.iter().enumerate() {
        if let AgentSource::Project(ProjectApproval::Approved | ProjectApproval::Changed) =
            agent.source
        {
            listing.approved[first + at] = true;
        }
    }
}

/// Whether the instructions offer `skill` to the model.
fn offered(skill: &Skill) -> &'static str {
    match skill.listed {
        true => "Offered to the model",
        false => "Not offered to the model (disable-model-invocation)",
    }
}

/// What an agent's file asks for: its tools, its model and a worktree of its own.
fn asks(agent: &AgentFile) -> String {
    let tools = match (&agent.tools, agent.disallowed.as_slice()) {
        (Some(tools), disallowed) => {
            let tools: Vec<&str> = (tools.iter())
                .filter(|tool| !disallowed.contains(tool))
                .map(String::as_str)
                .collect();
            match tools.is_empty() {
                true => "Tools: none".to_owned(),
                false => format!("Tools: {}", tools.join(", ")),
            }
        }
        (None, []) => "Tools: the main agent's read-only ones".to_owned(),
        (None, disallowed) => format!(
            "Tools: the main agent's read-only ones but {}",
            disallowed.join(", ")
        ),
    };
    let model = match &agent.model {
        Some(model) => format!("Model: {model}."),
        None => "Model: the main agent's.".to_owned(),
    };
    let worktree = match agent.worktree {
        true => " Each task runs in a git worktree of its own.",
        false => "",
    };
    format!("{tools}. {model}{worktree}")
}

/// A problem's row, with its file when Enter can do something with it.
fn problem_row(problem: &Problem, settings: Option<&Path>) -> Row {
    let text = home_shortened(&problem.text);
    let file = match &problem.file {
        Some(ProblemFile::Path(path)) => Some(path.as_path()),
        Some(ProblemFile::Settings) => settings,
        None => None,
    };
    let enter = keymap::key(Binding::SelectConfirm);
    let action = file.and_then(|file| match (broken_link(file), enter) {
        (Some(_), Some(key)) => Some(format!(
            "A link that leads nowhere: {key} removes it once you confirm."
        )),
        (Some(_), None) => Some("A link that leads nowhere.".to_owned()),
        (None, Some(key)) if file.is_file() => Some(format!("{key} opens {}.", shown(file))),
        (None, _) => None,
    });
    match action {
        Some(action) => {
            let file = file.map(Path::to_path_buf);
            (vec![text.clone()], format!("{text}\n{action}"), file)
        }
        None => (vec![text.clone()], text, None),
    }
}

/// Where `path` leads when it is a link to nothing.
pub(super) fn broken_link(path: &Path) -> Option<PathBuf> {
    let target = std::fs::read_link(path).ok()?;
    let missing = std::fs::metadata(path).err()?.kind() == std::io::ErrorKind::NotFound;
    missing.then_some(target)
}

/// `/settings`' row: how many problems, sets, commands, agents and skills.
pub(super) fn summary(loaded: &Loaded) -> String {
    let parts: Vec<String> = [
        (loaded.installed.sets.len(), "command set"),
        (loaded.commands.len(), "command"),
        (loaded.installed.agents.len(), "agent"),
        (loaded.skills.len(), "skill"),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, what)| count(n, what))
    .collect();
    let contents = match parts.is_empty() {
        true => "no command sets, agents or skills".to_owned(),
        false => parts.join(", "),
    };
    match loaded.problems.len() {
        0 => contents,
        n => format!("{} · {contents}", count(n, "problem")),
    }
}

/// Whether `problem` is in a file of one of Claude Code's plugins among `sets`: the user cannot
/// fix its cache, and Claude Code skips such a file with a line in its debug log only, so start
/// does not say it; `/settings`' Installed does.
pub(super) fn in_plugin(problem: &Problem, sets: &[Set]) -> bool {
    let Some(ProblemFile::Path(file)) = &problem.file else {
        return false;
    };
    (sets.iter()).any(|set| set.origin == Origin::ClaudeCode && file.starts_with(&set.directory))
}

/// What the full screen says about `problems` at start and after `/reload`: the problem when
/// there is one, else how many there are and where they are listed.
pub(super) fn attention(problems: &[Problem]) -> Option<String> {
    match problems {
        [] => None,
        [problem] => Some(problem.text.clone()),
        problems => Some(format!(
            "{} problems in what was loaded: see Installed in /settings",
            problems.len()
        )),
    }
}

pub(super) fn count(n: usize, what: &str) -> String {
    match n {
        1 => format!("1 {what}"),
        n => format!("{n} {what}s"),
    }
}

fn shown(path: &Path) -> String {
    shortened(&path.display().to_string())
}

/// `text` with the home directory shown as `~` wherever a path in it starts with it.
fn home_shortened(text: &str) -> String {
    match scramjet::os::home_prefix() {
        Some(home) => text.replace(&home, &format!("~{}", std::path::MAIN_SEPARATOR)),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests;
