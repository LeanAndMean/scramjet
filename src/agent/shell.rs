//! The `!` and `!!` commands the user runs without a model turn.
use super::tools::{self, Output};
use super::{Agent, AgentError, AgentUi, Ending, FAILED, TYPED, UserCommand};
use serde_json::json;
use std::sync::atomic::AtomicBool;

/// A `!` or `!!` command the user ran, which `Agent::add_shell` adds to the conversation: run
/// while a turn runs, it waits for the turn to end, as Scramjet keeps it from coming between a
/// tool call and its result.
pub struct Shell {
    command: String,
    /// Added to the conversation (`!`), or only shown (`!!`).
    include: bool,
    ran: Result<tools::Ran, String>,
}

impl Shell {
    /// Runs `command` in the user's shell (`tools::run_user_command`) in `root` until it ends or `cancel` is set; `progress` receives
    /// the end of its output as it grows.
    pub fn run(
        root: &std::path::Path,
        command: &str,
        include: bool,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(&str),
    ) -> Self {
        Self {
            command: command.to_owned(),
            include,
            ran: tools::run_user_command(root, command, cancel, progress),
        }
    }

    /// How it ran, as its block shows it, live and on a resume: from the text kept for it.
    pub fn shown(&self) -> UserCommand {
        match &self.ran {
            Ok(ran) if self.include => {
                let failed = ran.tool_output().failed;
                UserCommand::included(&self.command, &ran.message(&self.command), failed)
            }
            Ok(ran) => {
                let shown = ran.tool_output();
                UserCommand::excluded(&self.command, &shown.text, shown.failed)
            }
            Err(error) => UserCommand::new(
                &self.command,
                self.include,
                "",
                Ending::Failed(error.clone()),
            ),
        }
    }
}

impl Agent {
    /// A `!` or `!!` command the user runs without a model turn: `include` adds it to the
    /// conversation as a user message, as Scramjet's `!` does, and `!!` leaves it out.
    pub fn shell(
        &mut self,
        command: &str,
        include: bool,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Result<(), AgentError> {
        ui.command_started(command, include);
        let shell = Shell::run(&self.config.root, command, include, cancel, &mut |output| {
            ui.tool_output(output)
        });
        self.add_shell(shell, ui)
    }

    /// Shows how `shell`, run apart from the agent, ended, and adds it to the conversation as
    /// `shell` says: for the model (`!`), or only to be shown again on a resume (`!!`).
    pub fn add_shell(&mut self, shell: Shell, ui: &mut dyn AgentUi) -> Result<(), AgentError> {
        ui.command_result(&shell.shown());
        let Ok(ran) = &shell.ran else {
            return Ok(());
        };
        let Output { text, failed, .. } = ran.tool_output();
        let prompt = format!("!{}", shell.command);
        let mut item = match shell.include {
            true => json!({"role":"user","content":ran.message(&shell.command),TYPED:prompt}),
            false => json!({"type":"bang_excluded","command":shell.command,"output":text}),
        };
        if failed {
            item[FAILED] = json!(true);
        }
        self.add(item)?;
        if shell.include {
            self.prompts.push(prompt);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
