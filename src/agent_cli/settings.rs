//! scramjet-rs's own settings file, `$XDG_CONFIG_HOME/scramjet/settings.json` (by default
//! under `~/.config`), apart from Scramjet's, in its format and with its key names where the
//! behavior matches.
use super::animation::Animation;
use super::banner::Banner;
use super::bottom::Bottom;
use super::design::Design;
use super::keymap::{self, Binding};
use super::packages::{self, Source};
use super::sessions::Chains;
use super::tree::Filter;
use super::{background, theme};
use scramjet::agent::{
    CODING_TOOLS, ClaudeCode, Compacting, DEFAULT_TOOLS, HARNESS_TOOLS, MCP_CALL, MCP_SEARCH,
    McpServer, Reach, Retries, SandboxMode, UserShell, offline, shortened, write_replacing,
};
use serde_json::{Map, Value, json};

mod installs;
mod mcp;
mod project;
mod rows;
pub(super) use installs::{
    Installed, SITE_PACKAGES, extras, package_sets, same_directory, scramjet_1_extension,
};
pub(super) use mcp::mcp_config;
pub(super) use project::Rows;
pub(super) use rows::{APPEARANCE_ROWS, CHOICES, CLAUDE_ROWS, Row, SWITCHES, groups, marked};
use std::{
    fs::File,
    io,
    path::{Path, PathBuf},
    time::Duration,
};

/// Scramjet's thinking levels; its `off` is the `none` requests send.
pub(super) const LEVELS: [&str; 7] = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];

/// Scramjet's name for an effort level as requests send it.
pub(super) fn scramjet_level(level: &str) -> &str {
    if level == "none" { "off" } else { level }
}

/// The name requests send for one of Scramjet's thinking levels, or for their own `none`;
/// `None` for another word.
pub(super) fn card_level(level: &str) -> Option<&str> {
    match level {
        "off" | "none" => Some("none"),
        level => LEVELS.contains(&level).then_some(level),
    }
}

/// Scramjet's layout preferences the full screen follows as they change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Layout {
    /// `scrollWheelStep`: the lines a notch of the mouse wheel scrolls.
    pub(super) wheel_step: usize,
    /// `editorMaxHeightPercent`: the share of the screen's rows the prompt's text takes at most.
    pub(super) editor_share: usize,
    /// `autocompleteMaxVisible`: the most entries a completion list shows at once.
    pub(super) completion_rows: usize,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            wheel_step: 3,
            editor_share: 30,
            completion_rows: 5,
        }
    }
}

/// Each layout key, its range as Scramjet keeps it, and the values `/settings` cycles through.
const LAYOUT_KEYS: [(Row, &str, u64, u64, &[usize]); 3] = [
    (
        Row::WheelStep,
        "scrollWheelStep",
        1,
        20,
        &[
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20,
        ],
    ),
    (
        Row::PromptHeight,
        "editorMaxHeightPercent",
        10,
        50,
        &[10, 15, 20, 25, 30, 35, 40, 45, 50],
    ),
    (
        Row::CompletionRows,
        "autocompleteMaxVisible",
        3,
        20,
        &[3, 5, 7, 10, 15, 20],
    ),
];

impl Layout {
    fn slot(&mut self, row: Row) -> &mut usize {
        match row {
            Row::WheelStep => &mut self.wheel_step,
            Row::PromptHeight => &mut self.editor_share,
            _ => &mut self.completion_rows,
        }
    }
}

/// What Escape twice on an empty prompt opens (`doubleEscapeAction`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum DoubleEscape {
    Tree,
    Fork,
    Nothing,
}

impl DoubleEscape {
    const ALL: [Self; 3] = [Self::Tree, Self::Fork, Self::Nothing];
}

/// When the agent's coding tools run with the credential stores hidden (`hideCredentials`, a
/// key of scramjet-rs's own); never by default (user decision, 2026-11-11).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum HideCredentials {
    /// In turns that no one started: a next step run at once, and `-p`.
    Unattended,
    Always,
    Never,
}

impl HideCredentials {
    const ALL: [Self; 3] = [Self::Unattended, Self::Always, Self::Never];

    /// Whether a turn hides them; `unattended`: it started without the user.
    pub(super) fn hides(self, unattended: bool) -> bool {
        match self {
            Self::Unattended => unattended,
            Self::Always => true,
            Self::Never => false,
        }
    }
}

/// The model a launch starts a new session with (`startupModel`), as Scramjet's: the one last
/// chosen in the project, else anywhere, or the one last chosen anywhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum StartupModel {
    PerDirectory,
    Global,
}

impl StartupModel {
    const ALL: [Self; 2] = [Self::PerDirectory, Self::Global];
}

/// How a Markdown file the agent reads shows (`markdown.toolDisplay`), as Scramjet's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum MarkdownReads {
    /// As a document.
    Rendered,
    Source,
}

impl MarkdownReads {
    const ALL: [Self; 2] = [Self::Rendered, Self::Source];
}

/// How many queued messages go to the model at once (`steeringMode`, `followUpMode`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Delivery {
    All,
    OneAtATime,
}

impl Delivery {
    const ALL: [Self; 2] = [Self::All, Self::OneAtATime];
}

/// A list of paths `/sandbox` edits: `sandbox.filesystem`'s `allowWrite`, `denyRead` and
/// `allowRead`, the main agent's or subagents'.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum PathList {
    Writable,
    Hidden,
    Readable,
}

#[derive(Debug)]
pub(super) struct Settings {
    /// `None` without `XDG_CONFIG_HOME` and `HOME`: nothing is read or saved.
    path: Option<PathBuf>,
    pub(super) hide_thinking_block: bool,
    pub(super) double_escape: DoubleEscape,
    /// `copyOnSelect`: a completed mouse selection is copied; by default only on macOS, whose
    /// terminals keep Command+C to themselves.
    pub(super) copy_on_select: bool,
    /// `copyMarkdown`: a selection in a reply copies its markdown, rather than the text shown.
    pub(super) copy_markdown: bool,
    /// `claudeCode`: which of Claude Code's own files are read.
    pub(super) claude_code: ClaudeCode,
    /// `spellCheck`: misspelled words in the prompt are underlined.
    pub(super) spell_check: bool,
    /// `images.autoResize`: images too large to send are scaled down, as Scramjet's.
    pub(super) resize_images: bool,
    /// `images.blockImages`: no image is sent to any model, as Scramjet's.
    pub(super) block_images: bool,
    pub(super) layout: Layout,
    /// `retainTranscriptOnExit`: leaving the full screen for good writes the conversation into
    /// the terminal's scrollback, as Scramjet's.
    pub(super) retain_transcript: bool,
    /// `collapseChangelog`: What's new and `/changelog` show each version's title line first.
    pub(super) collapse_changelog: bool,
    /// `lastChangelogVersion`: the version What's new last showed, or that first started.
    pub(super) last_changelog_version: Option<String>,
    /// `terminal.showTerminalProgress` (or Claude Code's `terminalProgressBarEnabled`): the full
    /// screen tells the terminal it is busy while the agent works (OSC 9;4); by default only in
    /// terminals known to show it (`shows_progress`).
    pub(super) terminal_progress: bool,
    /// `treeFilterMode`: the entries `/tree` shows when it opens.
    pub(super) tree_filter: Filter,
    /// `resumeChains`: how `/resume` shows chains of sessions, the form last chosen there.
    pub(super) resume_chains: Chains,
    pub(super) markdown_reads: MarkdownReads,
    /// `theme`: the name of the theme everything is shown in; `None`: one that follows the
    /// terminal's background (`Settings::theme_name`).
    pub(super) theme: Option<String>,
    /// `look`: how the full screen shows prompts, reasoning, calls and replies.
    pub(super) look: Design,
    /// `banner`: what the full screen shows as a session starts.
    pub(super) banner: Banner,
    /// `bottom`: how the status row, the prompt and the footer look.
    pub(super) bottom: Bottom,
    /// `animation`: what moves in the status row while the agent works.
    pub(super) animation: Animation,
    /// `effortLevel`, Claude Code's name, else `defaultThinkingLevel`, Scramjet's; named as
    /// requests send levels.
    pub(super) default_thinking_level: Option<String>,
    /// `defaultProvider` and `defaultModel`: the model last chosen in any project, as Scramjet
    /// saves it; a `defaultModel` alone names a model as `--model` does.
    pub(super) default_provider: Option<String>,
    pub(super) default_model: Option<String>,
    /// `model`, Claude Code's name for the model sessions start with: an id, `provider/id` or an
    /// alias (`sonnet`, `opus`, …), found as `--model` finds one; read before `defaultModel`.
    pub(super) claude_model: Option<String>,
    pub(super) startup_model: StartupModel,
    /// The file of the model last chosen in each project, `last-used-models.json` in the state
    /// directory, as Scramjet keeps it apart from the settings; `None`: none is kept.
    recall: Option<PathBuf>,
    /// `tools`: the agent's coding tools, Scramjet's by default.
    pub(super) tools: Vec<String>,
    /// The harness's own tools `tools` turns off.
    pub(super) harness_off: Vec<String>,
    /// `directives`: whether the instructions hold the `# Scramjet` orientation and Scramjet's
    /// directives, as `--no-directives` leaves them out.
    pub(super) directives: bool,
    pub(super) hide_credentials: HideCredentials,
    /// `sandbox`: how the agent's tools are confined; `None`: not at all.
    pub(super) sandbox: Option<SandboxMode>,
    /// `sandbox.network` (`sandboxNetwork`): whether commands in the sandbox reach the network.
    pub(super) sandbox_network: bool,
    /// `sandbox.filesystem.allowWrite` (Codex's `writable_roots`), as written.
    allow_write: Vec<String>,
    /// `sandbox.filesystem.denyRead`, as written.
    deny_read: Vec<String>,
    /// `sandbox.filesystem.allowRead`, as written.
    allow_read: Vec<String>,
    /// `blockReadsOutsideWorkingDirectories` (also under `permissions`).
    reach: Reach,
    /// `sandbox.launcher`: the program started in bubblewrap's place; `None`: `bwrap`.
    pub(super) sandbox_launcher: Option<PathBuf>,
    /// `sandbox.subagents.network`.
    subagent_network: bool,
    /// `sandbox.subagents.blockReadsOutsideWorkingDirectories`; `None`: the main agent's.
    subagent_reach: Option<Reach>,
    /// `sandbox.subagents.filesystem.denyRead`, as written; `None`: the main agent's.
    subagent_deny_read: Option<Vec<String>>,
    /// `sandbox.subagents.filesystem.allowRead`, as written; `None`: the main agent's.
    subagent_allow_read: Option<Vec<String>>,
    /// `sandbox.subagents.mode`.
    subagent_mode: SandboxMode,
    /// `sandbox.subagents.filesystem.allowWrite`, as written.
    subagent_allow_write: Vec<String>,
    pub(super) steering_mode: Delivery,
    pub(super) follow_up_mode: Delivery,
    /// The directories of the installed command sets: `commandSets`' (a relative one is
    /// relative to the settings file's directory), then those in the clones of `packages`.
    pub(super) command_sets: Vec<PathBuf>,
    /// `packages`: the git repositories installed, as Scramjet's `packages` lists them.
    pub(super) packages: Vec<Source>,
    /// `packages`' directories, as Pi takes a local path: each brings its sets and its `skills`
    /// and `themes` directories, as a clone does.
    pub(super) local_packages: Vec<PathBuf>,
    /// `SCRAMJET_PACKAGES`' directories loaded, read as `local_packages` are but not in the
    /// file: those the user's packages and sets of their names, or `disabled_packages`, leave out.
    pub(super) site_packages: Vec<PathBuf>,
    /// `disabledPackages`: the names of the site's packages, or of sets they bring, not loaded.
    pub(super) disabled_packages: Vec<String>,
    /// Where packages are cloned (`packages::clones`); `None`: nowhere.
    clones: Option<PathBuf>,
    /// Whether reading the file clones the packages missing, as a session's start does.
    cloning: bool,
    /// `skills`: skill files and directories besides those found by default, as `commandSets`'.
    pub(super) skills: Vec<PathBuf>,
    /// `themes`: theme files and directories besides those found by default, as `skills`.
    pub(super) themes: Vec<PathBuf>,
    /// `sessionDir`: where sessions are saved and found, as typed: as Scramjet's, a relative one
    /// is from the current directory, which `--session-dir` replaces.
    pub(super) session_dir: Option<String>,
    /// `shellPath`: the shell commands run with, as Scramjet's; `None`: bash.
    pub(super) shell_path: Option<PathBuf>,
    /// `shellCommandPrefix`: lines run before each command, as Scramjet's.
    pub(super) shell_command_prefix: Option<String>,
    /// `defaultShell`: the shell of the user's `!` commands on Windows, as Claude Code's key.
    pub(super) default_shell: Option<UserShell>,
    /// `retry`: how a request that failed transiently is sent again.
    retry: Retries,
    /// `compaction` and `branchSummary.reserveTokens`.
    pub(super) compacting: Compacting,
    /// `--retries`: the number of retries for the run, over the settings' and kept at `/reload`.
    pub(super) retries_given: Option<u32>,
    /// `enabledModels`: the patterns of the models Ctrl+P cycles through (`scope::resolve`);
    /// empty: all.
    pub(super) enabled_models: Vec<String>,
    /// `mcpServers`: the MCP servers, by name.
    pub(super) mcp_servers: Vec<McpServer>,
    /// `disabledMcpServers`: the names of those not started, as Claude Code's (`/mcp disable`).
    pub(super) disabled_mcp_servers: Vec<String>,
    /// `--mcp-config`'s servers, over those of their names, and whether `--strict-mcp-config`
    /// leaves out the others: for the run, kept at `/reload`.
    pub(super) run_mcp: (Vec<McpServer>, bool),
    /// `modelCatalogs`: the URLs of the model catalogs providers come from (`agent::Catalog`).
    pub(super) model_catalogs: Vec<String>,
    /// `hooks`, Claude Code's: commands run before and after the agent's tools.
    pub(super) hooks: std::sync::Arc<scramjet::agent::Hooks>,
    /// Those of `warnings` that are about `hooks`, which `/hooks` lists.
    pub(super) hook_warnings: Vec<String>,
    /// The project the sandbox's rows are for, and their default (`project`).
    project: Option<project::Project>,
    /// What is wrong in the file; those keys keep their defaults.
    pub(super) warnings: Vec<String>,
}

impl Settings {
    pub(super) fn load() -> Self {
        Self::loaded(false)
    }

    #[cfg(test)]
    fn read(path: Option<PathBuf>) -> Self {
        Self::read_with(path, None, false)
    }

    /// The settings as `load` reads them, cloning first the packages not cloned yet, as
    /// Scramjet's start does, unless `SCRAMJET_OFFLINE` is set. Git has the terminal, so this
    /// runs before the full screen takes it, and `/reload` only warns of a missing clone.
    pub(super) fn load_cloning() -> Self {
        Self::loaded(!offline())
    }

    fn loaded(cloning: bool) -> Self {
        let path =
            scramjet::agent::login::config_directory().map(|config| config.join("settings.json"));
        let mut settings = Self::read_with(path, packages::clones(), cloning);
        settings.with_environment_servers();
        let records = scramjet::agent::records_directory().ok();
        settings.recall = records.map(|state| state.join("last-used-models.json"));
        settings
    }

    /// The settings in `path`, with packages cloned under `clones`, those missing cloned
    /// there first when `cloning`.
    fn read_with(path: Option<PathBuf>, clones: Option<PathBuf>, cloning: bool) -> Self {
        let mut settings = Self::defaults(path);
        settings.clones = clones;
        let Some(path) = &settings.path else {
            return settings;
        };
        settings.cloning = cloning;
        match read_object(path) {
            Ok(object) => settings.apply(&object),
            Err(error) => settings
                .warnings
                .push(format!("{error}; using the defaults")),
        }
        settings.cloning = false;
        settings
    }

    /// The MCP servers `--mcp-config` gives for the run in place of those of their names, and
    /// with `--strict-mcp-config` (`run_mcp.1`) of all the others.
    pub(super) fn set_run_mcp(&mut self, run_mcp: (Vec<McpServer>, bool)) {
        if run_mcp.1 {
            self.mcp_servers.clear();
        }
        self.with_servers(&run_mcp.0);
        self.run_mcp = run_mcp;
    }

    /// `SCRAMJET_MCP_CONFIG`'s servers, over the settings' of their names; unlike
    /// `--mcp-config`'s, those `disabledMcpServers` names stay disabled.
    fn with_environment_servers(&mut self) {
        let Some(given) = std::env::var_os("SCRAMJET_MCP_CONFIG") else {
            return;
        };
        let cwd = std::env::current_dir().unwrap_or_default();
        let servers = mcp::environment_servers(&given, &cwd, &mut self.warnings);
        self.add_servers(servers);
    }

    fn add_servers(&mut self, servers: Vec<McpServer>) {
        let given = |name: &String| servers.iter().any(|server| &server.name == name);
        self.mcp_servers.retain(|server| !given(&server.name));
        self.mcp_servers.extend(servers);
    }

    /// Puts `servers` in place of the MCP servers of the same names, enabled.
    pub(super) fn with_servers(&mut self, servers: &[McpServer]) {
        let given = |name: &String| servers.iter().any(|server| &server.name == name);
        self.mcp_servers.retain(|server| !given(&server.name));
        self.disabled_mcp_servers.retain(|name| !given(name));
        self.mcp_servers.extend(servers.iter().cloned());
    }

    /// Sets what the settings decide for the whole process: the agent's shell and its prefix,
    /// the shell of `!` commands, the sandbox's launcher and how images are read.
    pub(super) fn apply_to_process(&self) {
        scramjet::agent::set_shell(self.shell_path.clone(), self.shell_command_prefix.clone());
        scramjet::agent::set_user_shell(self.default_shell);
        scramjet::agent::set_launcher(self.sandbox_launcher.clone());
        scramjet::agent::set_images(self.resize_images, self.block_images);
    }

    /// `/reload`: the file read again; one that cannot be read leaves the settings as they were,
    /// as Scramjet's reload does.
    pub(super) fn reload(&mut self) {
        let Some(path) = &self.path else {
            return;
        };
        match read_object(path) {
            Ok(object) => {
                let (recall, clones) = (self.recall.take(), self.clones.take());
                let (retries_given, project) = (self.retries_given, self.project.take());
                let run_mcp = std::mem::take(&mut self.run_mcp);
                *self = Self::defaults(self.path.take());
                (self.recall, self.clones) = (recall, clones);
                (self.retries_given, self.project) = (retries_given, project);
                self.apply(&object);
                self.apply_project();
                self.with_environment_servers();
                self.set_run_mcp(run_mcp);
            }
            Err(error) => self.warnings = vec![format!("{error}; kept as they were")],
        }
    }

    fn defaults(path: Option<PathBuf>) -> Self {
        Self {
            path,
            hide_thinking_block: false,
            double_escape: DoubleEscape::Tree,
            copy_on_select: cfg!(target_os = "macos"),
            copy_markdown: true,
            claude_code: ClaudeCode::default(),
            spell_check: true,
            resize_images: true,
            block_images: false,
            layout: Layout::default(),
            retain_transcript: false,
            collapse_changelog: false,
            last_changelog_version: None,
            terminal_progress: shows_progress(|name| std::env::var(name).ok()),
            tree_filter: Filter::Default,
            resume_chains: Chains::Flat,
            markdown_reads: MarkdownReads::Rendered,
            theme: None,
            look: Design::RECOMMENDED,
            banner: Banner::RECOMMENDED,
            bottom: Bottom::RECOMMENDED,
            animation: Animation::RECOMMENDED,
            default_thinking_level: None,
            default_provider: None,
            default_model: None,
            claude_model: None,
            startup_model: StartupModel::PerDirectory,
            recall: None,
            tools: DEFAULT_TOOLS.map(str::to_owned).to_vec(),
            harness_off: Vec::new(),
            directives: true,
            hide_credentials: HideCredentials::Never,
            sandbox: None,
            sandbox_network: true,
            allow_write: Vec::new(),
            deny_read: Vec::new(),
            allow_read: Vec::new(),
            reach: Reach::Everything,
            sandbox_launcher: None,
            subagent_network: false,
            subagent_reach: None,
            subagent_deny_read: None,
            subagent_allow_read: None,
            subagent_mode: SandboxMode::ReadOnly,
            subagent_allow_write: Vec::new(),
            steering_mode: Delivery::All,
            follow_up_mode: Delivery::OneAtATime,
            command_sets: Vec::new(),
            packages: Vec::new(),
            local_packages: Vec::new(),
            site_packages: Vec::new(),
            disabled_packages: Vec::new(),
            clones: None,
            cloning: false,
            skills: Vec::new(),
            themes: Vec::new(),
            session_dir: None,
            shell_path: None,
            default_shell: None,
            shell_command_prefix: None,
            retry: Retries::default(),
            compacting: Compacting::default(),
            retries_given: None,
            enabled_models: Vec::new(),
            mcp_servers: Vec::new(),
            disabled_mcp_servers: Vec::new(),
            run_mcp: (Vec::new(), false),
            model_catalogs: Vec::new(),
            hooks: Default::default(),
            hook_warnings: Vec::new(),
            project: None,
            warnings: Vec::new(),
        }
    }

    fn apply(&mut self, object: &Map<String, Value>) {
        let path = shown(self.path.as_deref().unwrap_or(Path::new("")));
        self.warnings.extend(mistyped_keys(object, &path));
        // Claude Code's key; Scramjet's, a switch that `/settings` writes, wins over it.
        match object.get("terminalProgressBarEnabled") {
            None => {}
            Some(Value::Bool(on)) => self.terminal_progress = *on,
            Some(_) => (self.warnings).push(format!(
                "{path}: terminalProgressBarEnabled must be true or false; ignored"
            )),
        }
        for switch in &SWITCHES {
            match setting(object, switch.key) {
                None => {}
                Some(Value::Bool(on)) => *(switch.field)(self) = *on,
                Some(_) => (self.warnings).push(format!(
                    "{path}: {} must be true or false; ignored",
                    switch.key
                )),
            }
        }
        for choice in &CHOICES {
            let given = setting(object, choice.key);
            let Some(given) = given else { continue };
            match (choice.names.iter()).position(|(name, _)| given.as_str() == Some(name)) {
                Some(at) => (choice.set)(self, at),
                None => (self.warnings).push(format!(
                    "{path}: {} must be {}; ignored",
                    choice.key,
                    choice.expected()
                )),
            }
        }
        let mut wrong = |key: &str, expected: &str| {
            self.warnings
                .push(format!("{path}: {key} must be {expected}; ignored"))
        };
        // Scramjet's other `terminal` keys are for images, which are not shown here.
        for parent in ["claudeCode", "images", "terminal"] {
            if object.get(parent).is_some_and(|value| !value.is_object()) {
                wrong(parent, "an object");
            }
        }
        match object.get("lastChangelogVersion") {
            None => {}
            Some(Value::String(version)) => self.last_changelog_version = Some(version.clone()),
            Some(_) => wrong("lastChangelogVersion", "a version"),
        }
        // As Scramjet's, a number outside its range is taken as its nearest end.
        for (row, key, low, high, _) in LAYOUT_KEYS {
            match object.get(key).map(Value::as_f64) {
                None => {}
                Some(Some(number)) if number.is_finite() => {
                    *self.layout.slot(row) = number.floor().clamp(low as f64, high as f64) as usize
                }
                Some(_) => wrong(key, &format!("a number from {low} to {high}")),
            }
        }
        match object
            .get("branchSummary")
            .map(|value| value.get("skipPrompt"))
        {
            None | Some(None) => {}
            // Read for earlier versions' files: `/tree` no longer asks.
            Some(Some(Value::Bool(_))) => {}
            Some(Some(_)) => wrong("branchSummary.skipPrompt", "true or false"),
        }
        match object
            .get("branchSummary")
            .map(|value| value.get("reserveTokens"))
        {
            None | Some(None) => {}
            Some(Some(value)) => match value.as_u64() {
                Some(reserve) => self.compacting.branch_reserve = reserve,
                None => wrong("branchSummary.reserveTokens", TOKENS),
            },
        }
        match object.get("compaction") {
            None => {}
            Some(Value::Object(compaction)) => {
                for key in ["reserveTokens", "keepRecentTokens"] {
                    let Some(value) = compaction.get(key) else {
                        continue;
                    };
                    match (value.as_u64(), key) {
                        (Some(reserve), "reserveTokens") => self.compacting.reserve = reserve,
                        (Some(keep), _) => self.compacting.keep_recent = keep,
                        (None, _) => wrong(&format!("compaction.{key}"), TOKENS),
                    }
                }
            }
            Some(_) => wrong("compaction", "an object"),
        }
        match object.get("treeFilterMode").map(|value| value.as_str()) {
            None => {}
            Some(Some(name))
                if let Some(&filter) = Filter::CYCLE.iter().find(|f| f.setting() == name) =>
            {
                self.tree_filter = filter
            }
            Some(_) => wrong(
                "treeFilterMode",
                &Filter::CYCLE
                    .map(|f| format!("\"{}\"", f.setting()))
                    .join(", "),
            ),
        }
        match object.get("resumeChains").map(|value| value.as_str()) {
            None => {}
            Some(Some(name))
                if let Some(&chains) = Chains::CYCLE.iter().find(|c| c.setting() == name) =>
            {
                self.resume_chains = chains
            }
            Some(_) => wrong(
                "resumeChains",
                &Chains::CYCLE
                    .map(|c| format!("\"{}\"", c.setting()))
                    .join(", "),
            ),
        }
        match object.get("theme") {
            None => {}
            Some(Value::String(name)) if !name.trim().is_empty() => self.theme = Some(name.clone()),
            Some(_) => wrong("theme", "a theme's name"),
        }
        match object.get("look").map(|value| value.as_str()) {
            None => {}
            Some(Some(name)) if let Some(design) = Design::named(name) => self.look = design,
            Some(_) => wrong(
                "look",
                &Design::ALL.map(|d| format!("\"{}\"", d.name())).join(", "),
            ),
        }
        match object.get("banner").map(|value| value.as_str()) {
            None => {}
            Some(Some(name)) if let Some(banner) = Banner::named(name) => self.banner = banner,
            Some(_) => wrong(
                "banner",
                &Banner::ALL.map(|b| format!("\"{}\"", b.name())).join(", "),
            ),
        }
        match object.get("bottom").map(|value| value.as_str()) {
            None => {}
            Some(Some(name)) if let Some(bottom) = Bottom::named(name) => self.bottom = bottom,
            Some(_) => wrong(
                "bottom",
                &Bottom::ALL.map(|b| format!("\"{}\"", b.name())).join(", "),
            ),
        }
        match object.get("animation").map(|value| value.as_str()) {
            None => {}
            Some(Some(name)) if let Some(animation) = Animation::named(name) => {
                self.animation = animation
            }
            Some(_) => wrong(
                "animation",
                &Animation::ALL
                    .map(|a| format!("\"{}\"", a.name()))
                    .join(", "),
            ),
        }
        let effort = match object.contains_key("effortLevel") {
            true => "effortLevel",
            false => "defaultThinkingLevel",
        };
        match object.get(effort).map(|value| value.as_str()) {
            None => {}
            Some(Some("off")) => self.default_thinking_level = Some("none".to_owned()),
            Some(Some(level)) if LEVELS.contains(&level) => {
                self.default_thinking_level = Some(level.to_owned())
            }
            Some(_) => wrong(effort, &LEVELS.map(|l| format!("\"{l}\"")).join(", ")),
        }
        // Claude Code turns thinking off with `false` whatever its effort says.
        match object.get("alwaysThinkingEnabled") {
            None | Some(Value::Bool(true)) => {}
            Some(Value::Bool(false)) => self.default_thinking_level = Some("none".to_owned()),
            Some(_) => wrong("alwaysThinkingEnabled", "true or false"),
        }
        match object.get("defaultProvider") {
            None => {}
            Some(Value::String(provider)) if !provider.trim().is_empty() => {
                self.default_provider = Some(provider.clone())
            }
            Some(_) => wrong("defaultProvider", "a provider's name"),
        }
        match object.get("defaultModel") {
            None => {}
            Some(Value::String(model)) if !model.trim().is_empty() => {
                self.default_model = Some(model.clone())
            }
            Some(_) => wrong("defaultModel", "a model's id"),
        }
        match object.get("model") {
            None => {}
            Some(Value::String(model)) if !model.trim().is_empty() => {
                self.claude_model = Some(model.trim().to_owned())
            }
            Some(_) => wrong("model", "a model's id or alias"),
        }
        match object.get("tools") {
            None => {}
            Some(Value::Array(names)) => self.read_tools(&path, names),
            Some(Value::Object(switched)) => self.switch_tools(&path, switched),
            Some(_) => wrong(
                "tools",
                "a list of tool names, or an object of tool names to true or false",
            ),
        }
        match command_sets(object) {
            Ok(entries) => {
                self.command_sets = (entries.iter()).map(|entry| self.resolve(entry)).collect()
            }
            Err(()) => self.warnings.push(format!(
                "{path}: commandSets must be a list of directories; ignored"
            )),
        }
        match paths(object, "packages") {
            Ok(entries) => {
                for entry in entries {
                    match Source::parse(&entry) {
                        Some(Ok(source)) => self.packages.push(source),
                        Some(Err(why)) => {
                            (self.warnings).push(format!("{path}: packages: {why}; ignored"))
                        }
                        None => self.local_packages.push(self.resolve(&entry)),
                    }
                }
            }
            Err(()) => self.warnings.push(format!(
                "{path}: packages must be a list of git repositories and directories; ignored"
            )),
        }
        match paths(object, "skills") {
            Ok(entries) => {
                self.skills = (entries.iter()).map(|entry| self.resolve(entry)).collect()
            }
            Err(()) => self.warnings.push(format!(
                "{path}: skills must be a list of files and directories; ignored"
            )),
        }
        match paths(object, "themes") {
            Ok(entries) => {
                self.themes = (entries.iter()).map(|entry| self.resolve(entry)).collect()
            }
            Err(()) => self.warnings.push(format!(
                "{path}: themes must be a list of files and directories; ignored"
            )),
        }
        match paths(object, "disabledPackages") {
            Ok(names) => self.disabled_packages = names,
            Err(()) => self.warnings.push(format!(
                "{path}: disabledPackages must be a list of package names; ignored"
            )),
        }
        self.add_packages();
        match object.get("sessionDir") {
            None => {}
            Some(Value::String(directory)) if !directory.trim().is_empty() => {
                self.session_dir = Some(directory.clone())
            }
            Some(_) => {
                (self.warnings).push(format!("{path}: sessionDir must be a directory; ignored"))
            }
        }
        match object.get("shellPath") {
            None => {}
            Some(Value::String(shell)) if !shell.trim().is_empty() => {
                self.shell_path = Some(self.resolve(shell))
            }
            Some(_) => {
                (self.warnings).push(format!("{path}: shellPath must be a program; ignored"))
            }
        }
        match object.get("defaultShell") {
            None => {}
            Some(Value::String(name)) if let Some(shell) = UserShell::named(name) => {
                self.default_shell = Some(shell)
            }
            Some(_) => (self.warnings).push(format!(
                r#"{path}: defaultShell must be "bash", "powershell" or "cmd"; ignored"#
            )),
        }
        match object.get("shellCommandPrefix") {
            None => {}
            Some(Value::String(prefix)) => self.shell_command_prefix = Some(prefix.clone()),
            Some(_) => {
                (self.warnings).push(format!("{path}: shellCommandPrefix must be text; ignored"))
            }
        }
        match object.get("retry") {
            None => {}
            Some(Value::Object(retry)) => self.apply_retry(&path, retry),
            Some(_) => (self.warnings).push(format!("{path}: retry must be an object; ignored")),
        }
        match paths(object, "enabledModels") {
            Ok(patterns) => self.enabled_models = patterns,
            Err(()) => self.warnings.push(format!(
                "{path}: enabledModels must be a list of model patterns; ignored"
            )),
        }
        if let Some(given) = object.get("mcpServers") {
            let servers = mcp::servers(given, &path, &mut self.warnings);
            self.mcp_servers.extend(servers);
        }
        match paths(object, "disabledMcpServers") {
            Ok(names) => self.disabled_mcp_servers = names,
            Err(()) => self.warnings.push(format!(
                "{path}: disabledMcpServers must be a list of server names; ignored"
            )),
        }
        match paths(object, "modelCatalogs") {
            Ok(urls) => self.model_catalogs = urls,
            Err(()) => self.warnings.push(format!(
                "{path}: modelCatalogs must be a list of URLs; ignored"
            )),
        }
        if let Some(hooks) = object.get("hooks") {
            let before = self.warnings.len();
            let read = scramjet::agent::Hooks::read(hooks, &path, &mut self.warnings);
            (self.hook_warnings).extend(self.warnings[before..].iter().cloned());
            std::sync::Arc::make_mut(&mut self.hooks).extend(read);
        }
        self.apply_sandbox(&path, object);
    }

    /// `sandbox`, an object of Claude Code's shape with Codex's modes, or as before a mode's name
    /// with `sandboxNetwork` beside it.
    fn apply_sandbox(&mut self, path: &str, object: &Map<String, Value>) {
        const MODES: &str = r#""read-only", "workspace-write" or "danger-full-access""#;
        let mut wrong = Vec::new();
        // Claude Code's key is under `permissions`, which Scramjet has no other use for.
        let permissions = object.get("permissions").and_then(Value::as_object);
        let places = [
            ("blockReadsOutsideWorkingDirectories", Some(object)),
            (
                "permissions.blockReadsOutsideWorkingDirectories",
                permissions,
            ),
        ];
        for (key, holder) in places {
            match holder.and_then(|holder| holder.get(BLOCK_READS)) {
                None => {}
                Some(value) => match reach(value) {
                    Some(reach) => self.reach = reach,
                    None => wrong.push((key, REACHES)),
                },
            }
        }
        match object.get("sandboxNetwork") {
            None => {}
            Some(Value::Bool(network)) => self.sandbox_network = *network,
            Some(_) => wrong.push(("sandboxNetwork", "true or false")),
        }
        match object.get("directives") {
            None => {}
            Some(Value::Bool(directives)) => self.directives = *directives,
            Some(_) => wrong.push(("directives", "true or false")),
        }
        let sandbox = match object.get("sandbox") {
            None => None,
            Some(Value::String(name)) => Some(json!({"mode": name})),
            Some(Value::Object(sandbox)) => Some(Value::Object(sandbox.clone())),
            Some(_) => {
                wrong.push(("sandbox", "an object or a mode's name"));
                None
            }
        };
        if let Some(sandbox) = &sandbox {
            match sandbox.get("mode").map(|value| value.as_str()) {
                None => {}
                Some(Some(name)) if let Some(mode) = SandboxMode::parse(name) => {
                    self.sandbox = mode
                }
                Some(_) if object["sandbox"].is_string() => wrong.push(("sandbox", MODES)),
                Some(_) => wrong.push(("sandbox.mode", MODES)),
            }
            match sandbox.get("network") {
                None => {}
                Some(Value::Bool(network)) => self.sandbox_network = *network,
                Some(_) => wrong.push(("sandbox.network", "true or false")),
            }
            match sandbox.get("launcher") {
                None => {}
                // A name alone is found on `PATH`, as `bwrap` is.
                Some(Value::String(launcher))
                    if !launcher.trim().is_empty() && !launcher.contains(['/', '\\']) =>
                {
                    self.sandbox_launcher = Some(PathBuf::from(launcher.trim()))
                }
                Some(Value::String(launcher)) if !launcher.trim().is_empty() => {
                    self.sandbox_launcher = Some(self.resolve(launcher))
                }
                Some(_) => wrong.push(("sandbox.launcher", "a program")),
            }
            match sandbox.get("filesystem") {
                None => {}
                Some(Value::Object(filesystem)) => {
                    // Codex's name for the directories writable in every project.
                    for key in ["allowWrite", "writable_roots", "denyRead", "allowRead"] {
                        let list = match key {
                            "denyRead" => &mut self.deny_read,
                            "allowRead" => &mut self.allow_read,
                            _ => &mut self.allow_write,
                        };
                        match paths(filesystem, key) {
                            Ok(entries) => list.extend(entries),
                            Err(()) => self.warnings.push(format!(
                                "{path}: sandbox.filesystem.{key} must be a list of paths; ignored"
                            )),
                        }
                    }
                }
                Some(_) => wrong.push(("sandbox.filesystem", "an object")),
            }
            match sandbox.get("subagents") {
                None => {}
                Some(Value::Object(subagents)) => self.apply_subagents(path, subagents),
                Some(_) => wrong.push(("sandbox.subagents", "an object")),
            }
        }
        for (key, expected) in wrong {
            (self.warnings).push(format!("{path}: {key} must be {expected}; ignored"));
        }
    }

    /// `sandbox.subagents`: their network, off unless it says, their mode and `allowWrite`,
    /// read-only unless they say, and the `denyRead` and `allowRead` that replace, each given,
    /// the main agent's for them.
    fn apply_subagents(&mut self, path: &str, subagents: &Map<String, Value>) {
        let mut wrong = |key: &str, why: &str| {
            (self.warnings).push(format!("{path}: sandbox.subagents.{key} {why}; ignored"))
        };
        match subagents.get("network") {
            None => {}
            Some(Value::Bool(network)) => self.subagent_network = *network,
            Some(_) => wrong("network", "must be true or false"),
        }
        match subagents.get(BLOCK_READS) {
            None => {}
            Some(value) => match reach(value) {
                Some(reach) => self.subagent_reach = Some(reach),
                None => wrong(BLOCK_READS, &format!("must be {REACHES}")),
            },
        }
        match subagents.get("mode").map(Value::as_str) {
            None => {}
            Some(Some(name)) => match SandboxMode::parse(name) {
                Some(Some(mode)) => self.subagent_mode = mode,
                Some(None) => wrong("mode", "is not taken: subagents always run in a sandbox"),
                None => wrong("mode", r#"must be "read-only" or "workspace-write""#),
            },
            Some(None) => wrong("mode", r#"must be "read-only" or "workspace-write""#),
        }
        let filesystem = match subagents.get("filesystem") {
            None => return,
            Some(Value::Object(filesystem)) => filesystem,
            Some(_) => return wrong("filesystem", "must be an object"),
        };
        for key in ["denyRead", "allowRead"] {
            if !filesystem.contains_key(key) {
                continue;
            }
            match paths(filesystem, key) {
                Ok(entries) => match key {
                    "denyRead" => &mut self.subagent_deny_read,
                    _ => &mut self.subagent_allow_read,
                }
                .get_or_insert_default()
                .extend(entries),
                Err(()) => wrong(&format!("filesystem.{key}"), "must be a list of paths"),
            }
        }
        for key in ["allowWrite", "writable_roots"] {
            if !filesystem.contains_key(key) {
                continue;
            }
            match paths(filesystem, key) {
                Ok(entries) => self.subagent_allow_write.extend(entries),
                Err(()) => wrong(&format!("filesystem.{key}"), "must be a list of paths"),
            }
        }
    }

    /// `sandbox.filesystem.allowWrite`'s directories, with `~` and relative paths resolved as
    /// the other paths of this file are.
    pub(super) fn allow_write(&self) -> Vec<PathBuf> {
        (self.allow_write.iter())
            .map(|entry| self.resolve(entry))
            .collect()
    }

    /// `sandbox.filesystem.denyRead`'s paths and `allowRead`'s, resolved as `allow_write`'s are.
    pub(super) fn reads(&self) -> scramjet::agent::Reads {
        let resolved = |list: &[String]| list.iter().map(|entry| self.resolve(entry)).collect();
        scramjet::agent::Reads {
            deny: resolved(&self.deny_read),
            allow: resolved(&self.allow_read),
            reach: self.reach,
        }
    }

    /// How subagents' tools are confined: `sandbox.subagents`, its `denyRead` and `allowRead`
    /// each the main agent's unless it gives its own.
    pub(super) fn subagents(&self) -> scramjet::agent::Subagents {
        let resolved = |own: &Option<Vec<String>>, main: &[String]| {
            let list = own.as_deref().unwrap_or(main);
            list.iter().map(|entry| self.resolve(entry)).collect()
        };
        scramjet::agent::Subagents {
            network: self.subagent_network,
            reads: scramjet::agent::Reads {
                deny: resolved(&self.subagent_deny_read, &self.deny_read),
                allow: resolved(&self.subagent_allow_read, &self.allow_read),
                reach: self.subagent_reach.unwrap_or(self.reach),
            },
            mode: self.subagent_mode,
            writable: (self.subagent_allow_write.iter())
                .map(|entry| self.resolve(entry))
                .collect(),
        }
    }

    /// Scramjet's `retry` keys, each wrong one named and left at its default.
    fn apply_retry(&mut self, path: &str, retry: &Map<String, Value>) {
        const MAX_MS: u64 = 2_147_483_647;
        let mut wrong = Vec::new();
        let mut number = |object: &Map<String, Value>, key: &str, max: u64| {
            let value = object.get(key.rsplit('.').next().unwrap_or(key))?;
            let number = value.as_u64().filter(|n| *n <= max);
            if number.is_none() {
                wrong.push((key.to_owned(), format!("a whole number from 0 to {max}")));
            }
            number
        };
        if let Some(retries) = number(retry, "maxRetries", u64::from(u32::MAX)) {
            self.retry.attempts = retries as u32;
        }
        if let Some(ms) = number(retry, "baseDelayMs", MAX_MS) {
            self.retry.delay = Duration::from_millis(ms);
        }
        let provider = retry.get("provider");
        // Scramjet's older `retry.maxDelayMs`, which it moves to `provider.maxRetryDelayMs`.
        let max_wait = match provider.and_then(Value::as_object) {
            Some(provider) if provider.contains_key("maxRetryDelayMs") => {
                number(provider, "provider.maxRetryDelayMs", MAX_MS)
            }
            _ => number(retry, "maxDelayMs", MAX_MS),
        };
        if let Some(ms) = max_wait {
            self.retry.max_wait = (ms > 0).then(|| Duration::from_millis(ms));
        }
        if provider.is_some_and(|provider| !provider.is_object()) {
            wrong.push(("provider".to_owned(), "an object".to_owned()));
        }
        match retry.get("enabled") {
            None | Some(Value::Bool(true)) => {}
            Some(Value::Bool(false)) => {
                self.retry.attempts = 0;
                self.retry.shared = false;
            }
            Some(_) => wrong.push(("enabled".to_owned(), "true or false".to_owned())),
        }
        for (key, expected) in wrong {
            (self.warnings).push(format!("{path}: retry.{key} must be {expected}; ignored"));
        }
    }

    /// How the run's requests are retried: the settings' `retry`, with `--retries` over it.
    pub(super) fn retries(&self) -> Retries {
        match self.retries_given {
            Some(attempts) => Retries {
                attempts,
                ..self.retry
            },
            None => self.retry,
        }
    }

    /// A path in the settings, as Pi resolves one: `~` is the home directory, and a relative one
    /// is relative to the settings file's directory.
    fn resolve(&self, entry: &str) -> PathBuf {
        let entry = entry.trim();
        if let Some((rest, home)) = scramjet::os::after_tilde(entry).zip(std::env::home_dir()) {
            return scramjet::os::join(&home, rest);
        }
        let directory = self.path.as_deref().and_then(Path::parent);
        scramjet::os::join(directory.unwrap_or(Path::new("/")), entry)
    }

    pub(super) fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The user's words for spelling, beside the settings file.
    pub(super) fn words(&self) -> Option<PathBuf> {
        Some(self.path.as_ref()?.with_file_name(super::spelling::WORDS))
    }

    /// The `models.json` files providers come from: the one beside the settings file, then each
    /// installed command set's.
    pub(super) fn models_files(&self) -> Vec<PathBuf> {
        let own = self.path.as_deref().and_then(Path::parent);
        let own = own.map(|directory| directory.join("models.json"));
        let sets = self.command_sets.iter().map(|set| set.join("models.json"));
        own.into_iter().chain(sets).collect()
    }

    /// Where the providers come from: `models_files`, then `modelCatalogs`.
    pub(super) fn sources(&self) -> scramjet::agent::Sources {
        scramjet::agent::Sources {
            files: self.models_files(),
            catalogs: self.model_catalogs.clone(),
        }
    }

    /// Adds `url` to `modelCatalogs`, unless listed already; returns whether it was added.
    pub(super) fn add_catalog(&mut self, url: &str) -> Result<bool, String> {
        self.change_catalogs(|urls| {
            let listed = urls.iter().any(|listed| listed == url);
            if !listed {
                urls.push(url.to_owned());
            }
            !listed
        })
    }

    /// Removes `url` from `modelCatalogs`; returns whether it was listed.
    pub(super) fn remove_catalog(&mut self, url: &str) -> Result<bool, String> {
        self.change_catalogs(|urls| {
            let before = urls.len();
            urls.retain(|listed| listed != url);
            urls.len() != before
        })
    }

    /// Makes `change` to the file's `modelCatalogs`, saved when it says it changed them; none
    /// left leaves the key out.
    fn change_catalogs(
        &mut self,
        change: impl FnOnce(&mut Vec<String>) -> bool,
    ) -> Result<bool, String> {
        let path = (self.path.clone()).ok_or("neither XDG_CONFIG_HOME nor HOME is set")?;
        let mut object = read_object(&path)?;
        let mut urls = paths(&object, "modelCatalogs")
            .map_err(|()| format!("{}: modelCatalogs must be a list of URLs", shown(&path)))?;
        if !change(&mut urls) {
            return Ok(false);
        }
        match urls.is_empty() {
            true => drop(object.remove("modelCatalogs")),
            false => drop(object.insert("modelCatalogs".into(), json!(urls))),
        }
        write_object(&path, object)?;
        self.model_catalogs = urls;
        Ok(true)
    }

    /// The settings file, shortened for display.
    pub(super) fn shown_path(&self) -> Option<String> {
        self.path.as_deref().map(shown)
    }

    /// The tools `names` lists that there are, on, and the others off; the harness's own stay
    /// on when it names none of them, as before they could be turned off. A list limits only the
    /// built-in tools, as Claude Code's `--tools`: the MCP tools stay on.
    fn read_tools(&mut self, path: &str, names: &[Value]) {
        let mut tools: Vec<String> = Vec::new();
        for name in names {
            match name.as_str() {
                Some(tool) if CODING_TOOLS.contains(&tool) || HARNESS_TOOLS.contains(&tool) => {
                    if !tools.iter().any(|known| known == tool) {
                        tools.push(tool.to_owned());
                    }
                }
                _ => self
                    .warnings
                    .push(format!("{path}: tools: {name} is not a tool; ignored")),
            }
        }
        let harness = |tool: &String| HARNESS_TOOLS.contains(&tool.as_str());
        self.harness_off = match tools.iter().any(harness) {
            true => (HARNESS_TOOLS.iter())
                .filter(|tool| ![MCP_SEARCH, MCP_CALL].contains(*tool))
                .filter(|tool| !tools.iter().any(|on| on == *tool))
                .map(|tool| tool.to_string())
                .collect(),
            false => Vec::new(),
        };
        tools.retain(|tool| !harness(tool));
        self.tools = tools;
    }

    /// Codex's `[tools]` table: each tool `switched` names on or off, the others as by default.
    fn switch_tools(&mut self, path: &str, switched: &Map<String, Value>) {
        let mut tools: Vec<String> = DEFAULT_TOOLS.map(str::to_owned).to_vec();
        let mut off: Vec<String> = Vec::new();
        for (tool, on) in switched {
            let (list, harness) = match tool.as_str() {
                tool if CODING_TOOLS.contains(&tool) => (&mut tools, false),
                tool if HARNESS_TOOLS.contains(&tool) => (&mut off, true),
                _ => {
                    self.warnings
                        .push(format!("{path}: tools: {tool:?} is not a tool; ignored"));
                    continue;
                }
            };
            let Value::Bool(on) = on else {
                self.warnings.push(format!(
                    "{path}: tools: {tool} must be true or false; ignored"
                ));
                continue;
            };
            list.retain(|known| known != tool);
            if *on != harness {
                list.push(tool.clone());
            }
        }
        tools.sort_by_key(|tool| CODING_TOOLS.iter().position(|known| known == tool));
        off.sort_by_key(|tool| HARNESS_TOOLS.iter().position(|known| known == tool));
        (self.tools, self.harness_off) = (tools, off);
    }

    /// Ctrl+T's choice, saved when it changed.
    pub(super) fn set_hide_thinking_block(&mut self, hide: bool) -> io::Result<()> {
        if self.hide_thinking_block == hide {
            return Ok(());
        }
        self.hide_thinking_block = hide;
        self.save("hideThinkingBlock", json!(hide))
    }

    /// The version What's new showed last, saved when it changed.
    pub(super) fn set_last_changelog_version(&mut self, version: &str) -> io::Result<()> {
        if self.last_changelog_version.as_deref() == Some(version) {
            return Ok(());
        }
        self.last_changelog_version = Some(version.to_owned());
        self.save("lastChangelogVersion", json!(version))
    }

    /// The form `/resume` showed chains in last, saved when it changed.
    pub(super) fn set_resume_chains(&mut self, chains: Chains) -> io::Result<()> {
        if self.resume_chains == chains {
            return Ok(());
        }
        self.resume_chains = chains;
        self.save("resumeChains", json!(chains.setting()))
    }

    /// The name of the theme shown: the setting's, else the one that follows the terminal's
    /// background as it answered or the environment says.
    pub(super) fn theme_name(&self) -> &str {
        (self.theme.as_deref()).unwrap_or_else(|| theme::following(background::terminal()))
    }

    /// The theme in `/settings`, saved when it changed.
    pub(super) fn set_theme(&mut self, name: &str) -> io::Result<()> {
        if self.theme.as_deref() == Some(name) {
            return Ok(());
        }
        self.theme = Some(name.to_owned());
        self.save("theme", json!(name))
    }

    /// A reasoning effort chosen with Shift+Tab, saved when it changed.
    pub(super) fn set_default_thinking_level(&mut self, level: &str) -> io::Result<()> {
        if self.default_thinking_level.as_deref() == Some(level) {
            return Ok(());
        }
        self.default_thinking_level = Some(level.to_owned());
        self.update(|object| {
            object.remove("defaultThinkingLevel");
            if object.get("alwaysThinkingEnabled") == Some(&Value::Bool(false)) {
                object.remove("alwaysThinkingEnabled");
            }
            object.insert("effortLevel".into(), json!(scramjet_level(level)));
        })
    }

    /// The models chosen before that a launch in the project `root` may start a new session
    /// with, as Scramjet's, by reference (`provider/id`): the one last chosen there (with
    /// `startupModel` `per-directory`), and Claude Code's `model` (as `claude_pattern` reads it),
    /// else `defaultProvider` and `defaultModel`.
    pub(super) fn remembered_models(&self, root: &Path) -> (Option<String>, Option<String>) {
        let here = match (self.startup_model, &self.recall) {
            (StartupModel::PerDirectory, Some(recall)) => (recalled(recall))
                .remove(&*root.to_string_lossy())
                .and_then(|model| model.as_str().map(str::to_owned)),
            _ => None,
        };
        let anywhere = match &self.claude_model {
            Some(model) => claude_pattern(model),
            None => (self.default_model.as_ref()).map(|model| match &self.default_provider {
                Some(provider) => format!("{provider}/{model}"),
                None => model.clone(),
            }),
        };
        (here, anywhere)
    }

    /// The key the model chosen anywhere was read from: Claude Code's `model`, which names one
    /// as `--model` does, else `defaultModel`.
    pub(super) fn default_model_key(&self) -> &'static str {
        match self.claude_model {
            Some(_) => "model",
            None => "defaultModel",
        }
    }

    /// The model `id` of `provider` (`None` for a model no provider offers), chosen during a
    /// session in the project `root`, remembered as Scramjet remembers one: as `defaultProvider`
    /// and `defaultModel` (as Claude Code's `model`, `provider/id`, when the file has that), and as
    /// the one last chosen there. Saves what changed.
    pub(super) fn remember_model(
        &mut self,
        root: &Path,
        provider: Option<&str>,
        id: &str,
    ) -> io::Result<()> {
        let reference = provider.map_or_else(|| id.to_owned(), |p| format!("{p}/{id}"));
        let recalled = self.recall_model(root, &reference);
        if self.claude_model.is_some() {
            // As Claude Code's /model saves it, so that it and `defaultModel` never disagree.
            let saved = match self.claude_model.as_deref() == Some(&*reference) {
                true => Ok(()),
                false => {
                    self.claude_model = Some(reference.clone());
                    self.update(|object| {
                        object.insert("model".into(), json!(reference));
                        object.remove("defaultProvider");
                        object.remove("defaultModel");
                    })
                }
            };
            return recalled.and(saved);
        }
        let same = self.default_provider.as_deref() == provider
            && self.default_model.as_deref() == Some(id);
        let saved = match same {
            true => Ok(()),
            false => {
                self.default_provider = provider.map(str::to_owned);
                self.default_model = Some(id.to_owned());
                self.update(|object| {
                    match provider {
                        Some(provider) => object.insert("defaultProvider".into(), json!(provider)),
                        None => object.remove("defaultProvider"),
                    };
                    object.insert("defaultModel".into(), json!(id));
                })
            }
        };
        recalled.and(saved)
    }

    fn recall_model(&self, root: &Path, model: &str) -> io::Result<()> {
        let Some(path) = &self.recall else {
            return Ok(());
        };
        let key = root.to_string_lossy();
        if recalled(path).get(&*key).and_then(Value::as_str) == Some(model) {
            return Ok(());
        }
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
        // Another session's choice between the read and the rename would be lost without it.
        let lock = File::create(path.with_extension("lock"))?;
        lock.lock()?;
        let mut models = recalled(path);
        models.insert(key.into_owned(), json!(model));
        let text = serde_json::to_string_pretty(&models).map_err(io::Error::other)?;
        write_replacing(path, &(text + "\n"))
    }

    /// `/scoped-models`' choice: the models Ctrl+P cycles through, in order; none: all of them,
    /// which leaves `enabledModels` out, as Scramjet saves it.
    pub(super) fn set_enabled_models(&mut self, models: Vec<String>) -> io::Result<()> {
        self.enabled_models = models.clone();
        self.update(|object| match models.is_empty() {
            true => drop(object.remove("enabledModels")),
            false => drop(object.insert("enabledModels".into(), json!(models))),
        })
    }

    /// `/mcp enable` and `disable`: disables the MCP servers `names`, or enables them, leaving
    /// the file's other names as they are: those of servers `--mcp-config` or an ACP client
    /// gives in their place are not in memory. None left drops `disabledMcpServers`.
    pub(super) fn set_mcp_servers_disabled(
        &mut self,
        names: &[String],
        disabled: bool,
    ) -> io::Result<()> {
        let named = |name: &str| names.iter().any(|given| given == name);
        self.disabled_mcp_servers.retain(|name| !named(name));
        if disabled {
            self.disabled_mcp_servers.extend(names.iter().cloned());
        }
        self.update(|object| {
            let mut listed = match object.remove("disabledMcpServers") {
                Some(Value::Array(listed)) => listed,
                _ => Vec::new(),
            };
            listed.retain(|name| name.as_str().is_none_or(|name| !named(name)));
            if disabled {
                listed.extend(names.iter().map(|name| json!(name)));
            }
            if !listed.is_empty() {
                object.insert("disabledMcpServers".into(), Value::Array(listed));
            }
        })
    }

    /// The reach `blockReadsOutsideWorkingDirectories` gives, or `/sandbox` set since.
    pub(super) fn reach(&self) -> Reach {
        self.reach
    }

    /// Sets the main agent's reach for the session, unsaved (`save_sandbox_defaults`).
    pub(super) fn set_reach(&mut self, reach: Reach) {
        self.reach = reach;
    }

    /// Subagents' mode, network and reach (`None`: the main agent's), as `/sandbox` shows them.
    pub(super) fn subagent_policy(&self) -> (SandboxMode, bool, Option<Reach>) {
        (
            self.subagent_mode,
            self.subagent_network,
            self.subagent_reach,
        )
    }

    /// Sets subagents' mode, network and reach for the session, unsaved.
    pub(super) fn set_subagent_policy(
        &mut self,
        mode: SandboxMode,
        network: bool,
        reach: Option<Reach>,
    ) {
        (
            self.subagent_mode,
            self.subagent_network,
            self.subagent_reach,
        ) = (mode, network, reach);
    }

    /// The paths of `list`, the main agent's or `subagents`', resolved; `None`: subagents take
    /// the main agent's.
    pub(super) fn listed(&self, subagents: bool, list: PathList) -> Option<Vec<PathBuf>> {
        let entries = self.entries(subagents, list)?;
        Some(entries.iter().map(|entry| self.resolve(entry)).collect())
    }

    fn entries(&self, subagents: bool, list: PathList) -> Option<&Vec<String>> {
        match (subagents, list) {
            (false, PathList::Writable) => Some(&self.allow_write),
            (false, PathList::Hidden) => Some(&self.deny_read),
            (false, PathList::Readable) => Some(&self.allow_read),
            (true, PathList::Writable) => Some(&self.subagent_allow_write),
            (true, PathList::Hidden) => self.subagent_deny_read.as_ref(),
            (true, PathList::Readable) => self.subagent_allow_read.as_ref(),
        }
    }

    /// The list for `edit`; a subagents' list that took the main agent's starts as a copy of it.
    fn entries_mut(&mut self, subagents: bool, list: PathList) -> &mut Vec<String> {
        match (subagents, list) {
            (false, PathList::Writable) => &mut self.allow_write,
            (false, PathList::Hidden) => &mut self.deny_read,
            (false, PathList::Readable) => &mut self.allow_read,
            (true, PathList::Writable) => &mut self.subagent_allow_write,
            (true, PathList::Hidden) => {
                (self.subagent_deny_read).get_or_insert_with(|| self.deny_read.clone())
            }
            (true, PathList::Readable) => {
                (self.subagent_allow_read).get_or_insert_with(|| self.allow_read.clone())
            }
        }
    }

    /// Adds `path`, absolute, to `list` for the session, unsaved, written with `~` for the home
    /// directory; false if it is there already.
    pub(super) fn add_listed(&mut self, subagents: bool, list: PathList, path: &Path) -> bool {
        let listed = (self.listed(subagents, list)).or_else(|| self.listed(false, list));
        if listed.unwrap_or_default().iter().any(|known| known == path) {
            return false;
        }
        let entry = shortened(&path.to_string_lossy());
        self.entries_mut(subagents, list).push(entry);
        true
    }

    /// Takes `path` out of `list` for the session, unsaved, matched by its path as written or
    /// its real one; false if it was not there.
    pub(super) fn remove_listed(&mut self, subagents: bool, list: PathList, path: &Path) -> bool {
        let is = |resolved: PathBuf| {
            resolved == path || std::fs::canonicalize(&resolved).is_ok_and(|real| real == path)
        };
        let entries = (self.entries(subagents, list)).or_else(|| self.entries(false, list));
        let resolved: Vec<bool> = (entries.into_iter().flatten())
            .map(|entry| is(self.resolve(entry)))
            .collect();
        if !resolved.contains(&true) {
            return false;
        }
        let mut matched = resolved.into_iter();
        (self.entries_mut(subagents, list)).retain(|_| !matched.next().unwrap_or(false));
        true
    }

    /// Makes subagents' `list` (hidden or readable) their own, a copy of the main agent's, or
    /// the main agent's again.
    pub(super) fn own_list(&mut self, list: PathList, own: bool) {
        if own {
            self.entries_mut(true, list);
            return;
        }
        match list {
            PathList::Hidden => self.subagent_deny_read = None,
            PathList::Readable => self.subagent_allow_read = None,
            PathList::Writable => {}
        }
    }

    /// Saves the sandbox as the session has it, `mode` and `network` the main agent's, and the
    /// reach, lists and subagents' as set since the file was read, as every project's default.
    pub(super) fn save_sandbox_defaults(
        &mut self,
        mode: Option<SandboxMode>,
        network: bool,
    ) -> io::Result<()> {
        (self.sandbox, self.sandbox_network) = (mode, network);
        let list = |entries: &[String]| json!(entries);
        let reach = project::reach_value;
        let put = |object: &mut Map<String, Value>, key: &str, value: Option<Value>| {
            match value {
                Some(value) => object.insert(key.to_owned(), value),
                None => object.remove(key),
            };
        };
        let filesystem = |object: &mut Map<String, Value>, lists: [(&str, Option<Value>); 3]| {
            let mut filesystem = match object.remove("filesystem") {
                Some(Value::Object(filesystem)) => filesystem,
                _ => Map::new(),
            };
            filesystem.remove("writable_roots");
            for (key, value) in lists {
                put(&mut filesystem, key, value);
            }
            if !filesystem.is_empty() {
                object.insert("filesystem".to_owned(), Value::Object(filesystem));
            }
        };
        let nonempty = |entries: &[String]| (!entries.is_empty()).then(|| list(entries));
        self.update(|object| {
            object.remove("sandboxNetwork");
            if let Some(Value::Object(permissions)) = object.get_mut("permissions") {
                permissions.remove(BLOCK_READS);
                if permissions.is_empty() {
                    object.remove("permissions");
                }
            }
            object.insert(BLOCK_READS.to_owned(), reach(self.reach));
            let mut sandbox = match object.remove("sandbox") {
                Some(Value::Object(sandbox)) => sandbox,
                _ => Map::new(),
            };
            let name = mode.map_or("off", SandboxMode::name);
            sandbox.insert("mode".to_owned(), json!(name));
            sandbox.insert("network".to_owned(), json!(network));
            let lists = [
                ("allowWrite", nonempty(&self.allow_write)),
                ("denyRead", nonempty(&self.deny_read)),
                ("allowRead", nonempty(&self.allow_read)),
            ];
            filesystem(&mut sandbox, lists);
            let mut subagents = match sandbox.remove("subagents") {
                Some(Value::Object(subagents)) => subagents,
                _ => Map::new(),
            };
            let writes = self.subagent_mode == SandboxMode::WorkspaceWrite;
            put(
                &mut subagents,
                "mode",
                writes.then(|| json!("workspace-write")),
            );
            put(
                &mut subagents,
                "network",
                self.subagent_network.then_some(json!(true)),
            );
            put(&mut subagents, BLOCK_READS, self.subagent_reach.map(reach));
            let lists = [
                ("allowWrite", nonempty(&self.subagent_allow_write)),
                ("denyRead", self.subagent_deny_read.as_deref().map(list)),
                ("allowRead", self.subagent_allow_read.as_deref().map(list)),
            ];
            filesystem(&mut subagents, lists);
            if !subagents.is_empty() {
                sandbox.insert("subagents".to_owned(), Value::Object(subagents));
            }
            object.insert("sandbox".to_owned(), Value::Object(sandbox));
        })
    }

    /// The agent's tools, `on` among them, chosen in `/settings`; saved as Codex's `[tools]`
    /// table of those that differ from the defaults, so that a tool added later has its default.
    pub(super) fn set_tools(&mut self, on: &[String]) -> io::Result<()> {
        let on = |tool: &str| on.iter().any(|chosen| chosen == tool);
        let mut saved = Map::new();
        for tool in CODING_TOOLS.into_iter().chain(HARNESS_TOOLS) {
            let default = !CODING_TOOLS.contains(&tool) || DEFAULT_TOOLS.contains(&tool);
            if on(tool) != default {
                saved.insert(tool.to_owned(), json!(on(tool)));
            }
        }
        self.tools = (CODING_TOOLS.into_iter().filter(|tool| on(tool)))
            .map(str::to_owned)
            .collect();
        self.harness_off = (HARNESS_TOOLS.into_iter().filter(|tool| !on(tool)))
            .map(str::to_owned)
            .collect();
        self.save("tools", Value::Object(saved))
    }

    /// Sets `key` in the file as it is now, keeping the rest of it; a file that cannot be read
    /// is left as it is.
    fn save(&self, key: &str, value: Value) -> io::Result<()> {
        self.update(|object| {
            object.insert(key.to_owned(), value);
        })
    }

    /// Saves `key`, `parent.key` for one in the object `parent`.
    fn save_at(&self, key: &str, value: Value) -> io::Result<()> {
        match key.split_once('.') {
            Some((parent, key)) => self.save_in(parent, key, value),
            None => self.save(key, value),
        }
    }

    /// Sets `key` in the object `parent`, keeping its other keys.
    fn save_in(&self, parent: &str, key: &str, value: Value) -> io::Result<()> {
        self.update(|object| {
            let entry = object.entry(parent).or_insert_with(|| json!({}));
            if !entry.is_object() {
                *entry = json!({});
            }
            if let Value::Object(inner) = entry {
                inner.insert(key.to_owned(), value);
            }
        })
    }

    /// Saves `change`; with `--ephemeral`, nothing: what changed lasts for the run.
    fn update(&self, change: impl FnOnce(&mut Map<String, Value>)) -> io::Result<()> {
        let Some(path) = self.path.as_ref().filter(|_| !scramjet::agent::ephemeral()) else {
            return Ok(());
        };
        // Another session's change between the read and the rename would be lost without it.
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
        let lock = File::create(path.with_extension("lock"))?;
        lock.lock()?;
        let mut object = read_object(path).map_err(io::Error::other)?;
        change(&mut object);
        write_object(path, object).map_err(io::Error::other)
    }
}

/// The models last chosen in each project that the file `path` keeps; none when it cannot be
/// read, and the next choice replaces it, as they only choose a session's first model.
/// The model Claude Code's `model` setting names, as a `--model` pattern: `[1m]` left out (a
/// model's own window is used), `best` and `opusplan` as `opus` (no plan-mode switch), and
/// `default`, the account's own choice there, as none.
fn claude_pattern(model: &str) -> Option<String> {
    let model = match model.len().checked_sub(4) {
        Some(cut) if model.is_char_boundary(cut) && model[cut..].eq_ignore_ascii_case("[1m]") => {
            &model[..cut]
        }
        _ => model,
    };
    match model.to_ascii_lowercase().as_str() {
        "default" | "" => None,
        "best" | "opusplan" => Some("opus".to_owned()),
        _ => Some(model.to_owned()),
    }
}

fn recalled(path: &Path) -> Map<String, Value> {
    let text = std::fs::read(path).ok();
    text.and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default()
}

/// `commandSets`' entries; an error when it is not a list of strings.
fn command_sets(object: &Map<String, Value>) -> Result<Vec<String>, ()> {
    paths(object, "commandSets")
}

/// The value of `key` in `object`, `parent.key` for one in the object `parent`.
fn setting<'a>(object: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    match key.split_once('.') {
        Some((parent, key)) => object.get(parent)?.as_object()?.get(key),
        None => object.get(key),
    }
}

/// The keys of each object of the settings, with those Scramjet 1 reads and this one does not,
/// so that a key near one of them is warned of as mistyped; a key near none passes, as for
/// Scramjet 1 and later versions.
const KEYS: &[(&str, &[&str])] = &[
    (
        "",
        &[
            "hideThinkingBlock",
            "doubleEscapeAction",
            "copyOnSelect",
            "copyMarkdown",
            "claudeCode",
            "retainTranscriptOnExit",
            "collapseChangelog",
            "lastChangelogVersion",
            "spellCheck",
            "images",
            "terminalProgressBarEnabled",
            "terminal",
            "scrollWheelStep",
            "editorMaxHeightPercent",
            "autocompleteMaxVisible",
            "branchSummary",
            "compaction",
            "treeFilterMode",
            "resumeChains",
            "markdown",
            "theme",
            "look",
            "banner",
            "bottom",
            "animation",
            "effortLevel",
            "alwaysThinkingEnabled",
            "defaultThinkingLevel",
            "defaultProvider",
            "defaultModel",
            "model",
            "startupModel",
            "hideCredentials",
            "steeringMode",
            "followUpMode",
            "tools",
            "commandSets",
            "packages",
            "skills",
            "themes",
            "sessionDir",
            "shellPath",
            "defaultShell",
            "shellCommandPrefix",
            "retry",
            "enabledModels",
            "mcpServers",
            "disabledMcpServers",
            "disabledPackages",
            "modelCatalogs",
            "hooks",
            BLOCK_READS,
            "permissions",
            "sandboxNetwork",
            "directives",
            "sandbox",
            // Scramjet 1's, not read here.
            "anthropicExtraUsage",
            "dockEditor",
            "editorPaddingX",
            "enableInstallTelemetry",
            "enableSkillCommands",
            "extensions",
            "npmCommand",
            "prompts",
            "quietStartup",
            "showHardwareCursor",
            "thinkingBudgets",
            "transport",
            "tuiMode",
        ],
    ),
    ("images", &["autoResize", "blockImages"]),
    (
        "terminal",
        &["showTerminalProgress", "showImages", "imageWidthCells"],
    ),
    ("branchSummary", &["skipPrompt", "reserveTokens"]),
    (
        "claudeCode",
        &[
            "skills",
            "commands",
            "instructions",
            "agents",
            "plugins",
            "memory",
            "hooks",
        ],
    ),
    (
        "compaction",
        &["enabled", "reserveTokens", "keepRecentTokens"],
    ),
    ("markdown", &["toolDisplay", "codeBlockIndent"]),
    (
        "retry",
        &[
            "enabled",
            "maxRetries",
            "baseDelayMs",
            "maxDelayMs",
            "provider",
        ],
    ),
    (
        "retry.provider",
        &["maxRetryDelayMs", "timeoutMs", "maxRetries"],
    ),
    (
        "sandbox",
        &["mode", "network", "launcher", "filesystem", "subagents"],
    ),
    ("sandbox.filesystem", FILESYSTEM_KEYS),
    (
        "sandbox.subagents",
        &["mode", "network", BLOCK_READS, "filesystem"],
    ),
    ("sandbox.subagents.filesystem", FILESYSTEM_KEYS),
];
const FILESYSTEM_KEYS: &[&str] = &["allowWrite", "writable_roots", "denyRead", "allowRead"];

/// A warning for each key of `object`'s objects in `KEYS` that mistypes one of theirs.
fn mistyped_keys(object: &Map<String, Value>, path: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (at, known) in KEYS {
        let mut holder = Some(object);
        for part in at.split('.').filter(|part| !part.is_empty()) {
            holder = holder.and_then(|holder| holder.get(part)?.as_object());
        }
        let prefix = match at.is_empty() {
            true => String::new(),
            false => format!("{at}."),
        };
        for key in holder.into_iter().flat_map(Map::keys) {
            if let Some(meant) = scramjet::agent::near_miss(key, known) {
                found.push(format!(
                    "{path}: {prefix}{key} is not read; did you mean {prefix}{meant}?"
                ));
            }
        }
    }
    found
}

/// What a token count in the settings must be.
const TOKENS: &str = "a whole number of tokens";

/// Claude Code's name for the project-only reach.
const BLOCK_READS: &str = "blockReadsOutsideWorkingDirectories";
const MINIMAL: &str = "minimal";
const REACHES: &str = "true, false or \"minimal\"";

/// A `blockReadsOutsideWorkingDirectories` value: `true` the project-only reach, `"minimal"`
/// the system's directories only besides what the agent works with.
fn reach(value: &Value) -> Option<Reach> {
    match value {
        Value::Bool(true) => Some(Reach::Project),
        Value::Bool(false) => Some(Reach::Everything),
        Value::String(name) if name == MINIMAL => Some(Reach::Minimal),
        _ => None,
    }
}

/// The entries of the list of paths `key`; an error when it is not a list of strings.
fn paths(object: &Map<String, Value>, key: &str) -> Result<Vec<String>, ()> {
    match object.get(key) {
        None => Ok(Vec::new()),
        Some(Value::Array(entries)) => (entries.iter())
            .map(|entry| entry.as_str().map(str::to_owned).ok_or(()))
            .collect(),
        Some(_) => Err(()),
    }
}

pub(super) fn write_object(path: &Path, object: Map<String, Value>) -> Result<(), String> {
    let text = serde_json::to_string_pretty(&Value::Object(object)).map_err(|e| e.to_string())?;
    write_replacing(path, &(text + "\n")).map_err(|error| format!("{}: {error}", shown(path)))
}

fn shown(path: &Path) -> String {
    shortened(&path.display().to_string())
}

/// The settings in `path`; none when there is no file.
pub(super) fn read_object(path: &Path) -> Result<Map<String, Value>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(error) => return Err(format!("{}: {error}", shown(path))),
    };
    match serde_json::from_str(&text) {
        Ok(Value::Object(object)) => Ok(object),
        Ok(_) => Err(format!("{}: not a JSON object", shown(path))),
        Err(error) => Err(format!("{}: {error}", shown(path))),
    }
}

/// Whether the terminal, told from `var`, is one known to show OSC 9;4 progress: Claude Code's
/// list (ConEmu, Ghostty 1.2+, iTerm2 3.6.6+) and Windows Terminal. Some others take OSC 9 as a
/// desktop notification, and tmux passes nothing on.
fn shows_progress(var: impl Fn(&str) -> Option<String>) -> bool {
    if var("TMUX").is_some() {
        return false;
    }
    if ["WT_SESSION", "ConEmuANSI", "ConEmuPID", "ConEmuTask"]
        .iter()
        .any(|name| var(name).is_some_and(|value| !value.is_empty()))
    {
        return true;
    }
    let least = match var("TERM_PROGRAM").as_deref() {
        Some("ghostty") => [1, 2, 0],
        Some("iTerm.app") => [3, 6, 6],
        _ => return false,
    };
    let Some(version) = var("TERM_PROGRAM_VERSION") else {
        return false;
    };
    let numbers: Vec<u64> = (version.split('.'))
        .map_while(|part| {
            let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok()
        })
        .collect();
    let given: [u64; 3] = std::array::from_fn(|at| numbers.get(at).copied().unwrap_or(0));
    !numbers.is_empty() && given >= least
}

#[cfg(test)]
mod tests;
