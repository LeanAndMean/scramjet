//! `/settings`, as Scramjet's: the settings in a list, each changed with Enter and saved at
//! once, with the next steps of commands, publication approval and what is installed.
use super::fuzzy::Haystack;
use super::interactive::{Interactive, completions};
use super::keymap::{self, Binding};
use super::palette::Background;
use super::screen::{Answer, Dialog, Optional};
use super::select::{Act, Picked, Spot};
use super::settings::{APPEARANCE_ROWS, CLAUDE_ROWS, Row, groups, scramjet_level};
use super::text::clip;
use super::theme::{Color, Listed, Mode, TERMINAL_COLORS};
use super::theme_editor::ThemeEditor;
use super::{background, editor, installed, palette, select, style};
use scramjet::agent::{
    Approval, Approvals, CODING_TOOLS, Choice, Chosen, ClaudeCodeFound, Edge, HARNESS_TOOLS,
    Installed, NextStep, NextSteps, Problem, ProjectApproval, Publication, Scope, Setting,
    config_directory, shortened, write_replacing,
};
use std::{
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    time::{Duration, Instant},
};
use unicode_width::UnicodeWidthStr;

const NO_LEVELS: &str = "The model has no thinking levels to choose from.";
/// What a next step can be set to, in the order `/settings` offers them.
const STEP_CHOICES: [(&str, Option<(Edge, Scope)>); 5] = [
    (
        "Continue automatically, in this project",
        Some((Edge::Chain, Scope::Project)),
    ),
    (
        "Continue automatically, in all projects",
        Some((Edge::Chain, Scope::Global)),
    ),
    (
        "Ask me, in this project",
        Some((Edge::Pause, Scope::Project)),
    ),
    (
        "Ask me, in all projects",
        Some((Edge::Pause, Scope::Global)),
    ),
    ("Autopilot decides", None),
];
/// What a publication can be set to, in the order `/settings` offers them; the last, what is
/// more general decides.
const APPROVAL_CHOICES: [(&str, Option<(Publication, Scope)>); 5] = [
    (
        "Ask me, in this project",
        Some((Publication::Ask, Scope::Project)),
    ),
    (
        "Ask me, in all projects",
        Some((Publication::Ask, Scope::Global)),
    ),
    (
        "Publish without asking, in this project",
        Some((Publication::Auto, Scope::Project)),
    ),
    (
        "Publish without asking, in all projects",
        Some((Publication::Auto, Scope::Global)),
    ),
    ("", None),
];
const AUTOPILOT_DECIDES: &str = "With autopilot on, the recommended step runs after a 3-second \
    countdown; off, the next steps wait for you to choose.";
const NEW_THEME: &str = "New theme…";
/// How long the theme list waits for the terminal's colors, which the theme editor starts from.
const COLORS_WAIT: Duration = Duration::from_millis(100);
const NEW_THEME_NOTE: &str = "Make a theme of your own: choose how many main colors and how they \
    go together, then roll until you like it, lock the colors you like and roll again. A sample \
    session shows it as you go.";

/// What the theme editor's rolls start from: a new one each time.
/// `/settings`' list: each heading (`None`), then its rows.
fn listed() -> Vec<Option<Row>> {
    (groups().into_iter())
        .flat_map(|(_, rows)| [None].into_iter().chain(rows.into_iter().map(Some)))
        .collect()
}

/// Whether Left and Right step `row`'s value in `/settings`: those Enter cycles, and the
/// thinking level when the model has levels; the others open lists or screens of their own.
fn steps(row: Row, levels: bool) -> bool {
    match row {
        Row::ThinkingLevel => levels,
        Row::Tools
        | Row::Appearance
        | Row::Theme
        | Row::NextSteps
        | Row::Publishing
        | Row::Sandbox
        | Row::Installed => false,
        _ => true,
    }
}

/// Which of `STEP_CHOICES` `step` has; `None` when a setting for any other command holds it.
fn step_choice(step: &NextStep) -> Option<usize> {
    match step.setting {
        None => Some(STEP_CHOICES.len() - 1),
        Some(Setting {
            any_other: true, ..
        }) => None,
        Some(Setting { edge, scope, .. }) => {
            (STEP_CHOICES.iter()).position(|(_, choice)| *choice == Some((edge, scope)))
        }
    }
}

/// The tools' hint: Enter, Left and Right all switch the selected one.
fn tools_hint() -> String {
    let keys = |bindings: &[Binding]| keymap::keys(bindings);
    let switch = match (
        keys(&[Binding::SelectConfirm]),
        keys(&[Binding::CursorLeft, Binding::CursorRight]),
    ) {
        (Some(enter), Some(arrows)) => Some(format!("{enter} or {arrows} switch on or off")),
        (enter, arrows) => enter
            .or(arrows)
            .map(|keys| format!("{keys} switch on or off")),
    };
    keymap::hint([
        keymap::part(&[Binding::SelectUp, Binding::SelectDown], "move"),
        switch,
        keymap::part(&[Binding::SelectCancel], "back"),
    ])
}

fn seed() -> u64 {
    (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH))
        .map_or(0, |since| since.as_nanos() as u64)
        ^ u64::from(std::process::id())
}

/// The hint of a list under `/settings`' own.
fn back_keys(confirm: &str) -> String {
    select::hint(confirm, &[], "back")
}

/// What a theme is, as `/settings` says under its row.
/// The theme recommended here: the default, which follows the terminal's background.
fn recommended_theme() -> &'static str {
    super::theme::following(background::terminal())
}

/// Whether `listed` is the recommended built-in theme, not a file of the same name.
fn is_recommended(listed: &Listed) -> bool {
    listed.file.is_none() && listed.name == recommended_theme()
}

fn theme_note(listed: &Listed) -> String {
    let note = match (listed.name.as_str(), &listed.file) {
        (_, Some(file)) => format!("From {}.", shortened(&file.display().to_string())),
        (TERMINAL_COLORS, None) => {
            return "The terminal's own 16 colors, which follow its color scheme.".into();
        }
        ("scramjet-dark", None) => {
            "Scramjet's theme, in exact colors, for a dark background.".into()
        }
        ("scramjet-light", None) => {
            "Scramjet's theme, in exact colors, for a light background.".into()
        }
        _ => "Pi's light theme, in exact colors, for a light background.".into(),
    };
    let note = match is_recommended(listed) {
        true => format!("{note} The one recommended, as it follows this terminal's background."),
        false => note,
    };
    match Mode::detect() {
        Mode::TrueColor => note,
        Mode::Indexed => format!("{note} This terminal gets the nearest of its 256 colors."),
    }
}

/// The theme in use opened in the theme editor, as the row after New theme… offers it.
struct Editable {
    row: String,
    note: String,
    /// Its name and file, which saving under its name replaces.
    own: Option<(String, PathBuf)>,
    editor: Box<ThemeEditor>,
}

/// `listed` in the theme editor: as it was saved when the editor made it, else as a new theme
/// starting from its colors, those of the terminal's in the colors it answered it shows them in;
/// `None` when it has no exact colors to start from.
fn editable(listed: &Listed) -> Option<Editable> {
    let name = &listed.name;
    let terminal = background::terminal();
    let text = (listed.file.as_ref()).and_then(|file| std::fs::read_to_string(file).ok());
    if let Some(editor) = text.and_then(|text| ThemeEditor::open(&text, seed(), terminal)) {
        let file = listed.file.clone()?;
        let shown = shortened(&file.display().to_string());
        return Some(Editable {
            row: format!("Edit {name}…"),
            note: format!(
                "Open {name} in the theme editor as it was saved: its main colors and locks, \
                 harmony, background, contrast and picked roles. Saved as {name} again, it \
                 replaces {shown}."
            ),
            own: Some((name.clone(), file)),
            editor: Box::new(editor),
        });
    }
    let answers = background::answers();
    let shown = listed.theme.exactly(|color| answers.shown(color));
    let editor = ThemeEditor::from_theme(name, &shown, seed(), terminal)?;
    let how = match shown != listed.theme {
        true => " in the colors this terminal shows it in",
        false => "",
    };
    Some(Editable {
        row: format!("New theme from {name}…"),
        note: format!(
            "Start the theme editor from {name}{how}: its main colors read from its accent, \
             borders, headings and code, each role keeping {name}'s color until a roll or a step \
             changes what it follows. It is saved as a new theme; {name} stays as it is."
        ),
        own: None,
        editor: Box::new(editor),
    })
}

/// What a coding tool does, as `/settings` says under its row, in the instructions' words.
fn tool_note(tool: &str) -> &'static str {
    match tool {
        "read" => "Read file contents",
        "bash" => "Execute bash commands",
        "powershell" => "Execute PowerShell commands",
        "cmd" => "Execute cmd.exe command lines",
        "edit" => "Make precise file edits with exact text replacement",
        "write" => "Create or overwrite files",
        "grep" => "Search file contents for patterns, as ripgrep",
        "find" => "Find files by glob pattern, as fd",
        "ls" => "List directory contents",
        "handoff" => "Ends a command's run, or hands off what to run next",
        "get_scramjet_user_input" => "Asks you a question mid-turn",
        "get_command" => "Gets another command's instructions for the running one",
        "subagent" => "Gives a task to a subagent",
        "switch_scramjet_model" => "Changes the session's model",
        "request_permissions" => "Asks you for more of the sandbox's reach; with the sandbox only",
        "mcp_search" | "mcp_call" => "MCP servers' tools; with servers configured only",
        _ => "Publishes to GitHub, after its check",
    }
}

/// A row of Claude Code's files: whether they are read, and how many there are.
fn claude_value(on: bool, row: Row, found: &ClaudeCodeFound) -> String {
    let state = if on { "on" } else { "off" };
    match claude_count(row, found, "") {
        Some(count) => format!("{state}, {count} found"),
        None => format!("{state}, none found"),
    }
}

/// How many of a row's files there are, as "3 skills", its files' as "2 {kind}files"; `None`
/// for none.
fn claude_count(row: Row, found: &ClaudeCodeFound, kind: &str) -> Option<String> {
    let (count, one, more) = match row {
        Row::ClaudeSkills => (found.skills, "skill", "skills"),
        Row::ClaudeCommands => (found.commands, "command", "commands"),
        Row::ClaudeInstructions => (found.instructions, "file", "files"),
        Row::ClaudeAgents => (found.agents, "agent", "agents"),
        Row::ClaudeMemory => (found.memory, "file", "files"),
        Row::ClaudeHooks => (found.hooks, "hook", "hooks"),
        _ => (found.plugins, "plugin", "plugins"),
    };
    let kind = if one == "file" { kind } else { "" };
    let (one, more) = (format!("{kind}{one}"), format!("{kind}{more}"));
    match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        count => Some(format!("{count} {more}")),
    }
}

/// What to tell the user at a start, once: which of Claude Code's files are here but not read,
/// and where to turn them on; `None` when there are none, or it was said (`said` exists, made
/// when it is said).
fn claude_offer_in(
    found: &ClaudeCodeFound,
    on: impl Fn(Row) -> bool,
    said: &std::path::Path,
) -> Option<String> {
    if said.exists() {
        return None;
    }
    let off = (CLAUDE_ROWS.into_iter().filter(|row| !on(*row)))
        .filter_map(|row| {
            let kind = match row {
                Row::ClaudeMemory => "memory ",
                _ => "instructions ",
            };
            claude_count(row, found, kind)
        })
        .collect::<Vec<_>>();
    if off.is_empty() {
        return None;
    }
    let _ = std::fs::create_dir_all(said.parent()?);
    std::fs::write(said, "").ok()?;
    Some(format!(
        "Claude Code's files are here but not read ({}): /settings → Claude Code's files turns \
         each kind on.",
        off.join(", ")
    ))
}

impl Interactive {
    /// Says once, at the first start that finds any, that Claude Code's files are off and where
    /// to turn them on. Recorded as said in the state directory.
    pub(super) fn claude_offer(&self) -> Option<String> {
        let said = scramjet::agent::state_directory().ok()?;
        let said = said.join("claude-code-files-offered");
        if said.exists() {
            return None;
        }
        let found = self.session.agent.claude_code_found();
        claude_offer_in(
            &found,
            |row| self.session.settings.claude_code_of(row),
            &said,
        )
    }

    /// `/settings`, as Scramjet's: the settings in a list, each changed with Enter, saved and
    /// used at once. Without the full screen they are printed.
    pub(super) fn settings(&mut self) {
        self.save_hide_thinking();
        if self.screen.is_none() {
            let path = self.session.settings.shown_path();
            let path = path.unwrap_or_else(|| "not saved: HOME is not set".into());
            eprintln!("Settings ({path})");
            for (row, text) in listed().into_iter().zip(self.setting_rows()) {
                let indent = if row.is_some() { "    " } else { "  " };
                eprintln!("{indent}{text}");
            }
            return;
        }
        let mut place: Option<(Spot, usize)> = None;
        loop {
            // Ctrl+T in the list changes the thinking blocks too.
            self.save_hide_thinking();
            let Some(screen) = &self.screen else {
                return;
            };
            let listed = listed();
            let shown = self.setting_rows();
            let levels = !self.session.agent.effort_levels().is_empty();
            let problems = self.session.agent.next_steps().problems;
            let publishing = self.session.agent.approvals().problems;
            let command_line_tools = self.session.agent.command_line_tools();
            let notes = (listed.iter())
                .map(|row| match row {
                    None => String::new(),
                    Some(Row::ThinkingLevel) if !levels => NO_LEVELS.to_owned(),
                    Some(row @ Row::Tools) if let Some(tools) = &command_line_tools => format!(
                        "{} This run has those the command line gave: {}.",
                        row.description(),
                        if tools.is_empty() {
                            "none".to_owned()
                        } else {
                            tools.join(", ")
                        }
                    ),
                    Some(row @ Row::NextSteps) if !problems.is_empty() => {
                        format!("{} {}", row.description(), not_used(&problems))
                    }
                    Some(row @ Row::Publishing) if !publishing.is_empty() => {
                        format!("{} {}", row.description(), every_one_asks(&publishing))
                    }
                    Some(row) => row.description(),
                })
                .collect();
            let mut heading = "";
            let texts = (listed.iter().zip(&shown).enumerate())
                .map(|(index, (row, text))| match row {
                    Some(row) => {
                        let about = row.description();
                        Haystack::ranked(&format!("{text} {heading} {about}"), index)
                    }
                    None => {
                        heading = text;
                        Haystack::new("")
                    }
                })
                .collect();
            let headings = listed.iter().map(Option::is_none).collect();
            let visible = (editor::terminal_size().1 / 2).max(select::VISIBLE);
            let picker = select::Picker::search(
                "Settings",
                visible,
                texts,
                1,
                None,
                "No matching setting",
                |index, width| clip(&shown[index], width),
            );
            let steps = (listed.iter())
                .map(|row| row.is_some_and(|row| steps(row, levels)))
                .collect();
            let mut picker = (picker.in_order().by_words().headed(headings))
                .noting(select::step_hint("change", &[], "close"), notes)
                .stepping(steps)
                .placing()
                .held();
            if let Some((spot, index)) = place.take() {
                picker = picker.at(spot, None).on_row(index);
            }
            let (index, spot, back) = match screen.pick_or_act(picker) {
                Picked::Placed(index, spot) => (index, spot, None),
                Picked::Act(Act::Back, index, spot) => (index, spot, Some(true)),
                Picked::Act(Act::Forward, index, spot) => (index, spot, Some(false)),
                _ => break,
            };
            place = Some((spot, index));
            let Some(row) = listed[index] else {
                continue;
            };
            match row {
                Row::ThinkingLevel => match back {
                    None => self.choose_thinking_level(),
                    Some(back) => self.step_thinking_level(back),
                },
                Row::Tools => self.choose_tools(),
                Row::Appearance => self.choose_appearance(),
                Row::Theme => self.choose_theme(),
                Row::NextSteps => self.choose_next_steps(),
                Row::Publishing => self.choose_approvals(None),
                Row::Installed => self.show_installed(),
                Row::Autopilot => {
                    if let Err(error) = self
                        .session
                        .agent
                        .set_autopilot(!self.session.agent.autopilot())
                    {
                        self.say(&format!("Error: {error}"));
                    }
                }
                Row::Sandbox => self.sandbox_screen(false),
                row => {
                    if let Err(error) = self.session.settings.cycle(row, back.unwrap_or(false)) {
                        self.say(&format!("Error: settings not saved: {error}"));
                    }
                    if CLAUDE_ROWS.contains(&row) {
                        match self.in_turn {
                            true => self.say_styled(style::MUTED, "Run /reload once the turn ends"),
                            false => self.session.load_files(),
                        }
                    }
                }
            }
            self.hide_thinking
                .store(self.session.settings.hide_thinking_block, Ordering::Relaxed);
            self.session
                .agent
                .set_compacting(self.session.settings.compacting);
            scramjet::agent::set_images(
                self.session.settings.resize_images,
                self.session.settings.block_images,
            );
            scramjet::agent::set_user_shell(self.session.settings.default_shell);
            self.ui.markdown_reads = self.session.settings.markdown_reads;
            if let Some(screen) = &mut self.screen {
                (screen.link).reloaded(completions(&self.session.agent), &self.session.settings);
            }
        }
        if let Some(screen) = &self.screen {
            screen.dismiss();
        }
    }

    /// `/settings`' rows (`listed`): each heading, and each label, as wide as the widest, with
    /// its value.
    fn setting_rows(&self) -> Vec<String> {
        let listed = listed();
        let width = (listed.iter().flatten())
            .map(|row| row.label().len())
            .max()
            .unwrap_or(0);
        let found = std::cell::OnceCell::new();
        let value = |row: Row| match row {
            Row::ClaudeSkills
            | Row::ClaudeCommands
            | Row::ClaudeInstructions
            | Row::ClaudeAgents
            | Row::ClaudePlugins
            | Row::ClaudeMemory
            | Row::ClaudeHooks => {
                let found = found.get_or_init(|| self.session.agent.claude_code_found());
                claude_value(self.session.settings.claude_code_of(row), row, found)
            }
            Row::ThinkingLevel => (self.session.agent.effort().map(scramjet_level))
                .unwrap_or("model default")
                .to_owned(),
            Row::Sandbox => {
                let sandbox = self.session.agent.sandbox();
                super::sandbox_menu::summary(
                    sandbox.map(|sandbox| sandbox.mode),
                    sandbox.map_or(!self.session.agent.offline(), |sandbox| sandbox.network),
                    self.session.settings.reach(),
                )
            }
            Row::Autopilot if self.session.agent.autopilot() => "on".into(),
            Row::Autopilot => "off".into(),
            Row::NextSteps => steps_summary(&self.session.agent.next_steps()),
            Row::Publishing => approvals_summary(&self.session.agent.approvals()),
            Row::Installed => {
                let found = self.session.agent.installed();
                let problems = self.problems(&found);
                installed::summary(&self.loaded(&found, &problems))
            }
            row => self.appearance_value(row),
        };
        let groups = groups().into_iter();
        (groups.flat_map(|(heading, rows)| {
            let rows = rows.into_iter();
            [heading.to_owned()]
                .into_iter()
                .chain(rows.map(|row| format!("  {:width$}  {}", row.label(), value(row))))
        }))
        .collect()
    }

    /// A row's value as `/settings` shows it, the theme's marked when it is the recommended one.
    fn appearance_value(&self, row: Row) -> String {
        match row {
            Row::Theme => {
                let name = self.session.settings.theme_name();
                super::settings::marked(name, name == recommended_theme())
            }
            row => self.session.settings.shown(row),
        }
    }

    /// The theme, the look, the bottom and the banner on a page of their own, a sample session
    /// in the conversation's place showing each as it changes: Enter or Left and Right step the
    /// look, the bottom and the banner, and Enter opens the themes.
    fn choose_appearance(&mut self) {
        let width = (APPEARANCE_ROWS.iter())
            .map(|row| row.label().len())
            .max()
            .unwrap_or(0);
        let mut at = 0;
        loop {
            let Some(screen) = &self.screen else {
                return;
            };
            let rows: Vec<String> = (APPEARANCE_ROWS.iter())
                .map(|row| format!("{:width$}  {}", row.label(), self.appearance_value(*row)))
                .collect();
            let notes = APPEARANCE_ROWS
                .iter()
                .map(|row| row.description())
                .collect();
            let picker = select::Picker::select(
                "Appearance",
                select::VISIBLE,
                rows.len(),
                at,
                None,
                |index, width| clip(&rows[index], width),
            );
            let picker = (picker.noting(select::step_hint("change", &[], "back"), notes))
                .stepping(APPEARANCE_ROWS.map(|row| row != Row::Theme).to_vec())
                .sampling(self.opening())
                .held();
            let (index, back) = match screen.pick_or_act(picker) {
                Picked::Row(Some(index)) => (index, false),
                Picked::Act(Act::Back, index, _) => (index, true),
                Picked::Act(Act::Forward, index, _) => (index, false),
                _ => return,
            };
            at = index;
            match APPEARANCE_ROWS[index] {
                Row::Theme => self.choose_theme_sampled(true),
                row => {
                    if let Err(error) = self.session.settings.cycle(row, back) {
                        self.say(&format!("Error: settings not saved: {error}"));
                    }
                    if let Some(screen) = &mut self.screen {
                        let completions = completions(&self.session.agent);
                        (screen.link).reloaded(completions, &self.session.settings);
                    }
                }
            }
        }
    }

    /// The model's level after the session's, or with `back` the one before, set as
    /// `choose_thinking_level` sets the one chosen.
    fn step_thinking_level(&mut self, back: bool) {
        let levels = self.session.agent.effort_levels().to_vec();
        let current = (self.session.agent.effort())
            .and_then(|effort| levels.iter().position(|l| l == effort));
        if let Some(index) = select::stepped(current, levels.len(), back, |_| true) {
            self.set_thinking_level(&levels[index]);
        }
    }

    /// The model's levels to choose from; the one chosen is the session's and the
    /// settings' default, as Shift+Tab sets them.
    pub(super) fn choose_thinking_level(&mut self) {
        let levels = self.session.agent.effort_levels().to_vec();
        let Some(screen) = self.screen.as_ref().filter(|_| !levels.is_empty()) else {
            return;
        };
        let current = (self.session.agent.effort())
            .and_then(|effort| levels.iter().position(|l| l == effort));
        let picker = select::Picker::select(
            "Thinking level",
            select::VISIBLE,
            levels.len(),
            current.unwrap_or(0),
            current,
            |index, width| clip(scramjet_level(&levels[index]), width),
        );
        let Some(index) = screen.pick(picker.noting(back_keys("select"), Vec::new()).held()) else {
            return;
        };
        self.set_thinking_level(&levels[index]);
    }

    fn set_thinking_level(&mut self, level: &str) {
        if let Err(error) = self.session.set_effort(level) {
            self.say(&error.to_string());
        }
    }

    /// The themes; Enter shows everything in one at once and keeps the list open to try the
    /// next, and the one chosen last stays.
    pub(super) fn choose_theme(&mut self) {
        self.choose_theme_sampled(false);
    }

    /// The themes, with `sampled` over the sample session `/settings`' Appearance shows.
    fn choose_theme_sampled(&mut self, sampled: bool) {
        if let Some(screen) = &self.screen {
            screen.link.to_terminal(background::color_questions());
            // A terminal answers within a frame, or not at all (tmux); Scramjet waits 100 ms
            // for its OSC 11 answer. The answers of an earlier opening stand meanwhile.
            let asked = Instant::now();
            while !background::answers().has_colors() && asked.elapsed() < COLORS_WAIT {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        // As the files are now, the one in use read again as it changed included.
        self.discover_themes();
        let mut at = None;
        loop {
            let Some(screen) = &self.screen else {
                return;
            };
            let listed = &self.themes.listed;
            let current =
                (listed.iter()).position(|known| known.name == self.session.settings.theme_name());
            let editable = current.and_then(|current| editable(&listed[current]));
            let notes = (listed.iter().map(theme_note))
                .chain([NEW_THEME_NOTE.to_owned()])
                .chain(editable.iter().map(|editable| editable.note.clone()))
                .collect();
            let picker = select::Picker::select(
                "Theme",
                select::VISIBLE,
                listed.len() + 1 + usize::from(editable.is_some()),
                at.or(current).unwrap_or(0),
                current,
                |index, width| match listed.get(index) {
                    Some(listed) => clip(
                        &super::settings::marked(&listed.name, is_recommended(listed)),
                        width,
                    ),
                    None if index == listed.len() => clip(NEW_THEME, width),
                    None => clip(editable.as_ref().map_or("", |e| e.row.as_str()), width),
                },
            );
            let picker = picker.noting(back_keys("use"), notes).held();
            let picker = match sampled {
                true => picker.sampling(self.opening()),
                false => picker,
            };
            let Some(index) = screen.pick(picker) else {
                return;
            };
            at = Some(index);
            if index >= listed.len() {
                let made = match editable.filter(|_| index > listed.len()) {
                    Some(editable) => self.make_theme(editable.own, editable.editor),
                    None => self.make_theme(None, Box::new(self.new_theme_editor())),
                };
                if let Some(name) = made {
                    at = (self.themes.listed.iter()).position(|known| known.name == name);
                }
                continue;
            }
            let name = listed[index].name.clone();
            let saved = self.session.settings.set_theme(&name);
            self.use_theme();
            if let Err(error) = saved {
                self.say(&format!("Error: settings not saved: {error}"));
            }
        }
    }

    /// The theme editor `editor`, on a new theme or on `own`, the name and file of a theme it
    /// made; a theme saved from it is named, written to the `themes` directory of
    /// `config_directory`, or over `own`'s file when saved under its
    /// name, and used. Escape on the name goes back to the editor as it was; Escape in the
    /// editor goes back to the theme in use.
    fn make_theme(
        &mut self,
        own: Option<(String, PathBuf)>,
        mut editor: Box<ThemeEditor>,
    ) -> Option<String> {
        let Some(directory) = config_directory().map(|directory| directory.join("themes")) else {
            self.say("Error: a theme cannot be saved: HOME is not set");
            return None;
        };
        loop {
            let saved = self.screen.as_ref()?.edit_theme(editor);
            let Some(saved) = saved else {
                self.use_theme();
                return None;
            };
            editor = saved;
            let own_name = own.as_ref().map(|(name, _)| name.as_str());
            let Some(name) = self.theme_name(&directory, own_name) else {
                continue;
            };
            let (file, saved) = match &own {
                Some((own, file)) if *own == name => (file.clone(), "Replaced"),
                _ => (directory.join(format!("{name}.json")), "Saved"),
            };
            let shown = shortened(&file.display().to_string());
            if let Err(error) = write_replacing(&file, &editor.file_text(&name)) {
                self.say(&format!("Error: theme not saved in {shown}: {error}"));
                continue;
            }
            self.discover_themes();
            let set = self.session.settings.set_theme(&name);
            self.use_theme();
            self.say_styled(style::MUTED, &format!("{saved} theme {name} in {shown}"));
            if let Err(error) = set {
                self.say(&format!("Error: settings not saved: {error}"));
            }
            return Some(name);
        }
    }

    /// A theme editor on a new theme, on a background as the theme in use: its own, dark or
    /// light, else the terminal's.
    fn new_theme_editor(&self) -> ThemeEditor {
        let terminal = background::terminal();
        let start = match (
            self.themes
                .theme(self.session.settings.theme_name())
                .background(),
            terminal,
        ) {
            (Color::Rgb(r, g, b), _) if palette::is_dark((r, g, b)) => Background::Dark,
            (Color::Rgb(..), _) => Background::Light,
            (_, Some(rgb)) => Background::Terminal(rgb),
            _ if self.session.settings.theme_name() == "pi-light" => Background::Light,
            _ => Background::Dark,
        };
        ThemeEditor::new(seed(), start, terminal)
    }

    /// A name for a theme saved in `directory`, typed: one no other theme has, which is also its
    /// file's name, or `own`, the name of the theme edited, suggested first; `None` when
    /// cancelled.
    fn theme_name(&self, directory: &Path, own: Option<&str>) -> Option<String> {
        let taken = |name: &str| {
            own != Some(name)
                && (self.themes.get(name).is_some()
                    || directory.join(format!("{name}.json")).exists())
        };
        let suggested = (1..)
            .map(|number| match number {
                1 => "my-theme".to_owned(),
                number => format!("my-theme-{number}"),
            })
            .find(|name| !taken(name))
            .unwrap_or_default();
        let mut title = match own {
            Some(own) => format!("Name the theme: {own} replaces it, another name makes a copy"),
            None => "Name the theme".to_owned(),
        };
        let mut typed = own.map_or(suggested, str::to_owned);
        loop {
            let dialog = Dialog::Text(title.clone(), typed.clone(), Optional::No);
            let Some(Answer::Text(Some(text))) = self.screen.as_ref()?.ask(dialog, None) else {
                return None;
            };
            typed = text.trim().to_owned();
            let problem = match typed.as_str() {
                "" => "Name the theme",
                name if name.starts_with('.') || name.contains(['/', '\\']) => {
                    "A name cannot start with a dot or hold a slash"
                }
                name if name.chars().any(char::is_control) || name.len() > 64 => {
                    "A name is up to 64 characters, without control characters"
                }
                name if taken(name) => "That name is taken: choose another",
                _ => return Some(typed),
            };
            title = problem.to_owned();
        }
    }

    /// The coding tools, then the harness's own, each switched on or off with Enter, Left or
    /// Right; the agent has them from its next request on.
    fn choose_tools(&mut self) {
        let all: Vec<&str> = CODING_TOOLS.into_iter().chain(HARNESS_TOOLS).collect();
        let mut at = 0;
        loop {
            let Some(screen) = &self.screen else {
                return;
            };
            let settings = &self.session.settings;
            let on = |tool: &str| match CODING_TOOLS.contains(&tool) {
                true => settings.tools.iter().any(|known| known == tool),
                false => !settings.harness_off.iter().any(|off| off == tool),
            };
            let rows: Vec<String> = (all.iter())
                .map(|tool| format!("[{}] {tool}", if on(tool) { "x" } else { " " }))
                .collect();
            let notes = (all.iter())
                .map(
                    |tool| match !cfg!(windows) || scramjet::agent::found(tool) {
                        true => tool_note(tool).to_owned(),
                        false => format!("{}; not found, so off", tool_note(tool)),
                    },
                )
                .collect();
            let picker = select::Picker::select(
                "Tools",
                select::VISIBLE,
                rows.len(),
                at,
                None,
                |index, width| clip(&rows[index], width),
            );
            let picker = (picker.noting(tools_hint(), notes))
                .stepping(vec![true; rows.len()])
                .held();
            let index = match screen.pick_or_act(picker) {
                Picked::Row(Some(index)) | Picked::Act(Act::Back | Act::Forward, index, _) => index,
                _ => return,
            };
            at = index;
            let chosen: Vec<String> = (all.iter())
                .filter(|tool| on(tool) != (**tool == all[index]))
                .map(|tool| tool.to_string())
                .collect();
            let saved = self.session.settings.set_tools(&chosen);
            let settings = &self.session.settings;
            self.session
                .agent
                .set_tools(settings.tools.clone(), settings.harness_off.clone());
            if let Err(error) = saved {
                self.say(&format!("Error: settings not saved: {error}"));
            }
        }
    }

    /// Each command's next steps under the command, with what follows each and where that is
    /// set, after a row applying what the command sets suggest when they suggest a change;
    /// Enter changes one, and Left and Right step it through what Enter offers. The routing after the next command uses the files as changed.
    fn choose_next_steps(&mut self) {
        enum Line {
            Apply,
            Heading,
            Step(usize),
        }
        // The step chosen last, which stays selected when the rows above it change.
        let mut chosen: Option<(String, Option<String>)> = None;
        loop {
            let Some(screen) = &self.screen else {
                return;
            };
            let steps = self.session.agent.next_steps();
            if steps.steps.is_empty() {
                return;
            }
            let width = (steps.steps.iter())
                .map(|step| target_name(step).width())
                .max()
                .unwrap_or(0);
            let mut rows = Vec::new();
            let mut lines = Vec::new();
            let mut notes = Vec::new();
            let suggested = steps.suggested();
            if !suggested.is_empty() {
                rows.push(apply_label(suggested.len()));
                lines.push(Line::Apply);
                notes.push(
                    "What the command sets suggest, in their autonomy-defaults.yaml, for the \
                     steps marked \"suggested\" below, which you have not set yourself. Enter \
                     chooses this project or all projects."
                        .to_owned(),
                );
            }
            let mut at = 0;
            for (index, step) in steps.steps.iter().enumerate() {
                if index == 0 || steps.steps[index - 1].source != step.source {
                    rows.push(format!("After /{}", step.source));
                    lines.push(Line::Heading);
                    notes.push(String::new());
                }
                if chosen.as_ref() == Some(&(step.source.clone(), step.target.clone())) {
                    at = rows.len();
                }
                let target = target_name(step);
                let pad = " ".repeat(width - target.width());
                rows.push(format!("  → {target}{pad}  {}", step_value(step)));
                lines.push(Line::Step(index));
                notes.push(step_note(step, &steps, self.session.agent.autopilot()));
            }
            let headings = (lines.iter())
                .map(|line| matches!(line, Line::Heading))
                .collect();
            let stepping = (lines.iter())
                .map(|line| matches!(line, Line::Step(index) if !steps.steps[*index].forced))
                .collect();
            let visible = (editor::terminal_size().1 / 2).max(select::VISIBLE);
            let picker = select::Picker::select(
                "Next steps",
                visible,
                rows.len(),
                at,
                None,
                |index, width| clip(&rows[index], width),
            );
            let picker = picker
                .headed(headings)
                .noting(select::step_hint("change", &[], "back"), notes)
                .stepping(stepping)
                .held();
            let (index, back) = match screen.pick_or_act(picker) {
                Picked::Row(Some(index)) => (index, None),
                Picked::Act(Act::Back, index, _) => (index, Some(true)),
                Picked::Act(Act::Forward, index, _) => (index, Some(false)),
                _ => return,
            };
            chosen = None;
            match lines[index] {
                Line::Apply => self.choose_suggestions(&steps),
                Line::Step(index) => {
                    let step = &steps.steps[index];
                    chosen = Some((step.source.clone(), step.target.clone()));
                    match back {
                        _ if step.forced => {}
                        None => self.choose_next_step(&steps, step),
                        Some(back) => self.step_next_step(&steps, step, back),
                    }
                }
                Line::Heading => {}
            }
        }
    }

    /// Saves what the command sets suggest for the steps without a setting of their own, for
    /// this project or all projects.
    fn choose_suggestions(&mut self, steps: &NextSteps) {
        let Some(screen) = &self.screen else {
            return;
        };
        let suggested = steps.suggested();
        let list = (suggested.iter())
            .filter_map(|step| {
                let suggestion = step.suggestion()?;
                let words = edge_words(suggestion.edge);
                Some(format!("/{} → {}: {words}", step.source, target_name(step)))
            })
            .collect::<Vec<_>>()
            .join("; ");
        let choices = [
            ("In all projects", Scope::Global),
            ("In this project", Scope::Project),
        ];
        let project = shortened(&steps.project.display().to_string());
        let global = (steps.global.as_ref()).map(|path| shortened(&path.display().to_string()));
        let mut masked: Vec<String> = Vec::new();
        for step in &suggested {
            let source = format!("/{}", step.source);
            let by_project = Some(Scope::Project) == step.setting.map(|setting| setting.scope);
            if by_project && !masked.contains(&source) {
                masked.push(source);
            }
        }
        let held = match masked.is_empty() {
            true => String::new(),
            false => format!(
                " Here, this project's setting for any other command after {} still holds.",
                masked.join(", ")
            ),
        };
        let notes = (choices.iter())
            .map(|(_, scope)| match (scope, &global) {
                (Scope::Global, None) => "Not available: HOME is not set.".to_owned(),
                (Scope::Global, Some(global)) => {
                    format!("Saved for all projects in {global}: {list}.{held}")
                }
                (Scope::Project, _) => format!("Saved for this project in {project}: {list}."),
            })
            .collect();
        let title = apply_label(suggested.len());
        let picker = select::Picker::select(
            &title,
            select::VISIBLE,
            choices.len(),
            0,
            None,
            |index, width| clip(choices[index].0, width),
        );
        let Some(index) = screen.pick(picker.noting(back_keys("select"), notes).held()) else {
            return;
        };
        if let Err(error) = self.session.agent.apply_suggestions(choices[index].1) {
            self.say(&format!("Error: suggested settings not saved: {error}"));
        }
    }

    /// What follows `step` after the one set, or with `back` before it, among what
    /// `choose_next_step` offers, passing over all projects' without a home; saved at once.
    fn step_next_step(&mut self, steps: &NextSteps, step: &NextStep, back: bool) {
        let usable = |index: usize| match STEP_CHOICES[index].1 {
            Some((_, Scope::Global)) => steps.global.is_some(),
            _ => true,
        };
        let current = step_choice(step);
        if let Some(index) = select::stepped(current, STEP_CHOICES.len(), back, usable) {
            self.set_next_step(step, STEP_CHOICES[index].1);
        }
    }

    fn set_next_step(&mut self, step: &NextStep, chosen: Option<(Edge, Scope)>) {
        let target = step.target.as_deref();
        if let Err(error) = self
            .session
            .agent
            .set_next_step(&step.source, target, chosen)
        {
            self.say(&format!("Error: next step not saved: {error}"));
        }
    }

    /// What follows `step`: continue automatically or ask, for this project or all of them, or
    /// autopilot decides; saved at once.
    fn choose_next_step(&mut self, steps: &NextSteps, step: &NextStep) {
        let Some(screen) = &self.screen else {
            return;
        };
        let current = step_choice(step);
        let project = shortened(&steps.project.display().to_string());
        let global = (steps.global.as_ref()).map(|path| shortened(&path.display().to_string()));
        let wildcard =
            (steps.steps.iter()).any(|other| other.source == step.source && other.target.is_none());
        let source = format!("/{}", step.source);
        let suggests = |choice: &Option<(Edge, Scope)>| match (&step.suggested, choice) {
            (Some(suggested), Some((edge, _))) if suggested.edge == *edge => {
                format!(" {} suggests this.", suggested.set)
            }
            _ => String::new(),
        };
        let notes = (STEP_CHOICES.iter())
            .map(|(_, choice)| match choice {
                Some((edge, Scope::Project)) => {
                    format!(
                        "{} Saved for this project in {project}.",
                        meaning(*edge, &source)
                    )
                }
                Some((_, Scope::Global)) if global.is_none() => {
                    "Not available: HOME is not set.".to_owned()
                }
                Some((edge, Scope::Global)) => {
                    let instead = match step.in_project {
                        true => {
                            ", and taken out of this project's file, whose setting would hold here"
                        }
                        false => "",
                    };
                    let global = global.as_deref().unwrap_or_default();
                    let meaning = meaning(*edge, &source);
                    format!("{meaning} Saved for all projects in {global}{instead}.")
                }
                None => {
                    let out = match (step.in_project, step.in_global) {
                        (true, true) => {
                            " Takes its settings out of this project's file and the \
                                         file for all projects."
                        }
                        (true, false) => " Takes its setting out of this project's file.",
                        (false, true) => " Takes its setting out of the file for all projects.",
                        (false, false) => "",
                    };
                    let still = match wildcard && step.target.is_some() {
                        true => " The setting for any other command still holds; change that too.",
                        false => "",
                    };
                    format!("{AUTOPILOT_DECIDES}{out}{still}")
                }
            })
            .zip(STEP_CHOICES.iter())
            .map(|(note, (_, choice))| note + &suggests(choice))
            .collect();
        let title = format!("After {source} → {}", target_name(step));
        let picker = select::Picker::select(
            &title,
            select::VISIBLE,
            STEP_CHOICES.len(),
            current.unwrap_or(0),
            current,
            |index, width| clip(STEP_CHOICES[index].0, width),
        );
        let Some(index) = screen.pick(picker.noting(back_keys("select"), notes).held()) else {
            return;
        };
        self.set_next_step(step, STEP_CHOICES[index].1);
    }

    /// The publications of every set: under its name, each tool for all its commands, then a
    /// row for each command, which Enter opens (`command`: that command's tools only). Enter
    /// changes a tool's, and Left and Right step it. The next publication uses the files as
    /// changed.
    fn choose_approvals(&mut self, command: Option<&str>) {
        enum Line {
            Heading,
            Tool(usize),
            Command(String),
        }
        let mut at = 0;
        loop {
            let Some(screen) = &self.screen else {
                return;
            };
            let approvals = self.session.agent.approvals();
            if approvals.list.is_empty() {
                return;
            }
            let names = (approvals.commands()).filter_map(|approval| approval.command.as_ref());
            let width = (scramjet::agent::PUBLICATION_TOOLS.iter())
                .map(|tool| publishes(tool).0.width())
                .chain(names.map(|name| name.width() + 1))
                .max()
                .unwrap_or(0);
            let mut rows = Vec::new();
            let mut lines = Vec::new();
            let mut notes = Vec::new();
            let heading = |rows: &mut Vec<String>, lines: &mut Vec<Line>, text: String| {
                rows.push(text);
                lines.push(Line::Heading);
            };
            let mut named = None;
            for (index, approval) in approvals.list.iter().enumerate() {
                match (command, &approval.command) {
                    (Some(wanted), Some(name)) if wanted == name => {
                        if named.is_none() {
                            heading(&mut rows, &mut lines, format!("/{name}"));
                            named = Some(());
                        }
                    }
                    (Some(_), _) => continue,
                    (None, None) => {
                        if approval.tool == scramjet::agent::PUBLICATION_TOOLS[0] {
                            heading(&mut rows, &mut lines, approval.set.clone());
                        }
                    }
                    (None, Some(name)) => {
                        if approval.tool == scramjet::agent::PUBLICATION_TOOLS[0] {
                            let own: Vec<_> = (approvals.list.iter())
                                .filter(|other| other.command.as_ref() == Some(name))
                                .collect();
                            let shown = format!("/{name}");
                            rows.push(format!("  {shown:width$}  {}", command_summary(&own)));
                            lines.push(Line::Command(name.clone()));
                        }
                        continue;
                    }
                }
                let value = approval_value(approval, &approvals);
                rows.push(format!("  {:width$}  {value}", publishes(approval.tool).0));
                lines.push(Line::Tool(index));
            }
            for line in &lines {
                match line {
                    Line::Heading => notes.push(String::new()),
                    Line::Tool(index) => {
                        notes.push(approval_note(&approvals.list[*index], &approvals));
                    }
                    Line::Command(name) => notes.push(format!(
                        "Enter shows /{name}'s own settings, which go before those for all its set's \
                         commands."
                    )),
                }
            }
            let headings = lines
                .iter()
                .map(|line| matches!(line, Line::Heading))
                .collect();
            let stepping = (lines.iter())
                .map(|line| matches!(line, Line::Tool(_)))
                .collect();
            let visible = (editor::terminal_size().1 / 2).max(select::VISIBLE);
            let title = match command {
                Some(name) => format!("Publishing: /{name}"),
                None => "Publishing".to_owned(),
            };
            let picker = select::Picker::select(
                &title,
                visible,
                rows.len(),
                at.min(rows.len() - 1),
                None,
                |index, width| clip(&rows[index], width),
            );
            let picker = picker
                .headed(headings)
                .noting(select::step_hint("change", &[], "back"), notes)
                .stepping(stepping)
                .held();
            let (index, back) = match screen.pick_or_act(picker) {
                Picked::Row(Some(index)) => (index, None),
                Picked::Act(Act::Back, index, _) => (index, Some(true)),
                Picked::Act(Act::Forward, index, _) => (index, Some(false)),
                _ => return,
            };
            at = index;
            match (&lines[index], back) {
                (Line::Heading, _) | (Line::Command(_), Some(_)) => {}
                (Line::Command(name), None) => self.choose_approvals(Some(name)),
                (Line::Tool(index), None) => {
                    self.choose_approval(&approvals, &approvals.list[*index])
                }
                (Line::Tool(index), Some(back)) => {
                    let approval = &approvals.list[*index];
                    let usable = |index: usize| match APPROVAL_CHOICES[index].1 {
                        Some((_, Scope::Global)) => approvals.global.is_some(),
                        _ => true,
                    };
                    let current = approval_choice(approval);
                    if let Some(next) =
                        select::stepped(current, APPROVAL_CHOICES.len(), back, usable)
                    {
                        self.set_approval(approval, APPROVAL_CHOICES[next].1);
                    }
                }
            }
        }
    }

    /// Whether `approval`'s publications ask first or publish without asking, for this project
    /// or all projects, or go by what is more general; saved at once.
    fn choose_approval(&mut self, approvals: &Approvals, approval: &Approval) {
        let Some(screen) = &self.screen else {
            return;
        };
        let set = &approval.set;
        let last = match &approval.command {
            Some(_) => format!(
                "As for all {set} commands ({})",
                asks(fallback(approval, approvals))
            ),
            None => format!("As each {set} command says"),
        };
        let current = approval_choice(approval);
        let project = shortened(&approvals.project.display().to_string());
        let global = (approvals.global.as_ref()).map(|path| shortened(&path.display().to_string()));
        let held = match (&approval.command, whole_set(approval, approvals)) {
            (Some(_), Some(row)) if row.in_project => {
                format!(" Here, this project's setting for all {set} commands still holds.")
            }
            _ => String::new(),
        };
        let notes = (APPROVAL_CHOICES.iter())
            .map(|(_, choice)| match choice {
                Some((publication, Scope::Project)) => {
                    format!(
                        "{} Saved for this project in {project}.",
                        publication_meaning(*publication)
                    )
                }
                Some((_, Scope::Global)) if global.is_none() => {
                    "Not available: HOME is not set.".to_owned()
                }
                Some((publication, Scope::Global)) => {
                    let instead = match approval.in_project {
                        true => {
                            ", and taken out of this project's file, whose setting would hold here"
                        }
                        false => "",
                    };
                    let global = global.as_deref().unwrap_or_default();
                    format!(
                        "{} Saved for all projects in {global}{instead}.{held}",
                        publication_meaning(*publication)
                    )
                }
                None => {
                    let by = match &approval.command {
                        Some(_) => format!(
                            "It goes by your setting for all {set} commands, else what {set} says, \
                             else asks."
                        ),
                        None => format!(
                            "Each command goes by its own setting, else what {set} says, else asks."
                        ),
                    };
                    let out = match (approval.in_project, approval.in_global) {
                        (true, true) => {
                            " Takes its settings out of this project's file and the file for all \
                             projects."
                        }
                        (true, false) => " Takes its setting out of this project's file.",
                        (false, true) => " Takes its setting out of the file for all projects.",
                        (false, false) => "",
                    };
                    by + out
                }
            })
            .collect();
        let (_, does) = publishes(approval.tool);
        let title = match &approval.command {
            Some(name) => format!("When /{name} {does}"),
            None => format!("When a {set} command {does}"),
        };
        let label = |index: usize| match APPROVAL_CHOICES[index] {
            (_, None) => last.as_str(),
            (label, _) => label,
        };
        let picker = select::Picker::select(
            &title,
            select::VISIBLE,
            APPROVAL_CHOICES.len(),
            current.unwrap_or(0),
            current,
            |index, width| clip(label(index), width),
        );
        let Some(index) = screen.pick(picker.noting(back_keys("select"), notes).held()) else {
            return;
        };
        self.set_approval(approval, APPROVAL_CHOICES[index].1);
    }

    fn set_approval(&mut self, approval: &Approval, chosen: Option<(Publication, Scope)>) {
        if let Err(error) =
            (self.session.agent).set_approval(&approval.key(), approval.tool, chosen)
        {
            self.say(&format!("Error: publishing not saved: {error}"));
        }
    }

    /// What the session loaded, each with where it comes from, under headings, the problems
    /// first; the notes say more, and Enter opens a row's file in the user's editor
    /// (`edit_installed`), the list then showing that file's row again, or, for a link that
    /// leads nowhere, offers to remove it (`remove_link`).
    fn show_installed(&mut self) {
        self.show_listing("Installed", installed::listing);
    }

    /// `show_installed`'s list, titled `title`, with the rows `build` gives.
    pub(super) fn show_listing(
        &mut self,
        title: &str,
        build: impl Fn(&installed::Loaded) -> installed::Listing,
    ) {
        let mut at = 0;
        let mut edited: Option<PathBuf> = None;
        loop {
            let Some(screen) = &self.screen else {
                return;
            };
            let found = self.session.agent.installed();
            let problems = self.problems(&found);
            let listing = build(&self.loaded(&found, &problems));
            if listing.rows.is_empty() {
                return;
            }
            if let Some(file) = edited.take() {
                at = listing.row_of(&file, at).unwrap_or(at);
            }
            let visible = (editor::terminal_size().1 / 2).max(select::VISIBLE);
            let rows = &listing.rows;
            let picker =
                select::Picker::select(title, visible, rows.len(), at, None, |index, width| {
                    clip(&rows[index], width)
                });
            let picker = (picker.headed(listing.headings)).noting(back_keys("edit"), listing.notes);
            let Some(index) = screen.pick(picker.held()) else {
                return;
            };
            at = index;
            if let Some(file) = &listing.files[index] {
                match installed::broken_link(file) {
                    Some(target) => self.remove_link(file, &target),
                    None if listing.approved[index] && self.forget_approval(file) => {}
                    None if (listing.project_hooks[index])
                        .is_some_and(|approval| self.project_hooks_approval(file, approval)) => {}
                    None => {
                        self.edit_installed(file);
                        edited = Some(file.clone());
                    }
                }
            }
        }
    }

    /// Opens `file` in `$VISUAL` or `$EDITOR`; when it changed, reads what was loaded again, as
    /// `/reload` does, or, while a turn waits (`/reload` waits for turns), says to run it after.
    fn edit_installed(&mut self, file: &Path) {
        let Some(screen) = &self.screen else {
            return;
        };
        let before = std::fs::read(file).ok();
        if let (None, Some(directory)) = (&before, file.parent())
            && let Err(error) = std::fs::create_dir_all(directory)
        {
            return self.say(&format!("Error: {error}"));
        }
        if let Err(error) = screen.edit(file) {
            return self.say(&format!("Error: {error}"));
        }
        if std::fs::read(file).ok() == before {
            return;
        }
        match self.in_turn {
            true => {
                let shown = shortened(&file.display().to_string());
                let note = format!("{shown} changed; run /reload once the turn ends");
                self.say_styled(style::MUTED, &note);
            }
            false => self.reload(),
        }
    }

    /// Asks whether to open the project agent `file` or forget the user's approval of running
    /// the project's agents, and forgets it when chosen; `false`: open the file.
    fn forget_approval(&mut self, file: &Path) -> bool {
        let Some(screen) = &self.screen else {
            return true;
        };
        let choices = [
            Choice {
                label: format!("Open {}", shortened(&file.display().to_string())),
                description: None,
                value: String::new(),
            },
            Choice {
                label: "Forget the approval of this project's agents".to_owned(),
                description: Some(
                    "The next subagent call naming one of them asks again before it runs."
                        .to_owned(),
                ),
                value: String::new(),
            },
        ];
        let question = select::Picker::question("Open it, or forget the approval?", &choices, None);
        match screen.pick(question.held()) {
            Some(0) => false,
            Some(_) => {
                match self.session.agent.forget_project_agents() {
                    Ok(0) => self.say("No approval of this project's agents to forget"),
                    Ok(_) => self
                        .say_styled(style::MUTED, "Forgot the approval of this project's agents"),
                    Err(error) => self.say(&format!("Error: the approval stays: {error}")),
                }
                true
            }
            None => true,
        }
    }

    /// Asks whether to open `file`, which gives some of the project's own hooks, or to approve
    /// them (forget the approval when `approval` covers them), and does it when chosen; `false`:
    /// open the file.
    fn project_hooks_approval(&mut self, file: &Path, approval: ProjectApproval) -> bool {
        let Some(screen) = &self.screen else {
            return true;
        };
        let open = Choice {
            label: format!("Open {}", shortened(&file.display().to_string())),
            description: None,
            value: String::new(),
        };
        let (question, change) = match approval {
            ProjectApproval::Approved => (
                "Open it, or forget the approval?",
                Choice {
                    label: "Forget the approval of this project's hooks".to_owned(),
                    description: Some("They stop running until you approve them again.".to_owned()),
                    value: String::new(),
                },
            ),
            _ => (
                "Approve this project's hooks?",
                Choice {
                    label: "Approve this project's hooks".to_owned(),
                    description: Some(
                        "Project hooks are repo-controlled and run as you, outside the sandbox: \
                         approve them only in a repository you trust. Remembered for this \
                         project until one of its hook files is added or changed."
                            .to_owned(),
                    ),
                    value: String::new(),
                },
            ),
        };
        let choices = match approval {
            ProjectApproval::Approved => [open, change],
            _ => [change, open],
        };
        let question = select::Picker::question(question, &choices, None);
        let Some(chosen) = screen.pick(question.held()) else {
            return true;
        };
        let approved = approval == ProjectApproval::Approved;
        if chosen == usize::from(!approved) {
            return false;
        }
        let agent = &mut self.session.agent;
        match approved {
            true => {
                match agent.forget_project_hooks() {
                    Ok(_) => self.say_styled(
                        style::MUTED,
                        "Forgot the approval of this project's hooks; they no longer run",
                    ),
                    Err(error) => self.say(&format!("Error: the approval stays: {error}")),
                }
                true
            }
            false => {
                match agent.approve_project_hooks() {
                    Ok(_) => self.say_styled(style::MUTED, "Approved this project's hooks"),
                    Err(error) => self.say(&format!("Error: not approved: {error}")),
                }
                true
            }
        }
    }

    /// Removes the link `file`, which leads to `target`, once the user confirms and while it
    /// still leads nowhere, then reads what was loaded again as `edit_installed` does.
    fn remove_link(&mut self, file: &Path, target: &Path) {
        let Some(screen) = &self.screen else {
            return;
        };
        let shown = |path: &Path| shortened(&path.display().to_string());
        let (link, target) = (shown(file), shown(target));
        let choices = [
            Choice {
                label: "Keep it".to_owned(),
                description: None,
                value: String::new(),
            },
            Choice {
                label: format!("Remove {link}"),
                description: Some(format!(
                    "It leads to {target}, which is not there. Only the link goes."
                )),
                value: String::new(),
            },
        ];
        let question = select::Picker::question("Remove this broken link?", &choices, None);
        if screen.pick(question.held()) != Some(1) {
            return;
        }
        if installed::broken_link(file).is_none() {
            return self.say(&format!("{link} no longer leads nowhere; left as it is"));
        }
        if let Err(error) = std::fs::remove_file(file) {
            return self.say(&format!("Error: {link} not removed: {error}"));
        }
        self.say_styled(style::MUTED, &format!("Removed {link}, a link to {target}"));
        match self.in_turn {
            true => self.say_styled(style::MUTED, "Run /reload once the turn ends"),
            false => self.reload(),
        }
    }

    pub(super) fn loaded<'a>(
        &'a self,
        found: &'a Installed,
        problems: &'a [Problem],
    ) -> installed::Loaded<'a> {
        installed::Loaded {
            installed: found,
            commands: self.session.agent.commands().list(),
            skills: self.session.agent.skills().list(),
            settings: self.session.settings.path(),
            problems,
            hooks: (self.session.agent).listed_hooks(&self.session.settings.hooks),
            hook_warnings: &self.session.settings.hook_warnings,
            site: &self.session.settings.site_packages,
        }
    }
}

/// What follows a command's next step, as the list of next steps shows it, with what its set
/// suggests when that would change it.
fn step_value(step: &NextStep) -> String {
    let value = match step.setting {
        None if step.forced => "always continues".to_owned(),
        None => "autopilot decides".to_owned(),
        Some(setting) => {
            let edge = edge_words(setting.edge);
            match (setting.any_other, setting.scope) {
                (true, _) => format!("{edge} · as any other command"),
                (false, Scope::Project) => format!("{edge} · this project"),
                (false, Scope::Global) => format!("{edge} · all projects"),
            }
        }
    };
    match step.suggestion() {
        Some(suggestion) => format!("{value} · suggested: {}", edge_words(suggestion.edge)),
        None => value,
    }
}

/// What follows a step that goes by `edge`, as the next steps' rows and choices word it.
fn edge_words(edge: Edge) -> &'static str {
    match edge {
        Edge::Chain => "continue automatically",
        Edge::Pause => "ask me",
    }
}

/// The row that saves what the command sets suggest for `count` steps.
fn apply_label(count: usize) -> String {
    match count {
        1 => "Apply 1 suggested setting".into(),
        count => format!("Apply {count} suggested settings"),
    }
}

/// The step's command, or what stands for any other.
fn target_name(step: &NextStep) -> String {
    match &step.target {
        Some(target) => format!("/{target}"),
        None => "any other command".into(),
    }
}

/// What `edge` does after `source`, in a sentence.
fn meaning(edge: Edge, source: &str) -> String {
    match edge {
        Edge::Chain => format!("The recommended step runs as soon as {source} finishes."),
        Edge::Pause => "The next steps wait for you to choose, also with autopilot on.".into(),
    }
}

/// The note under a next step: what happens, where that is set, and why the files are not used.
fn step_note(step: &NextStep, steps: &NextSteps, autopilot: bool) -> String {
    let source = format!("/{}", step.source);
    let target = target_name(step);
    if step.forced {
        return format!(
            "{source} always runs {target} next: the command says so, and no setting changes it."
        );
    }
    let when = match &step.target {
        Some(_) => format!("When {source} finishes and recommends {target}"),
        None => {
            format!("When {source} finishes and recommends a step without a setting of its own")
        }
    };
    let what = match step.setting.map(|setting| setting.edge) {
        Some(Edge::Chain) => format!("{when}, it runs at once."),
        Some(Edge::Pause) => {
            format!("{when}, the next steps wait for you to choose, also with autopilot on.")
        }
        None => {
            let state = if autopilot { "on" } else { "off" };
            format!(
                "{when}: with autopilot on, it runs after a 3-second countdown; off, the next \
                 steps wait for you to choose. Autopilot is {state}."
            )
        }
    };
    let file = |scope| {
        let path = match scope {
            Scope::Project => Some(&steps.project),
            Scope::Global => steps.global.as_ref(),
        };
        path.map_or_else(String::new, |path| shortened(&path.display().to_string()))
    };
    let from = match step.setting {
        None => String::new(),
        Some(Setting {
            any_other: true,
            scope,
            ..
        }) => format!(
            " As any other command after {source}, set in {}.",
            file(scope)
        ),
        Some(Setting {
            scope: Scope::Project,
            ..
        }) => format!(" Set for this project in {}.", file(Scope::Project)),
        Some(Setting {
            scope: Scope::Global,
            ..
        }) => format!(" Set for all projects in {}.", file(Scope::Global)),
    };
    let suggests = match &step.suggested {
        Some(suggested) => format!(
            " {} suggests: {}.",
            suggested.set,
            edge_words(suggested.edge)
        ),
        None => String::new(),
    };
    match steps.problems.is_empty() {
        true => what + &from + &suggests,
        false => format!("{what}{suggests} {}", not_used(&steps.problems)),
    }
}

/// Why the `autonomy.yaml` files are not used.
fn not_used(problems: &[String]) -> String {
    format!(
        "Not used now, as {}; until that is fixed, autopilot decides every step.",
        problems.join("; ")
    )
}

/// What a publication tool does: as a row names it, and in a sentence.
fn publishes(tool: &str) -> (&'static str, &'static str) {
    match tool {
        "create_issue" => ("create an issue", "creates an issue"),
        "create_pr" => ("create a pull request", "creates a pull request"),
        "add_issue_comment" => ("comment on an issue", "comments on an issue"),
        _ => ("comment on a pull request", "comments on a pull request"),
    }
}

fn asks(publication: Publication) -> &'static str {
    match publication {
        Publication::Ask => "ask me",
        Publication::Auto => "publish without asking",
    }
}

/// Which of `APPROVAL_CHOICES` `approval` has: the last without a setting of its own, none
/// when its own is hidden by one for all the set's commands in this project.
fn approval_choice(approval: &Approval) -> Option<usize> {
    if !approval.in_project && !approval.in_global {
        return Some(APPROVAL_CHOICES.len() - 1);
    }
    match approval.setting {
        Some(Chosen {
            publication,
            scope,
            whole_set,
        }) if !whole_set || approval.command.is_none() => {
            (APPROVAL_CHOICES.iter()).position(|(_, choice)| *choice == Some((publication, scope)))
        }
        _ => None,
    }
}

/// The row for all the commands of `approval`'s set, with its tool.
fn whole_set<'a>(approval: &Approval, approvals: &'a Approvals) -> Option<&'a Approval> {
    (approvals.list.iter())
        .find(|row| row.command.is_none() && row.set == approval.set && row.tool == approval.tool)
}

/// What applies to a command's publications without its own setting: the user's for all its
/// set's commands, else its set's default, else ask.
fn fallback(approval: &Approval, approvals: &Approvals) -> Publication {
    let set = whole_set(approval, approvals).and_then(|row| row.setting);
    (set.map(|chosen| chosen.publication))
        .or(approval.default)
        .unwrap_or(Publication::Ask)
}

/// What a choice means, in a sentence.
fn publication_meaning(publication: Publication) -> &'static str {
    match publication {
        Publication::Ask => "It shows you what it will publish and waits for your approval.",
        Publication::Auto => {
            "Published without showing it to you first, in the project's own repository only."
        }
    }
}

fn scope_words(scope: Scope) -> &'static str {
    match scope {
        Scope::Project => "this project",
        Scope::Global => "all projects",
    }
}

/// Whether publications with a tool ask first, and who says so.
fn approval_value(approval: &Approval, approvals: &Approvals) -> String {
    if !approvals.problems.is_empty() {
        return "ask me · a file has an error".into();
    }
    let set = &approval.set;
    match (approval.setting, &approval.command) {
        (Some(chosen), Some(_)) if chosen.whole_set => format!(
            "{} · all {set} commands, {}",
            asks(chosen.publication),
            scope_words(chosen.scope)
        ),
        (Some(chosen), _) => format!(
            "{} · {}",
            asks(chosen.publication),
            scope_words(chosen.scope)
        ),
        (None, Some(_)) => match approval.default {
            Some(publication) => format!("{} · as {set} says", asks(publication)),
            None => "ask me · by default".to_owned(),
        },
        (None, None) => {
            let suggested = (approvals.commands())
                .any(|row| row.set == *set && row.tool == approval.tool && row.default.is_some());
            match suggested {
                true => format!("as {set} says for each"),
                false => "ask me · by default".to_owned(),
            }
        }
    }
}

/// The note under publications with a tool: what happens, and who says so.
fn approval_note(approval: &Approval, approvals: &Approvals) -> String {
    let (_, does) = publishes(approval.tool);
    let set = &approval.set;
    let when = match &approval.command {
        Some(name) => format!("When /{name} {does} in the project's own repository"),
        None => format!("When a {set} command {does} in the project's own repository"),
    };
    if !approvals.problems.is_empty() {
        return format!(
            "{when}, it waits for your approval. {}",
            every_one_asks(&approvals.problems)
        );
    }
    if approval.setting.is_none() && approval.command.is_none() {
        return format!(
            "{when}, it goes by the command's own setting, else what {set} says, else asks."
        );
    }
    let what = match approval.applies() {
        Publication::Ask => {
            format!("{when}, it shows you what it will publish and waits for your approval.")
        }
        Publication::Auto => format!(
            "{when}, it publishes without showing it to you first; what was written is still \
             checked."
        ),
    };
    let project = shortened(&approvals.project.display().to_string());
    let global = (approvals.global.as_ref()).map(|path| shortened(&path.display().to_string()));
    let file = |scope| match scope {
        Scope::Project => project.clone(),
        Scope::Global => global.clone().unwrap_or_default(),
    };
    let from = match approval.setting {
        Some(chosen) if chosen.whole_set && approval.command.is_some() => format!(
            " Your setting for all {set} commands, for {}, in {}.",
            scope_words(chosen.scope),
            file(chosen.scope)
        ),
        Some(chosen) => format!(
            " Your setting for {}, in {}.",
            scope_words(chosen.scope),
            file(chosen.scope)
        ),
        None if approval.default.is_some() => {
            format!(" As {set} says, in its autonomy-defaults.yaml.")
        }
        None => format!(" {set} says nothing about it, so it asks."),
    };
    what + &from
}

/// Why a file with the publication settings is not used.
fn every_one_asks(problems: &[String]) -> String {
    format!(
        "Not used now, as {}; until that is fixed, every publication asks.",
        problems.join("; ")
    )
}

/// How many of `approvals` publish without asking, or that all ask.
fn command_summary(approvals: &[&Approval]) -> String {
    let auto = (approvals.iter())
        .filter(|approval| approval.applies() == Publication::Auto)
        .count();
    match auto {
        0 => "ask me for all".to_owned(),
        auto => format!("publish without asking: {auto}"),
    }
}

/// The value of `/settings`' row for publishing: how many of the commands' publications go
/// without asking.
fn approvals_summary(approvals: &Approvals) -> String {
    if !approvals.problems.is_empty() {
        return "ask me: a file has an error".into();
    }
    if approvals.list.is_empty() {
        return "no command loaded".into();
    }
    command_summary(&approvals.commands().collect::<Vec<_>>())
}

/// The value of `/settings`' row for the next steps: how many go which way.
fn steps_summary(steps: &NextSteps) -> String {
    if !steps.problems.is_empty() {
        return "not used: a file has an error".into();
    }
    if steps.steps.is_empty() {
        return "no command has any".into();
    }
    let count = |edge| {
        (steps.steps.iter())
            .filter(|step| step.setting.is_some_and(|setting| setting.edge == edge))
            .count()
    };
    let parts: Vec<String> = [
        ("continue automatically", count(Edge::Chain)),
        ("ask me", count(Edge::Pause)),
    ]
    .into_iter()
    .filter(|(_, count)| *count > 0)
    .map(|(words, count)| format!("{words}: {count}"))
    .collect();
    let summary = match parts.is_empty() {
        true => "autopilot decides all".to_owned(),
        false => parts.join(" · "),
    };
    match steps.suggested().len() {
        0 => summary,
        suggested => format!("{summary} · suggested: {suggested}"),
    }
}

#[cfg(test)]
mod tests;
