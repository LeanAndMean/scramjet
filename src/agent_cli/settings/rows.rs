//! `/settings`' rows: their headings, labels and descriptions, the switches among them, and the
//! value each shows and steps to.
use super::*;

/// A row of `/settings`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::agent_cli) enum Row {
    ThinkingLevel,
    StartupModel,
    ThinkingBlocks,
    MarkdownReads,
    Appearance,
    Theme,
    Look,
    Banner,
    Bottom,
    Animation,
    Steering,
    FollowUp,
    DoubleEscape,
    CopyOnSelect,
    CopyMarkdown,
    WheelStep,
    RetainTranscript,
    Changelog,
    PromptHeight,
    CompletionRows,
    TerminalProgress,
    SpellCheck,
    AutoCompact,
    ResizeImages,
    BlockImages,
    TreeFilter,
    Tools,
    DefaultShell,
    Credentials,
    Sandbox,
    Autopilot,
    NextSteps,
    Publishing,
    Installed,
    ClaudeSkills,
    ClaudeCommands,
    ClaudeInstructions,
    ClaudeAgents,
    ClaudePlugins,
    ClaudeMemory,
    ClaudeHooks,
}

/// `/settings`' headings, each over its rows, in the order shown.
pub(in crate::agent_cli) const GROUPS: [(&str, &[Row]); 7] = [
    ("Model", &[Row::ThinkingLevel, Row::StartupModel]),
    (
        "Display",
        &[
            Row::ThinkingBlocks,
            Row::MarkdownReads,
            Row::Appearance,
            Row::RetainTranscript,
            Row::Changelog,
            Row::TerminalProgress,
        ],
    ),
    (
        "Input",
        &[
            Row::Steering,
            Row::FollowUp,
            Row::DoubleEscape,
            Row::CopyOnSelect,
            Row::CopyMarkdown,
            Row::WheelStep,
            Row::PromptHeight,
            Row::CompletionRows,
            Row::SpellCheck,
        ],
    ),
    (
        "Conversation",
        &[
            Row::AutoCompact,
            Row::ResizeImages,
            Row::BlockImages,
            Row::TreeFilter,
        ],
    ),
    (
        "Tools and safety",
        &[
            Row::Tools,
            Row::DefaultShell,
            Row::Credentials,
            Row::Sandbox,
        ],
    ),
    (
        "Commands and sets",
        &[
            Row::Autopilot,
            Row::NextSteps,
            Row::Publishing,
            Row::Installed,
        ],
    ),
    ("Claude Code's files", &CLAUDE_ROWS),
];

/// The rows of Display's Appearance page, each showing in its sample session as it changes.
pub(in crate::agent_cli) const APPEARANCE_ROWS: [Row; 5] = [
    Row::Theme,
    Row::Look,
    Row::Bottom,
    Row::Banner,
    Row::Animation,
];

/// A row that switches a setting on or off: its key, `parent.key` for one in an object, its
/// words for off and on, and its field.
pub(in crate::agent_cli) struct Switch {
    pub(in crate::agent_cli) row: Row,
    pub(in crate::agent_cli) key: &'static str,
    words: [&'static str; 2],
    on: fn(&Settings) -> bool,
    pub(super) field: fn(&mut Settings) -> &mut bool,
}

/// The switches of `/settings`, each read from the file, shown and saved through its entry here.
pub(in crate::agent_cli) const SWITCHES: [Switch; 17] = [
    Switch {
        row: Row::ThinkingBlocks,
        key: "hideThinkingBlock",
        words: ["shown", "hidden"],
        on: |settings| settings.hide_thinking_block,
        field: |settings| &mut settings.hide_thinking_block,
    },
    Switch {
        row: Row::CopyOnSelect,
        key: "copyOnSelect",
        words: ON_OFF,
        on: |settings| settings.copy_on_select,
        field: |settings| &mut settings.copy_on_select,
    },
    Switch {
        row: Row::CopyMarkdown,
        key: "copyMarkdown",
        words: ON_OFF,
        on: |settings| settings.copy_markdown,
        field: |settings| &mut settings.copy_markdown,
    },
    Switch {
        row: Row::ClaudeSkills,
        key: "claudeCode.skills",
        words: ON_OFF,
        on: |settings| settings.claude_code.skills,
        field: |settings| &mut settings.claude_code.skills,
    },
    Switch {
        row: Row::ClaudeCommands,
        key: "claudeCode.commands",
        words: ON_OFF,
        on: |settings| settings.claude_code.commands,
        field: |settings| &mut settings.claude_code.commands,
    },
    Switch {
        row: Row::ClaudeInstructions,
        key: "claudeCode.instructions",
        words: ON_OFF,
        on: |settings| settings.claude_code.instructions,
        field: |settings| &mut settings.claude_code.instructions,
    },
    Switch {
        row: Row::ClaudeAgents,
        key: "claudeCode.agents",
        words: ON_OFF,
        on: |settings| settings.claude_code.agents,
        field: |settings| &mut settings.claude_code.agents,
    },
    Switch {
        row: Row::ClaudePlugins,
        key: "claudeCode.plugins",
        words: ON_OFF,
        on: |settings| settings.claude_code.plugins,
        field: |settings| &mut settings.claude_code.plugins,
    },
    Switch {
        row: Row::ClaudeMemory,
        key: "claudeCode.memory",
        words: ON_OFF,
        on: |settings| settings.claude_code.memory,
        field: |settings| &mut settings.claude_code.memory,
    },
    Switch {
        row: Row::ClaudeHooks,
        key: "claudeCode.hooks",
        words: ON_OFF,
        on: |settings| settings.claude_code.hooks,
        field: |settings| &mut settings.claude_code.hooks,
    },
    Switch {
        row: Row::RetainTranscript,
        key: "retainTranscriptOnExit",
        words: ON_OFF,
        on: |settings| settings.retain_transcript,
        field: |settings| &mut settings.retain_transcript,
    },
    Switch {
        row: Row::Changelog,
        key: "collapseChangelog",
        words: ["whole", "titles"],
        on: |settings| settings.collapse_changelog,
        field: |settings| &mut settings.collapse_changelog,
    },
    Switch {
        row: Row::SpellCheck,
        key: "spellCheck",
        words: ON_OFF,
        on: |settings| settings.spell_check,
        field: |settings| &mut settings.spell_check,
    },
    Switch {
        row: Row::ResizeImages,
        key: "images.autoResize",
        words: ON_OFF,
        on: |settings| settings.resize_images,
        field: |settings| &mut settings.resize_images,
    },
    Switch {
        row: Row::BlockImages,
        key: "images.blockImages",
        words: ON_OFF,
        on: |settings| settings.block_images,
        field: |settings| &mut settings.block_images,
    },
    // Scramjet's key, over Claude Code's `terminalProgressBarEnabled`, read before.
    Switch {
        row: Row::TerminalProgress,
        key: "terminal.showTerminalProgress",
        words: ON_OFF,
        on: |settings| settings.terminal_progress,
        field: |settings| &mut settings.terminal_progress,
    },
    Switch {
        row: Row::AutoCompact,
        key: "compaction.enabled",
        words: ON_OFF,
        on: |settings| settings.compacting.automatic,
        field: |settings| &mut settings.compacting.automatic,
    },
];
const ON_OFF: [&str; 2] = ["off", "on"];

/// A row that steps through a few named values: its key, `parent.key` for one in an object, each
/// value's name in the file and words in `/settings`, in the order Enter steps through them, and
/// which of them the setting has.
pub(in crate::agent_cli) struct Choice {
    pub(super) row: Row,
    pub(super) key: &'static str,
    pub(super) names: &'static [(&'static str, &'static str)],
    at: fn(&Settings) -> usize,
    pub(super) set: fn(&mut Settings, usize),
}

impl Choice {
    /// The names the file takes, as a warning says them: `"a", "b" or "c"`.
    pub(super) fn expected(&self) -> String {
        let quoted: Vec<String> = (self.names.iter())
            .map(|(name, _)| format!("\"{name}\""))
            .collect();
        match quoted.split_last() {
            Some((last, [])) => last.clone(),
            Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
            None => String::new(),
        }
    }
}

/// The position of `value` in `all`.
fn index<T: PartialEq>(all: &[T], value: T) -> usize {
    all.iter().position(|known| *known == value).unwrap_or(0)
}

const DELIVERIES: &[(&str, &str)] = &[("all", "all at once"), ("one-at-a-time", "one at a time")];

/// The choices of `/settings`, each read from the file, shown and saved through its entry here.
pub(in crate::agent_cli) const CHOICES: [Choice; 6] = [
    Choice {
        row: Row::StartupModel,
        key: "startupModel",
        names: &[
            ("per-directory", "last chosen here"),
            ("global", "last chosen anywhere"),
        ],
        at: |settings| index(&StartupModel::ALL, settings.startup_model),
        set: |settings, at| settings.startup_model = StartupModel::ALL[at],
    },
    Choice {
        row: Row::MarkdownReads,
        key: "markdown.toolDisplay",
        names: &[("rendered", "rendered"), ("source", "source")],
        at: |settings| index(&MarkdownReads::ALL, settings.markdown_reads),
        set: |settings, at| settings.markdown_reads = MarkdownReads::ALL[at],
    },
    Choice {
        row: Row::Steering,
        key: "steeringMode",
        names: DELIVERIES,
        at: |settings| index(&Delivery::ALL, settings.steering_mode),
        set: |settings, at| settings.steering_mode = Delivery::ALL[at],
    },
    Choice {
        row: Row::FollowUp,
        key: "followUpMode",
        names: DELIVERIES,
        at: |settings| index(&Delivery::ALL, settings.follow_up_mode),
        set: |settings, at| settings.follow_up_mode = Delivery::ALL[at],
    },
    Choice {
        row: Row::DoubleEscape,
        key: "doubleEscapeAction",
        names: &[
            ("tree", "opens /tree"),
            ("fork", "opens /fork"),
            ("none", "does nothing"),
        ],
        at: |settings| index(&DoubleEscape::ALL, settings.double_escape),
        set: |settings, at| settings.double_escape = DoubleEscape::ALL[at],
    },
    Choice {
        row: Row::Credentials,
        key: "hideCredentials",
        names: &[
            ("unattended", "hidden when unattended"),
            ("always", "always hidden"),
            ("never", "never hidden"),
        ],
        at: |settings| index(&HideCredentials::ALL, settings.hide_credentials),
        set: |settings, at| settings.hide_credentials = HideCredentials::ALL[at],
    },
];

fn switch(row: Row) -> Option<&'static Switch> {
    SWITCHES.iter().find(|switch| switch.row == row)
}

/// The rows of Claude Code's files, each one of `claudeCode`'s keys.
pub(in crate::agent_cli) const CLAUDE_ROWS: [Row; 7] = [
    Row::ClaudeSkills,
    Row::ClaudeCommands,
    Row::ClaudeInstructions,
    Row::ClaudeAgents,
    Row::ClaudePlugins,
    Row::ClaudeMemory,
    Row::ClaudeHooks,
];

/// The groups `/settings` lists here: `GROUPS` without the rows for another system.
/// A value as `/settings` shows it, the recommended one marked, so a user trying others finds it.
pub(in crate::agent_cli) fn marked(value: &str, recommended: bool) -> String {
    match recommended {
        true => format!("{value} (recommended)"),
        false => value.to_owned(),
    }
}

pub(in crate::agent_cli) fn groups() -> Vec<(&'static str, Vec<Row>)> {
    let here = |row: &&Row| **row != Row::DefaultShell || cfg!(windows);
    (GROUPS.iter())
        .map(|(heading, rows)| (*heading, rows.iter().filter(here).copied().collect()))
        .filter(|(_, rows): &(_, Vec<Row>)| !rows.is_empty())
        .collect()
}

impl Row {
    pub(in crate::agent_cli) fn label(self) -> &'static str {
        match self {
            Self::ThinkingLevel => "Thinking level",
            Self::StartupModel => "Startup model",
            Self::ThinkingBlocks => "Thinking blocks",
            Self::MarkdownReads => "Markdown reads",
            Self::Appearance => "Appearance",
            Self::Theme => "Theme",
            Self::Look => "Look",
            Self::Banner => "Banner",
            Self::Bottom => "Bottom",
            Self::Animation => "Animation",
            Self::Steering => "Steering messages",
            Self::FollowUp => "Follow-up messages",
            Self::DoubleEscape => "Escape twice",
            Self::CopyOnSelect => "Copy on select",
            Self::CopyMarkdown => "Copy as markdown",
            Self::WheelStep => "Wheel scrolls",
            Self::RetainTranscript => "Retain transcript",
            Self::Changelog => "Changelog",
            Self::PromptHeight => "Prompt height",
            Self::CompletionRows => "Completion rows",
            Self::TerminalProgress => "Terminal progress",
            Self::SpellCheck => "Spelling",
            Self::AutoCompact => "Auto-compact",
            Self::ResizeImages => "Resize images",
            Self::BlockImages => "Block images",
            Self::TreeFilter => "Tree entries",
            Self::Tools => "Tools",
            Self::DefaultShell => "Shell of ! commands",
            Self::Credentials => "Credential stores",
            Self::Sandbox => "Sandbox",
            Self::Autopilot => "Autopilot",
            Self::NextSteps => "Next steps",
            Self::Publishing => "Publishing",
            Self::Installed => "Installed",
            Self::ClaudeSkills => "Skills",
            Self::ClaudeCommands => "Commands",
            Self::ClaudeInstructions => "Instructions",
            Self::ClaudeAgents => "Agents",
            Self::ClaudePlugins => "Plugins",
            Self::ClaudeMemory => "Memory",
            Self::ClaudeHooks => "Hooks",
        }
    }

    /// What the row is about, shown under the list while it is selected.
    pub(in crate::agent_cli) fn description(self) -> String {
        // Its key and what it does, after the sentence that comes first: ` Ctrl+T toggles it.`
        let then = |binding, does: &str| {
            keymap::key(binding).map_or_else(String::new, |key| format!(" {key} {does}"))
        };
        let with = |binding, words: &str| {
            keymap::key(binding).map_or_else(String::new, |key| format!("{words}{key}"))
        };
        let text = match self {
            Self::ThinkingLevel => {
                let then = then(Binding::ThinkingCycle, "cycles it.");
                return format!(
                    "How much the model reasons; also the level new sessions start at.{then}"
                );
            }
            Self::StartupModel => {
                "The model a new session starts with when Scramjet starts, unless --model names \
                 one: the one last chosen in this project (else anywhere), or anywhere."
            }
            Self::ThinkingBlocks => {
                let then = then(Binding::ThinkingToggle, "toggles it.");
                return format!("The model's reasoning in the conversation.{then}");
            }
            Self::MarkdownReads => {
                let then = then(Binding::ToolsExpand, "expands either.");
                return format!(
                    "Markdown files the agent reads: shown as documents, or as their source.{then}"
                );
            }
            Self::Appearance => {
                "The theme, the look of the conversation, the bottom, the banner and the working \
                 animation, on a page of their own that shows a sample session in each as you \
                 change it."
            }
            Self::Theme => {
                "The colors of the conversation and of everything around it. The one \
                 recommended follows the terminal's background: scramjet-dark on a dark one, \
                 scramjet-light on a light one."
            }
            Self::Look => {
                "How the conversation shows prompts, reasoning, tool calls and replies: tinted, \
                 the default and the one recommended, or panels, classic, rails, margin, cards, \
                 ribbons, outline, timeline or mono."
            }
            Self::Banner => {
                let then = then(Binding::ToolsExpand, "shows every key and what was loaded.");
                return format!(
                    "What a session shows as it starts: header, the default and the one \
                     recommended, or plain, card or logo, Scramjet's logo.{then}"
                );
            }
            Self::Bottom => {
                "How the status row, the prompt and the footer look: bar, the footer a status \
                 bar, the default and the one recommended, or pi, the original one, boxed, the \
                 prompt and dialogs in a box, or composer, on the prompt's background."
            }
            Self::Animation => {
                "What moves in the status row while the agent works: orbit, the default and the \
                 one recommended, or braille, shimmer, drop, tide, trace, sand or typing."
            }
            Self::Steering => {
                let with = with(Binding::Submit, " with ");
                return format!(
                    "Sent{with} during a turn: how many the model gets before its next request."
                );
            }
            Self::FollowUp => {
                let with = with(Binding::FollowUp, " with ");
                return format!(
                    "Sent{with} during a turn: how many the model gets when it would stop."
                );
            }
            Self::DoubleEscape => {
                return match keymap::key(Binding::Interrupt) {
                    Some(key) => format!("{key} pressed twice on an empty prompt."),
                    None => "The interrupt key pressed twice on an empty prompt; it has none now."
                        .to_owned(),
                };
            }
            Self::CopyOnSelect => {
                let with = with(Binding::Copy, " or ");
                return format!(
                    "Text selected with the mouse is copied as soon as it is selected, ready to \
                     paste anywhere (Command+V on a Mac). A right click{with} copies a selection \
                     either way."
                );
            }
            Self::CopyMarkdown => {
                "Text selected in a reply is copied as the markdown it was written in: the marks \
                 for bold, code and links within it, and those of a list, heading, code block or \
                 table selected whole. Off, it is copied as shown. Prompts and tool output are \
                 copied as shown either way."
            }
            Self::WheelStep => "The lines of the conversation a notch of the mouse wheel scrolls.",
            Self::RetainTranscript => {
                "On exit, the whole conversation, the prompt and the footer stay in the \
                 terminal's scrollback, as they were on the screen."
            }
            Self::Changelog => {
                "How What's new, at the first start after an update, and /changelog show each \
                 version: whole, or only its title line. d switches between them there."
            }
            Self::PromptHeight => {
                "The most rows the prompt's text takes, as a share of the screen's; a longer \
                 prompt scrolls within them."
            }
            Self::CompletionRows => {
                "The most entries a completion list under the prompt shows at once (commands, \
                 files, arguments)."
            }
            Self::TerminalProgress => {
                "While the agent works, the terminal's tab and taskbar show it busy (OSC 9;4); it \
                 stops while the agent waits for you. On by default in Windows Terminal, ConEmu, \
                 Ghostty 1.2+ and iTerm2 3.6.6+."
            }
            Self::SpellCheck => {
                return format!(
                    "Words in the prompt the dictionary lacks are underlined. Words of your own, \
                     one a line, go in {}, beside the settings file.",
                    crate::agent_cli::spelling::WORDS
                );
            }
            Self::AutoCompact => {
                "The conversation's older part is summarized by itself as the context nears the \
                 model's window, and after a request exceeds it. /compact works either way."
            }
            Self::ResizeImages => {
                "Images the agent reads or a prompt attaches that are larger than 2000x2000 pixels \
                 or 4.5 MB are scaled down before they are sent; else they are sent as they are."
            }
            Self::BlockImages => {
                "No image goes to any model: each is replaced by a note saying image reading is \
                 disabled."
            }
            Self::TreeFilter => {
                let there = keymap::key(Binding::TreeFilterCycleForward)
                    .map_or_else(String::new, |key| {
                        format!("; there {key} cycles through the choices")
                    });
                return format!("The entries /tree shows when it opens{there}.");
            }
            Self::Tools => {
                "The tools the agent has: the coding tools, then the harness's own. Subagents have \
                 their own."
            }
            Self::DefaultShell => {
                "The shell your ! and !! commands run in: bash (Git for Windows), PowerShell or \
                 cmd. Unset, bash when found, else PowerShell. The agent's tools are chosen in Tools."
            }
            Self::Credentials => {
                "~/.ssh, ~/.netrc and other known stores, kept from the agent's tools: in turns no one \
                 started (a next step run at once, -p), always or never. Subagents never see them."
            }
            Self::Sandbox => {
                "What the agent and its subagents can change and read, and whether their commands \
                 reach the network. Enter opens /sandbox."
            }
            Self::Autopilot => {
                "On: when a command finishes, the next step it recommends runs after a 3-second \
                 countdown, unless you choose. For this session; /autopilot switches it too."
            }
            Self::NextSteps => {
                "What follows a command that finishes and recommends a next one: continue \
                 automatically, ask you, or let autopilot decide; command sets can suggest which. \
                 Kept in the autonomy.yaml files, which Scramjet 1 reads too."
            }
            Self::Publishing => {
                "Whether the issues, pull requests and comments each set's commands publish on \
                 GitHub wait for your approval, in the project's own repository; elsewhere they \
                 always do. For all a set's commands or one, in this project or all projects, \
                 kept in the autonomy.yaml files."
            }
            Self::Installed => {
                "What this session loaded: command sets, commands, agents, skills, system prompt, \
                 context and settings files, where each comes from, and what is wrong there."
            }
            Self::ClaudeSkills => {
                "Claude Code's skills, in ~/.claude/skills and a project's .claude/skills: listed \
                 for the model and run with /skill:NAME, as Claude Code runs them. Those in \
                 .agents/skills load either way."
            }
            Self::ClaudeCommands => {
                "Claude Code's commands, in ~/.claude/commands and a project's .claude/commands: \
                 typing one sends its text, and runs the shell commands its ! lines hold."
            }
            Self::ClaudeInstructions => {
                "Claude Code's own instructions: ~/.claude/CLAUDE.md, a project's \
                 .claude/CLAUDE.md, the rules in their rules directories, the @ imports in \
                 CLAUDE.md files, and the CLAUDE.md files and rules a file worked on brings in. \
                 A project's CLAUDE.md, CLAUDE.local.md and AGENTS.md load either way."
            }
            Self::ClaudeAgents => {
                "Claude Code's agents, in ~/.claude/agents and a project's .claude/agents, as \
                 subagents the agent can give tasks to."
            }
            Self::ClaudePlugins => {
                "The plugins Claude Code's settings enable, with their commands, skills and \
                 agents. One --plugin-dir gives loads either way."
            }
            Self::ClaudeMemory => {
                "Claude Code's memory of this project, the MEMORY.md it keeps in \
                 ~/.claude/projects: given to the agent as instructions, as Claude Code loads \
                 it, and never written unless you ask."
            }
            Self::ClaudeHooks => {
                "The hooks of Claude Code's settings: ~/.claude/settings.json's run as yours, a \
                 project's .claude/settings.json and .claude/settings.local.json once you approve \
                 them in /hooks. They run as you, outside the sandbox."
            }
        };
        text.to_owned()
    }
}

impl Settings {
    /// Whether the files of `row`, one of Claude Code's, are read.
    pub(in crate::agent_cli) fn claude_code_of(&self, row: Row) -> bool {
        switch(row).is_some_and(|switch| (switch.on)(self))
    }

    /// The value `row` shows in `/settings`; the thinking level, autopilot, the next steps,
    /// publishing and what is installed are the session's, not the settings'.
    pub(in crate::agent_cli) fn shown(&self, row: Row) -> String {
        if let Some(switch) = switch(row) {
            return switch.words[usize::from((switch.on)(self))].into();
        }
        if let Some(choice) = CHOICES.iter().find(|choice| choice.row == row) {
            return choice.names[(choice.at)(self)].1.into();
        }
        match row {
            Row::ThinkingLevel
            | Row::Autopilot
            | Row::NextSteps
            | Row::Publishing
            | Row::Installed => String::new(),
            Row::Theme => self.theme_name().to_owned(),
            Row::Appearance => [
                self.theme_name(),
                self.look.name(),
                self.bottom.name(),
                self.banner.name(),
                self.animation.name(),
            ]
            .join(", "),
            Row::Look => marked(self.look.name(), self.look == Design::RECOMMENDED),
            Row::Banner => marked(self.banner.name(), self.banner == Banner::RECOMMENDED),
            Row::Bottom => marked(self.bottom.name(), self.bottom == Bottom::RECOMMENDED),
            Row::Animation => marked(
                self.animation.name(),
                self.animation == Animation::RECOMMENDED,
            ),
            Row::WheelStep => match self.layout.wheel_step {
                1 => "1 line".into(),
                lines => format!("{lines} lines"),
            },
            Row::PromptHeight => format!("{}% of the screen", self.layout.editor_share),
            Row::CompletionRows => self.layout.completion_rows.to_string(),
            Row::TreeFilter => match self.tree_filter {
                Filter::Default => "all but model changes",
                Filter::NoTools => "no tool results",
                Filter::UserOnly => "prompts only",
                Filter::Labeled => "labeled only",
                Filter::All => "everything",
            }
            .into(),
            Row::Tools => {
                let coding = (CODING_TOOLS.iter())
                    .filter(|tool| self.tools.iter().any(|known| known == *tool))
                    .copied()
                    .collect::<Vec<_>>();
                let coding = match coding.is_empty() {
                    true => "no coding tools".to_owned(),
                    false => coding.join(", "),
                };
                match self.harness_off.len() {
                    0 => coding,
                    1 => format!("{coding}; {} off", self.harness_off[0]),
                    off => format!("{coding}; {off} of the harness's tools off"),
                }
            }
            Row::DefaultShell => {
                let used = UserShell::used(self.default_shell);
                match (self.default_shell, scramjet::agent::found(used.name())) {
                    (None, _) => format!("{} (default)", used.name()),
                    (Some(_), true) => used.name().into(),
                    (Some(_), false) => format!("{} (not found)", used.name()),
                }
            }
            Row::Sandbox => crate::agent_cli::sandbox_menu::summary(
                self.sandbox.filter(|_| cfg!(unix)),
                self.sandbox_network,
                self.reach,
            ),
            _ => String::new(),
        }
    }

    /// Moves `row` to its next value, as Enter and Right in `/settings` do, or with `back` to
    /// the one before, as Left does, and saves it. Those that are not in the file, and the tools,
    /// which have a list of their own, stay.
    pub(in crate::agent_cli) fn cycle(&mut self, row: Row, back: bool) -> io::Result<()> {
        if let Some(switch) = switch(row) {
            let field = (switch.field)(self);
            *field = !*field;
            let on = *field;
            return self.save_at(switch.key, json!(on));
        }
        if let Some(choice) = CHOICES.iter().find(|choice| choice.row == row) {
            let at = (crate::agent_cli::select::stepped(
                Some((choice.at)(self)),
                choice.names.len(),
                back,
                |_| true,
            ))
            .unwrap_or(0);
            (choice.set)(self, at);
            return self.save_at(choice.key, json!(choice.names[at].0));
        }
        match row {
            Row::ThinkingLevel
            | Row::Tools
            | Row::Appearance
            | Row::Theme
            | Row::Autopilot
            | Row::NextSteps
            | Row::Publishing
            | Row::Sandbox
            | Row::Installed => Ok(()),
            Row::Look => {
                self.look = step(&Design::ALL, self.look, back);
                self.save("look", json!(self.look.name()))
            }
            Row::Banner => {
                self.banner = step(&Banner::ALL, self.banner, back);
                self.save("banner", json!(self.banner.name()))
            }
            Row::Bottom => {
                self.bottom = step(&Bottom::ALL, self.bottom, back);
                self.save("bottom", json!(self.bottom.name()))
            }
            Row::Animation => {
                self.animation = step(&Animation::ALL, self.animation, back);
                self.save("animation", json!(self.animation.name()))
            }
            Row::WheelStep | Row::PromptHeight | Row::CompletionRows => {
                let Some((_, key, _, _, values)) =
                    LAYOUT_KEYS.into_iter().find(|entry| entry.0 == row)
                else {
                    return Ok(());
                };
                let slot = self.layout.slot(row);
                // A value of the file's own, between those listed, steps to its neighbour.
                *slot = match back {
                    false => (values.iter().copied()).find(|value| value > slot),
                    true => (values.iter().copied()).rfind(|value| value < slot),
                }
                .unwrap_or(if back {
                    values[values.len() - 1]
                } else {
                    values[0]
                });
                let value = *slot;
                self.save(key, json!(value))
            }
            Row::TreeFilter => {
                self.tree_filter = step(&Filter::CYCLE, self.tree_filter, back);
                self.save("treeFilterMode", json!(self.tree_filter.setting()))
            }
            Row::DefaultShell => {
                let used = UserShell::used(self.default_shell);
                let next = step(&UserShell::ALL, used, back);
                self.default_shell = Some(next);
                self.save("defaultShell", json!(next.name()))
            }
            _ => Ok(()),
        }
    }
}

/// The value after `now` in `all`, or before it with `back`, around the ends; one not in `all`
/// steps from the first.
fn step<T: Copy + PartialEq>(all: &[T], now: T, back: bool) -> T {
    let at = all.iter().position(|&value| value == now);
    all[crate::agent_cli::select::stepped(at.or(Some(0)), all.len(), back, |_| true).unwrap_or(0)]
}
