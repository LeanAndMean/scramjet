//! The built-in commands: `/export`, `/import`, `/copy`, `/clear`, `/rename`, `/status`,
//! `/release-notes`, `/compact`, `/autopilot`, `/reload`, and `!` commands. `/settings` is in
//! `settings_menu.rs`; `/hotkeys` and `/keybindings` in `hotkeys.rs`; `/resume`, `/fork`,
//! `/branch`, `/clone` and `/tree` in `sessions.rs`; `/model` and `/scoped-models` in
//! `scope.rs`; `/login` and `/logout` in `login.rs`.
use super::drive::{self, SandboxChange};
use super::interactive::{Interactive, completions};
use super::settings::{card_level, scramjet_level};
use super::terminal;
use super::text::{clip, visible};
use super::{changelog, clipboard, completion, export, installed, keymap, style};
use scramjet::agent::{Agent, AgentError, MCP_NEEDS_SIGN_IN, McpState, Reach, SandboxMode};
use std::{
    io::IsTerminal,
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};

/// A built-in command as typed, with its argument.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Builtin<'a> {
    Settings,
    Export(&'a str),
    Import(&'a str),
    Copy,
    /// With the new session's name, if given.
    Clear(&'a str),
    Rename(&'a str),
    Status,
    /// With whether the details come first.
    Usage(bool),
    Context,
    /// Claude Code's `/hooks`: the hooks the session runs.
    Hooks,
    SystemPrompt,
    ReleaseNotes,
    Hotkeys,
    Keybindings,
    Resume(&'a str),
    Fork(&'a str),
    /// With the new session's name, if given.
    Branch(&'a str),
    Tree(&'a str),
    Model(&'a str),
    /// Claude Code's `/effort [LEVEL]`: the thinking level.
    Effort(&'a str),
    /// Claude Code's `/theme [NAME]`: the colors.
    Theme(&'a str),
    ScopedModels,
    Login,
    Logout,
    Compact(&'a str),
    /// Claude Code's `/goal [CONDITION|clear]`: a condition checked after each turn.
    Goal(&'a str),
    /// Claude Code's `/loop [INTERVAL] PROMPT|stop`: a prompt sent again on an interval.
    Loop(&'a str),
    Autopilot(&'a str),
    /// With its argument: `reconnect`, `enable` or `disable`, with a server's name or `all`.
    Mcp(&'a str),
    /// With its argument: a mode, `network on|off`, `add DIR` or `remove DIR`.
    Sandbox(&'a str),
    /// Claude Code's `/add-dir DIR`, as `/sandbox add DIR`.
    AddDir(&'a str),
    Reload,
    Exit,
}

impl<'a> Builtin<'a> {
    /// The built-in command `prompt` runs, if any; `!` commands are not among them.
    pub(super) fn parse(prompt: &'a str) -> Option<Self> {
        let prompt = prompt.trim();
        let (name, argument) = prompt
            .split_once(char::is_whitespace)
            .unwrap_or((prompt, ""));
        let argument = argument.trim();
        Some(match completion::listed(name.strip_prefix('/')?) {
            "settings" if argument.is_empty() => Self::Settings,
            "export" => Self::Export(argument),
            "import" => Self::Import(argument),
            "copy" if argument.is_empty() => Self::Copy,
            "clear" => Self::Clear(argument),
            "rename" => Self::Rename(argument),
            "status" if argument.is_empty() => Self::Status,
            "usage" if argument.is_empty() || argument == "details" => {
                Self::Usage(argument == "details")
            }
            "context" if argument.is_empty() => Self::Context,
            "hooks" if argument.is_empty() => Self::Hooks,
            "system-prompt" if argument.is_empty() => Self::SystemPrompt,
            "release-notes" if argument.is_empty() => Self::ReleaseNotes,
            "hotkeys" if argument.is_empty() => Self::Hotkeys,
            "keybindings" if argument.is_empty() => Self::Keybindings,
            "resume" => Self::Resume(argument),
            "fork" => Self::Fork(argument),
            "branch" => Self::Branch(argument),
            "tree" => Self::Tree(argument),
            "model" => Self::Model(argument),
            "effort" => Self::Effort(argument),
            "theme" => Self::Theme(argument),
            "scoped-models" if argument.is_empty() => Self::ScopedModels,
            "login" if argument.is_empty() => Self::Login,
            "logout" if argument.is_empty() => Self::Logout,
            "compact" => Self::Compact(argument),
            "goal" => Self::Goal(argument),
            "loop" => Self::Loop(argument),
            "autopilot" => Self::Autopilot(argument),
            "mcp" => Self::Mcp(argument),
            "sandbox" => Self::Sandbox(argument),
            "add-dir" => Self::AddDir(argument),
            "reload" if argument.is_empty() => Self::Reload,
            "exit" if argument.is_empty() => Self::Exit,
            _ => return None,
        })
    }

    /// Whether, typed during a turn, it stops the turn and runs once it has: it replaces or
    /// rewrites the conversation, as Scramjet's `/compact` and `/new` abort the turn first and
    /// a session switch disposes of it. The others run between the turn's requests, but
    /// `/reload`, which the screen refuses during a turn, as Scramjet does.
    pub(super) fn interrupts(self) -> bool {
        !matches!(
            self,
            Self::Settings
                | Self::Export(_)
                | Self::Copy
                | Self::Rename(_)
                | Self::Status
                | Self::Goal(_)
                | Self::Loop(_)
                | Self::Usage(_)
                | Self::Context
                | Self::Hooks
                | Self::SystemPrompt
                | Self::ReleaseNotes
                | Self::Hotkeys
                | Self::Keybindings
                | Self::Model(_)
                | Self::Effort(_)
                | Self::Theme(_)
                | Self::ScopedModels
                | Self::Login
                | Self::Logout
                | Self::Autopilot(_)
                | Self::Mcp(_)
                | Self::Sandbox(_)
                | Self::AddDir(_)
                | Self::Reload
        )
    }
}

impl Interactive {
    /// Runs `prompt` if it is a built-in command other than `/exit`, or a `!` command; returns
    /// whether it was.
    pub(super) fn builtin(&mut self, prompt: &str) -> bool {
        if let Some(command) = prompt.strip_prefix('!') {
            return self.bang(command);
        }
        match Builtin::parse(prompt) {
            Some(Builtin::Settings) => self.settings(),
            Some(Builtin::Export(path)) => self.export(path),
            Some(Builtin::Import(path)) => self.import(path),
            Some(Builtin::Copy) => self.copy_reply(),
            Some(Builtin::Clear(name)) => {
                if drive::new_session(self) && !name.is_empty() {
                    self.name(name);
                }
            }
            Some(Builtin::Rename(name)) => self.name(name),
            Some(Builtin::Status) => self.say(session_info(&self.session.agent).trim_end()),
            Some(Builtin::Usage(details)) => self.usage(details),
            Some(Builtin::Context) => self.context(),
            Some(Builtin::Hooks) => self.hooks(),
            Some(Builtin::SystemPrompt) => self.system_prompt(),
            Some(Builtin::ReleaseNotes) => self.release_notes(),
            Some(Builtin::Hotkeys) => self.hotkeys(),
            Some(Builtin::Keybindings) => self.keybindings(),
            Some(Builtin::Resume(wanted)) => {
                self.resume(wanted);
            }
            Some(Builtin::Fork(wanted)) => self.fork(wanted),
            Some(Builtin::Branch(name)) => self.clone_session(name),
            Some(Builtin::Tree(wanted)) => self.tree(wanted),
            Some(Builtin::Model(wanted)) => self.model(wanted),
            Some(Builtin::Effort(wanted)) => self.effort(wanted),
            Some(Builtin::Theme(wanted)) => self.theme(wanted),
            Some(Builtin::ScopedModels) => self.scoped_models(),
            Some(Builtin::Login) => self.login(),
            Some(Builtin::Logout) => self.logout(),
            Some(Builtin::Compact(focus)) => self.compact(focus),
            Some(Builtin::Goal(condition)) => self.goal(condition),
            Some(Builtin::Loop(argument)) => self.looping(argument),
            Some(Builtin::Autopilot(wanted)) => self.autopilot(wanted),
            Some(Builtin::Mcp(argument)) => self.mcp(argument),
            Some(Builtin::Sandbox("")) => self.sandbox_menu(),
            Some(Builtin::Sandbox(argument)) => self.sandbox(argument),
            Some(Builtin::AddDir(directory)) => self.add_dir(directory),
            Some(Builtin::Reload) => self.reload(),
            Some(Builtin::Exit) | None => return false,
        }
        true
    }

    pub(super) fn name(&mut self, name: &str) {
        if name.is_empty() {
            match self.session.agent.session_name() {
                Some(current) => self.say_styled(style::MUTED, &format!("Session name: {current}")),
                None => self.say("Usage: /rename <name>"),
            }
        } else {
            match self.session.agent.set_session_name(name) {
                Ok(()) => self.say_styled(style::MUTED, &format!("Session name set: {name}")),
                Err(error) => self.say(&format!("Error: {error}")),
            }
        }
    }

    /// `/hooks`, as Claude Code's: the hooks the session runs, by event, after what is wrong in
    /// them; on the full screen in a list whose Enter opens the file that gives a hook.
    fn hooks(&mut self) {
        let found = self.session.agent.installed();
        let problems = self.problems(&found);
        let listing = installed::hooks_listing(&self.loaded(&found, &problems));
        if listing.rows.is_empty() {
            let settings = (self.session.settings.path())
                .map_or_else(|| "settings.json".to_owned(), scramjet::os::tilde);
            let note = format!(
                "No hooks: Claude Code's hooks setting in {settings}, a project's \
                 .scramjet/hooks.json or a command set's hooks/hooks.json adds them"
            );
            return self.say_styled(style::MUTED, &note);
        }
        if self.screen.is_none() {
            return self.say(&listing.rows.join("\n"));
        }
        self.show_listing("Hooks", installed::hooks_listing);
    }

    /// `/release-notes`: what changed in each released version, the newest first; on the full
    /// screen in a view of its own, else cut to its first lines until tool results are shown
    /// whole.
    fn release_notes(&mut self) {
        match &self.screen {
            Some(screen) => {
                screen.show_report(changelog::whole(self.session.settings.collapse_changelog))
            }
            None => self.ui.release_notes(changelog::released()),
        }
    }

    /// `/export [path]`, as Scramjet's: the current branch as a web page, or, to a path ending in
    /// `.jsonl`, as a session file of its own.
    fn export(&mut self, argument: &str) {
        let path = path_argument(argument);
        match export_branch(&self.session.agent, path, Path::new("")) {
            Ok(Some(path)) => {
                let said = format!("Session exported to: {}", path.display());
                self.say_styled(style::MUTED, &said)
            }
            Ok(None) => self.say("Nothing to export yet"),
            Err(error) => self.say(&format!("Error: failed to export the session: {error}")),
        }
    }

    /// `/import <path.jsonl>`, as Scramjet's: continues in a copy of a session file, once the user
    /// confirms on the full screen; the current session stays as it is.
    fn import(&mut self, argument: &str) {
        let Some(path) = path_argument(argument) else {
            return self.say("Usage: /import <path.jsonl>");
        };
        if self.interactive() {
            let title = format!("Replace current session with {path}?");
            let choices = ["Yes", "No"];
            let row = |index: usize, width| clip(choices[index], width);
            if self.select(&title, 2, 2, 0, None, row) != Some(0) {
                return self.say("Import cancelled");
            }
        }
        drive::import(self, path);
    }

    /// `/copy`, as Scramjet's: the last reply's text, as the model wrote it, to the clipboard.
    fn copy_reply(&mut self) {
        let Some(text) = self.session.agent.last_reply() else {
            return self.say("No agent messages to copy yet.");
        };
        let terminal = self.screen.is_some() || std::io::stderr().is_terminal();
        match clipboard::copy(&text, terminal) {
            Ok(sequence) => {
                if let Some(sequence) = sequence {
                    match &self.screen {
                        Some(screen) => screen.to_terminal(sequence),
                        None => eprint!("{sequence}"),
                    }
                }
                self.say_styled(style::MUTED, "Copied last agent message to clipboard");
            }
            Err(error) => self.say(&format!("Error: {error}")),
        }
    }

    /// `/autopilot on|off|status`, as Scramjet's: on, a completed command's recommended next
    /// step runs unless the user chooses otherwise.
    fn autopilot(&mut self, wanted: &str) {
        let set = match wanted.to_lowercase().as_str() {
            "on" => Some(true),
            "off" => Some(false),
            "" | "status" => None,
            _ => return self.say("Usage: /autopilot on|off|status"),
        };
        if let Some(on) = set
            && let Err(error) = self.session.agent.set_autopilot(on)
        {
            return self.say(&format!("Error: {error}"));
        }
        let state = if self.session.agent.autopilot() {
            "on"
        } else {
            "off"
        };
        self.say_styled(style::MUTED, &format!("Autopilot is {state}"));
    }

    /// `/sandbox`: how the agent's tools are confined, or with an argument a change of it for
    /// the rest of the session: a mode (`off` for none), `network on|off`, `add DIR`, `remove
    /// DIR`.
    pub(super) fn sandbox(&mut self, argument: &str) {
        let (word, rest) = argument.split_once(' ').unwrap_or((argument, ""));
        let rest = rest.trim();
        let change = match (word, rest) {
            ("", "") => {
                let allow_write = self.session.settings.allow_write();
                return self.say(&sandbox_info(&self.session.agent, &allow_write));
            }
            ("add", directory) => return self.add_dir(directory),
            ("network", "on" | "off") => SandboxChange::Network(rest == "on"),
            ("remove", directory) if !directory.is_empty() => {
                SandboxChange::Remove(directory.to_owned())
            }
            (mode, "") if let Some(mode) = SandboxMode::parse(mode) => SandboxChange::Mode(mode),
            _ => return self.say(SANDBOX_USAGE),
        };
        self.change_sandbox(change);
    }

    /// `/add-dir DIR`: the sandbox lets the agent change `DIR` too, for the rest of the session.
    pub(super) fn add_dir(&mut self, directory: &str) {
        if directory.is_empty() {
            return self.say("Usage: /add-dir DIR");
        }
        self.change_sandbox(SandboxChange::Add(directory.to_owned()));
    }

    /// `/sandbox remove DIR`: takes back the grant of `DIR`, and forgets it if it was granted
    /// always in this project.
    pub(super) fn remove_dir(&mut self, directory: &str) {
        self.change_sandbox(SandboxChange::Remove(directory.to_owned()));
    }

    pub(super) fn change_sandbox(&mut self, change: SandboxChange) {
        match self.session.change_sandbox(change) {
            Ok((said, warnings)) => {
                for warning in warnings {
                    self.say(&format!("Warning: {warning}"));
                }
                self.say_styled(style::MUTED, &said);
            }
            Err(error) => self.say(&error),
        }
    }

    /// `/usage`: what is left of the quotas and what the saved sessions spent, read from their
    /// files, or with `details` the details behind it; on the full screen, a view of both,
    /// provider by provider.
    fn usage(&mut self, details: bool) {
        let sessions = match scramjet::agent::state_directory() {
            Ok(state) => state.join("sessions"),
            Err(error) => return self.say(&format!("Error: {error}")),
        };
        let current = self.session.agent.session_path();
        let history = scramjet::agent::usage::History::read(&sessions, current);
        let now = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH))
            .map_or(0, |since| since.as_millis() as u64);
        let model = self.session.agent.model();
        if let Some(screen) = &self.screen {
            let view = super::usage::view(&history, &sessions, current, model, now, details);
            return screen.show_report(view);
        }
        let report = match details {
            true => super::usage::details(&history, &sessions, current, model, now, None),
            false => super::usage::summary(&history, current, model, now, None),
        };
        self.say(report.trim_end());
    }

    /// `/context`, as Claude Code's: how much of the window each part of the context takes; on
    /// the full screen in a view of its own, the items under each a key away.
    fn context(&mut self) {
        let breakdown = self.session.agent.context_breakdown();
        match &self.screen {
            Some(screen) => {
                let prompt = super::system_prompt::view(&self.session.agent.system_prompt());
                screen.show_report(super::context::view(&breakdown, prompt));
            }
            None => self.say(super::context::report(&breakdown, true).trim_end()),
        }
    }

    /// `/system-prompt`: on the full screen, the instructions and tools the last request sent.
    fn system_prompt(&mut self) {
        match &self.screen {
            Some(screen) => {
                let prompt = self.session.agent.system_prompt();
                screen.show_report(super::system_prompt::view(&prompt));
            }
            None => self.say(
                "/system-prompt shows on the full screen; /export writes the instructions and \
tools into its page",
            ),
        }
    }

    /// `/mcp`, as Codex's: the MCP servers, how each is, and its tools; `/mcp reconnect`, as
    /// Claude Code's, starts one again, or all, and `/mcp enable` and `disable` too.
    fn mcp(&mut self, argument: &str) {
        match mcp_command(argument) {
            None => return self.say(MCP_USAGE),
            Some(McpCommand::Reconnect(name)) => return self.reconnect_mcp(name),
            Some(McpCommand::Enable(name)) => return self.enable_mcp(name, true),
            Some(McpCommand::Disable(name)) => return self.enable_mcp(name, false),
            Some(McpCommand::Login(name)) => return self.mcp_login(name),
            Some(McpCommand::Logout(name)) => return self.mcp_logout(name),
            Some(McpCommand::List) => {}
        }
        let servers = self.session.agent.mcp_servers();
        let disabled = self.session.agent.disabled_mcp();
        let enabled = self.session.agent.mcp_names().len() - disabled.len();
        if servers.is_empty() && (disabled.is_empty() || enabled > 0) {
            let settings = (self.session.settings.path()).map_or("the settings".into(), |path| {
                scramjet::agent::shortened(&path.to_string_lossy())
            });
            let loaded = &self.session.settings;
            if loaded.mcp_servers.is_empty() && loaded.run_mcp.1 {
                return self.say_styled(
                    style::MUTED,
                    "No MCP servers: --strict-mcp-config leaves out the settings' mcpServers, and \
--mcp-config gives none",
                );
            }
            return match self.session.settings.mcp_servers.is_empty() {
                true => self.say_styled(
                    style::MUTED,
                    &format!(
                        "No MCP servers. Add them to mcpServers in {settings}, as Claude Code's \
.mcp.json lists them: {{\"name\": {{\"command\": \"program\", \"args\": [\"…\"]}}}}, or \
{{\"name\": {{\"type\": \"http\", \"url\": \"https://…\"}}}} for a server over HTTP"
                    ),
                ),
                false => self.say_styled(
                    style::MUTED,
                    "The MCP servers are not started: the model has no MCP tools in this run",
                ),
            };
        }
        // What a server wrote or says of itself is shown as text, its control characters escaped.
        let row = |label: &str, value: &str| {
            format!(
                "  {} {}\n",
                style::mark(style::MUTED, label),
                visible(value)
            )
        };
        let auth = scramjet::agent::login::auth_file();
        let mut info = format!("{}\n", style::mark(style::INFO_HEADING, "MCP Servers"));
        for (server, state) in servers {
            info += "\n";
            let said = match &state {
                McpState::Starting => "starting".to_owned(),
                McpState::Ready { tools, .. } if tools.len() == 1 => "1 tool".to_owned(),
                McpState::Ready { tools, .. } => format!("{} tools", tools.len()),
                McpState::Failed(why) if why.starts_with(MCP_NEEDS_SIGN_IN) => {
                    format!("needs sign-in (/mcp login {})", server.name)
                }
                McpState::Failed(_) => "not available".to_owned(),
            };
            let name = visible(&server.name);
            info += &format!(
                "{name} {}\n",
                style::mark(style::MUTED, &format!("· {said}"))
            );
            let (label, address) = server.address();
            info += &row(label, &address);
            if let Some(auth) = auth.as_deref()
                && scramjet::agent::mcp_signed_in(auth, &server)
            {
                info += &row("Sign-in:", "signed in (/mcp logout to remove it)");
            }
            match &state {
                McpState::Ready {
                    tools,
                    about,
                    direct,
                } => {
                    if let Some(about) = about {
                        info += &row("About:", about);
                    }
                    if !tools.is_empty() {
                        info += &row("Tools:", &tools.join(", "));
                        let offered = match direct {
                            Some(true) => {
                                format!("in the tool list, as mcp__{}__TOOL", server.name)
                            }
                            Some(false) => "through mcp_search and mcp_call".to_owned(),
                            None => "decided once every server has started".to_owned(),
                        };
                        info += &row("Offered:", &offered);
                    }
                }
                McpState::Failed(why) => info += &row("Error:", &why.replace('\n', "\n    ")),
                McpState::Starting => {}
            }
        }
        for server in disabled {
            info += &format!(
                "\n{} {}\n",
                visible(&server.name),
                style::mark(style::MUTED, "· disabled")
            );
            let (label, address) = server.address();
            info += &row(label, &address);
        }
        self.say(info.trim_end());
    }

    /// `/mcp enable` and `disable`: starts or stops the server named `name`, or all with `None`,
    /// and saves which are disabled in the settings, as Claude Code keeps them.
    fn enable_mcp(&mut self, name: Option<&str>, enable: bool) {
        let names = self.session.agent.mcp_names();
        if names.is_empty() {
            return self.say_styled(style::MUTED, "No MCP servers: see /mcp");
        }
        if let Some(name) = name
            && !names.iter().any(|listed| listed == name)
        {
            return self.say(&format!("Error: no MCP server named {}", visible(name)));
        }
        let mut disabled = self.session.agent.mcp_disabled().to_vec();
        let changed: Vec<String> = (names.into_iter())
            .filter(|listed| name.is_none_or(|name| listed == name))
            .filter(|listed| disabled.contains(listed) == enable)
            .collect();
        let (done, state) = match enable {
            true => ("Enabled", "enabled"),
            false => ("Disabled", "disabled"),
        };
        if changed.is_empty() {
            let which = match name {
                Some(name) => format!("MCP server {} is", visible(name)),
                None => "All MCP servers are".to_owned(),
            };
            return self.say_styled(style::MUTED, &format!("{which} already {state}"));
        }
        match enable {
            true => disabled.retain(|listed| !changed.contains(listed)),
            false => disabled.extend(changed.iter().cloned()),
        }
        if let Err(error) = (self.session.settings).set_mcp_servers_disabled(&changed, !enable) {
            self.say(&format!("Error: settings not saved: {error}"));
        }
        self.session.agent.set_mcp_disabled(disabled);
        let servers = match changed.len() {
            1 => "MCP server",
            _ => "MCP servers",
        };
        let changed: Vec<String> = changed.iter().map(|listed| visible(listed)).collect();
        let said = format!("{done} {servers} {}", changed.join(", "));
        self.say_styled(style::MUTED, &said);
    }

    pub(super) fn reconnect_mcp(&mut self, name: Option<&str>) {
        if let Some(name) = name
            && self
                .session
                .agent
                .mcp_disabled()
                .iter()
                .any(|listed| listed == name)
        {
            let name = visible(name);
            return self.say(&format!(
                "Error: MCP server {name} is disabled; /mcp enable {name} starts it"
            ));
        }
        let result = self.during_turn(|agent, ui, cancel| agent.reconnect_mcp(name, ui, cancel));
        let states = match result {
            Ok(states) => states,
            Err(error) => return self.say(&format!("Error: {error}")),
        };
        for (server, state) in states {
            let name = visible(&server.name);
            match state {
                McpState::Ready { tools, .. } => {
                    let tools = match tools.len() {
                        1 => "1 tool".to_owned(),
                        count => format!("{count} tools"),
                    };
                    self.say_styled(style::MUTED, &format!("Reconnected to {name} ({tools})"));
                }
                McpState::Starting => {
                    self.say_styled(style::MUTED, &format!("{name} is still starting"));
                }
                McpState::Failed(why) => {
                    let why = visible(&why).replace('\n', "\n  ");
                    self.say(&format!("Error: could not reconnect to {name}: {why}"));
                }
            }
        }
    }

    /// `/reload`, as Scramjet's: the settings, the themes, the command sets with their commands and
    /// agents, the skills and the context files read again, and what is wrong in them said as at
    /// start.
    pub(super) fn reload(&mut self) {
        self.save_hide_thinking();
        let told = self.session.reload(&[]);
        self.discover_themes();
        self.use_theme();
        self.keybindings = keymap::load(self.session.settings.path());
        let settings = &self.session.settings;
        (self.hide_thinking).store(settings.hide_thinking_block, Ordering::Relaxed);
        super::animation::set(settings.animation);
        self.ui.markdown_reads = settings.markdown_reads;
        if let Some(screen) = &mut self.screen {
            (screen.link).reloaded(completions(&self.session.agent), &self.session.settings);
            (screen.link).models(self.session.agent.models().unwrap_or_default());
        }
        for notice in self.problem_notices().into_iter().chain(told) {
            self.ui().notice(&notice);
        }
        let done = "Reloaded settings, keybindings, themes, providers, command sets, agents, skills and context files";
        self.say_styled(style::MUTED, done);
    }

    fn compact(&mut self, focus: &str) {
        let result = self.during_turn(|agent, ui, cancel| agent.compact(focus, None, ui, cancel));
        match result {
            Ok(Some(compaction)) => {
                self.ui().compacted(&compaction, None);
                self.spaced = true;
            }
            Ok(None) => self.say("Nothing to compact: the conversation is all recent."),
            Err(AgentError::Cancelled) => self.say_styled(style::MUTED, "(cancelled)"),
            Err(error) => self.say(&format!("Error: {error}")),
        }
    }

    /// `/effort [LEVEL]`: sets the thinking level, saved as the settings' default, as Shift+Tab
    /// does; without one, the levels to pick from (on the full screen `/settings`' list).
    fn effort(&mut self, wanted: &str) {
        let agent = &self.session.agent;
        let levels = agent.effort_levels().to_vec();
        if agent.takes_no_effort() {
            return self.say(super::interactive::TAKES_NO_LEVEL);
        }
        if !agent.reasons() || levels.is_empty() {
            return self.say("Current model does not support thinking");
        }
        let named = levels.iter().map(|level| scramjet_level(level));
        let named = named.collect::<Vec<_>>().join(", ");
        if wanted.is_empty() {
            if self.screen.is_some() {
                return self.choose_thinking_level();
            }
            let current = agent.effort().map_or("the model's default", scramjet_level);
            return self.say(&format!(
                "Thinking level: {current}; {} takes {named}: /effort LEVEL",
                agent.model()
            ));
        }
        let Some(level) = card_level(wanted).filter(|&level| levels.iter().any(|l| l == level))
        else {
            return self.say(&format!(
                "Error: {} takes no thinking level {wanted}; it takes {named}",
                agent.model()
            ));
        };
        if let Err(error) = self.session.set_effort(level) {
            return self.say(&error.to_string());
        }
        self.say(&format!("Thinking level: {}", scramjet_level(level)));
    }

    /// `/theme [NAME]`: uses the theme named and saves it as the settings' `theme`; without
    /// one, the themes to pick from (on the full screen `/settings`' list).
    fn theme(&mut self, wanted: &str) {
        self.discover_themes();
        if wanted.is_empty() && self.screen.is_some() {
            return self.choose_theme();
        }
        let names = (self.themes.listed.iter()).map(|listed| listed.name.as_str());
        let names = names.collect::<Vec<_>>().join(", ");
        if wanted.is_empty() {
            let current = self.session.settings.theme_name();
            let following = match self.session.settings.theme {
                None => ", following the terminal's background",
                Some(_) => "",
            };
            return self.say(&format!(
                "Theme: {current}{following}; the themes are {names}: /theme NAME"
            ));
        }
        if self.themes.get(wanted).is_none() {
            return self.say(&format!("Error: no theme {wanted}; the themes are {names}"));
        }
        let saved = self.session.settings.set_theme(wanted);
        self.use_theme();
        if let Err(error) = saved {
            return self.say(&format!("Error: settings not saved: {error}"));
        }
        self.say(&format!("Theme: {wanted}"));
    }

    /// `!command` runs a command without a model turn; `!!command` keeps it out of the context.
    /// Returns whether there was a command to run.
    fn bang(&mut self, command: &str) -> bool {
        let Some((include, command)) = super::drive::bang(command) else {
            return false;
        };
        let result =
            self.during_turn(|agent, ui, cancel| agent.shell(command, include, ui, cancel));
        match result {
            Ok(()) => self.spaced = true,
            Err(error) => self.say(&format!("Error: {error}")),
        }
        true
    }
}

/// What `/mcp ARGUMENT` asks for, as Claude Code's `/mcp`; `None` for what it does not take.
#[derive(Debug, PartialEq)]
pub(super) enum McpCommand<'a> {
    List,
    /// With the server's name, or `None` for all.
    Reconnect(Option<&'a str>),
    Enable(Option<&'a str>),
    Disable(Option<&'a str>),
    /// With the server's name.
    Login(&'a str),
    Logout(&'a str),
}

const MCP_USAGE: &str =
    "Usage: /mcp [reconnect|enable|disable [SERVER|all] | login SERVER | logout SERVER]";

pub(super) fn mcp_command(argument: &str) -> Option<McpCommand<'_>> {
    let mut words = argument.split_whitespace();
    let Some(action) = words.next() else {
        return Some(McpCommand::List);
    };
    let target = match (words.next(), words.next()) {
        (None, _) | (Some("all"), None) => None,
        (Some(name), None) => Some(name),
        _ => return None,
    };
    Some(match (action, target) {
        ("reconnect", _) => McpCommand::Reconnect(target),
        ("enable", _) => McpCommand::Enable(target),
        ("disable", _) => McpCommand::Disable(target),
        ("login", Some(name)) => McpCommand::Login(name),
        ("logout", Some(name)) => McpCommand::Logout(name),
        _ => return None,
    })
}

const SANDBOX_USAGE: &str = "Usage: /sandbox [read-only|workspace-write|off | network on|off \
| add DIR | remove DIR], or /add-dir DIR";

/// What `/sandbox` shows: the mode, the network, what is writable and what stays read-only in it.
fn sandbox_info(agent: &Agent, allow_write: &[PathBuf]) -> String {
    let mut info = format!("{}\n\n", style::mark(style::INFO_HEADING, "Sandbox"));
    let mut rows = Vec::new();
    match agent.sandbox() {
        None => {
            info += "None: the agent's tools run with your access, the credential stores hidden \
as the hideCredentials setting says.\n";
            if agent.offline() {
                rows.push(("Network:", "off".to_owned()));
            }
        }
        Some(sandbox) => {
            let network = if sandbox.network { "on" } else { "off" };
            rows.push(("Mode:", sandbox.mode.name().to_owned()));
            rows.push(("Network:", network.to_owned()));
        }
    }
    rows.extend(sandbox_paths(agent, allow_write));
    if agent.sandbox().is_none() && !rows.is_empty() {
        info += "\n";
    }
    for (label, value) in rows {
        info += &format!("{} {value}\n", style::mark(style::MUTED, label));
    }
    if let Some(note) = unconfined_note(agent) {
        info += &format!("\n{note}\n");
    }
    info + &format!("\n{SANDBOX_USAGE}")
}

/// What `/sandbox`'s list says under its mode: what is writable, what stays read-only in it,
/// and what is hidden from the agent's tools.
pub(super) fn sandbox_summary(agent: &Agent, allow_write: &[PathBuf]) -> String {
    (sandbox_paths(agent, allow_write).into_iter())
        .map(|(label, value)| format!("{label} {value}."))
        .chain(unconfined_note(agent))
        .collect::<Vec<_>>()
        .join(" ")
}

/// On Windows without a sandbox, that commands are not kept to what the settings hide as the
/// file tools are.
fn unconfined_note(agent: &Agent) -> Option<String> {
    let reads = agent.reads();
    (cfg!(windows) && agent.sandbox().is_none() && (reads.reach.kept() || !reads.deny.is_empty()))
        .then(|| {
            "Commands are not kept to what is hidden: Windows cannot hide files from them; only \
read, grep and find are."
                .to_owned()
        })
}

/// The sandbox's paths, labeled: writable, granted but gone, and read-only in the writable ones; then what the settings hide from the agent's tools and re-open, with
/// or without a sandbox.
fn sandbox_paths(agent: &Agent, allow_write: &[PathBuf]) -> Vec<(&'static str, String)> {
    let root = agent.root();
    let project = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_owned());
    let from_settings: Vec<PathBuf> = (allow_write.iter())
        .filter_map(|path| std::fs::canonicalize(path).ok())
        .collect();
    let listed = |paths: &[PathBuf]| match paths.is_empty() {
        true => "none".to_owned(),
        false => (paths.iter())
            .map(|path| match path {
                path if *path == project => format!("{} (the project)", path.display()),
                path if from_settings.contains(path) => {
                    format!("{} (allowWrite)", path.display())
                }
                path => path.display().to_string(),
            })
            .collect::<Vec<_>>()
            .join(", "),
    };
    let mut rows = Vec::new();
    if let Some(sandbox) = agent.sandbox() {
        let writable = sandbox.writable_roots(root);
        rows.push(("Writable:", listed(&writable)));
        let missing: Vec<_> = (sandbox.writable.iter())
            .filter(|path| !path.is_dir())
            .cloned()
            .collect();
        if !missing.is_empty() {
            rows.push(("Granted, gone:", listed(&missing)));
        }
        let mut kept = sandbox.protected_paths(root);
        if sandbox.read_only_project(root).is_some()
            && (writable.iter()).any(|path| project.starts_with(path) && *path != project)
        {
            kept.insert(0, project.clone());
        }
        if !kept.is_empty() {
            rows.push(("Read-only in them:", listed(&kept)));
        }
    } else if agent.reads().reach.kept() && !agent.writable().is_empty() {
        rows.push(("Also writable:", listed(agent.writable())));
    }
    let reads = agent.reads();
    if !reads.deny.is_empty() {
        rows.push(("Hidden:", listed(&reads.deny)));
    }
    let reach = match reads.reach {
        _ if cfg!(windows) && reads.reach.kept() => Some(
            "the project, the writable directories and what Scramjet gives the agent to read; \
the rest of home and the other profiles hidden (blockReadsOutsideWorkingDirectories)",
        ),
        Reach::Everything => None,
        Reach::Project => Some(
            "the project, the writable directories and what Scramjet gives the agent to read; \
the rest of home and the mounted drives hidden (blockReadsOutsideWorkingDirectories)",
        ),
        Reach::Minimal => Some(
            "the system's directories, the project, the writable directories and what Scramjet \
gives the agent to read; the rest hidden (blockReadsOutsideWorkingDirectories: \"minimal\")",
        ),
    };
    if let Some(reach) = reach {
        rows.push(("Reach:", reach.to_owned()));
    }
    if !reads.allow.is_empty() && (reads.reach.kept() || !reads.deny.is_empty()) {
        rows.push(("Re-opened:", listed(&reads.allow)));
    }
    rows
}

/// `/session`: the session's name, file and id, its messages, token usage and cost over the
/// current conversation (subagents' too, in the cost), as Scramjet's `/session` shows them. Ends
/// with a newline.
fn session_info(agent: &Agent) -> String {
    let stats = agent.stats();
    let row =
        |label: &str, value: String| format!("{} {value}\n", style::mark(style::MUTED, label));
    let heading = |text: &str| format!("{}\n", style::mark(style::INFO_HEADING, text));
    let mut info = heading("Session Info") + "\n";
    if let Some(name) = agent.session_name() {
        info += &row("Name:", name.to_owned());
    }
    // Scramjet's says `In-memory`.
    let file = match agent.session_saved() {
        true => agent.session_path().display().to_string(),
        false => "not saved (--no-session)".to_owned(),
    };
    info += &row("File:", file);
    info += &row("ID:", agent.session_id());
    if let Some(sandbox) = agent.sandbox() {
        let network = match sandbox.network {
            true => "network on",
            false => "no network",
        };
        info += &row("Sandbox:", format!("{}, {network}", sandbox.mode.name()));
    } else if agent.offline() {
        info += &row("Sandbox:", "none, no network".to_owned());
    }
    info += "\n";
    info += &heading("Messages");
    info += &row("User:", stats.user.to_string());
    info += &row("Assistant:", stats.assistant.to_string());
    info += &row("Tool Calls:", stats.tool_calls.to_string());
    info += &row("Tool Results:", stats.tool_results.to_string());
    info += &row("Total:", stats.total.to_string());
    info += "\n";
    info += &heading("Tokens");
    let tokens = stats.tokens;
    info += &row("Input:", grouped(tokens.input));
    info += &row("Output:", grouped(tokens.output));
    if tokens.cache_read > 0 {
        info += &row("Cache Read:", grouped(tokens.cache_read));
    }
    if tokens.cache_write > 0 {
        info += &row("Cache Write:", grouped(tokens.cache_write));
    }
    let total = tokens.input + tokens.output + tokens.cache_read + tokens.cache_write;
    info += &row("Total:", grouped(total));
    if let Some(spent) = terminal::spent(tokens.cost, tokens.unpriced) {
        info += "\n";
        info += &heading("Cost");
        info += &row("Total:", spent);
    }
    let now = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH))
        .map_or(0, |since| since.as_millis() as u64);
    let quotas = scramjet::agent::quota::read();
    if let Some(quota) = super::usage::status_quota(&quotas, agent.model(), now) {
        info += "\n";
        info += &quota;
    }
    info
}

/// The path a command's argument starts with, as Scramjet reads one: up to the first space, or
/// within quotes; `None` when there is none.
fn path_argument(argument: &str) -> Option<&str> {
    let quote = argument.chars().next().filter(|c| matches!(c, '"' | '\''));
    let path = match quote {
        Some(quote) => argument[1..].split_once(quote)?.0,
        None => argument.split_whitespace().next()?,
    };
    Some(path).filter(|path| !path.is_empty())
}

/// Writes `agent`'s current branch to `path`, relative to `directory`: to a path ending in
/// `.jsonl` as a session file of its own, else as a web page, by default named for the session,
/// as Scramjet names it. Returns where, or none before any conversation.
pub(super) fn export_branch(
    agent: &Agent,
    path: Option<&str>,
    directory: &Path,
) -> Result<Option<PathBuf>, AgentError> {
    if agent.conversation().is_empty() {
        return Ok(None);
    }
    let id = agent.session_id();
    let path = match path {
        Some(path) => directory.join(path),
        None => directory.join(format!("scramjet-session-{id}.html")),
    };
    let path = std::path::absolute(path)?;
    if path.to_string_lossy().ends_with(".jsonl") {
        agent.export_session(&path)?;
    } else {
        let tools = agent.tool_definitions();
        let setup = export::Setup {
            instructions: &agent.instructions(),
            tools: &tools,
        };
        let page = export::page(&agent.branch()?, &id, Some(setup));
        scramjet::os::write_private(&path, page.as_bytes())?;
    }
    Ok(Some(scramjet::os::canonicalize(&path).unwrap_or(path)))
}

/// A count with thousands separators, as Scramjet's `toLocaleString` writes it.
pub(super) fn grouped(count: u64) -> String {
    let digits = count.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

#[cfg(test)]
mod tests;
