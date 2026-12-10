//! The instructions a file the agent works on brings in, as Claude Code adds them: the rules
//! whose `paths` match it and the `CLAUDE.md` files of the directories between the project and
//! it (`instructions::guidance`).

use super::sandbox::Hidden;
use super::tools::{self, Call};
use super::{Agent, AgentError, AgentUi, FAILED, PROBE, Problem, instructions};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Stored with the message that adds them: the files whose instructions it holds, so none is
/// added twice in a conversation.
const GUIDANCE: &str = "_scramjet_guidance";

/// The tools whose file brings its instructions in, as Claude Code's Read, Edit and Write.
const TOUCHING: [&str; 3] = ["read", "write", "edit"];

/// The file `call` reads, writes or edits, resolved from `root`; `None` for another tool.
pub(super) fn touched(call: &Call, root: &Path) -> Option<PathBuf> {
    if !TOUCHING.contains(&call.name) {
        return None;
    }
    let path = call.arguments["path"].as_str()?;
    Some(tools::resolve(root, path))
}

/// The path as `loaded` holds it.
pub(super) fn real(path: &Path) -> PathBuf {
    crate::os::canonicalize(path).unwrap_or_else(|_| path.into())
}

/// The instructions the files `touched` bring in that are not in `loaded`, added to it: the
/// files, and the user message that gives them to the model.
pub(super) fn bring_in(
    root: &Path,
    touched: &[PathBuf],
    loaded: &mut Vec<PathBuf>,
    hidden: &Hidden,
    problems: &mut Vec<Problem>,
) -> Option<(Vec<PathBuf>, String)> {
    let mut files = Vec::new();
    for file in touched {
        for (path, text) in instructions::guidance(root, file, hidden, problems) {
            let path_real = real(&path);
            if !loaded.contains(&path_real) {
                loaded.push(path_real);
                files.push((path, text));
            }
        }
    }
    if files.is_empty() {
        return None;
    }
    let contents: Vec<String> = (files.iter())
        .map(|(path, text)| format!("Contents of {}:\n\n{}", path.display(), text.trim()))
        .collect();
    let note = format!(
        "<system-reminder>\n{}\n</system-reminder>",
        contents.join("\n\n")
    );
    Some((files.into_iter().map(|(path, _)| path).collect(), note))
}

/// The files `paths` as the notice names them: from `root` when inside it.
pub(super) fn shown(root: &Path, paths: &[PathBuf]) -> String {
    let shown = |path: &PathBuf| match path.strip_prefix(root) {
        Ok(inside) => inside.display().to_string(),
        Err(_) => tools::shortened(&path.display().to_string()),
    };
    paths.iter().map(shown).collect::<Vec<_>>().join(", ")
}

impl Agent {
    /// Adds, for the model's next request, the instructions the files that `calls` read, wrote or
    /// edited bring in, each file once in the conversation, the user told which.
    pub(super) fn add_guidance(
        &mut self,
        calls: &[Value],
        ui: &mut dyn AgentUi,
    ) -> Result<(), AgentError> {
        if self.config.prompt.no_context_files || !self.config.claude_code.instructions {
            return Ok(());
        }
        let succeeded = |call: &Value| {
            (self.conversation.iter().rev()).any(|item| {
                item["type"] == "function_call_output"
                    && item["call_id"] == call["call_id"]
                    && item.get(FAILED).is_none()
            })
        };
        let touched: Vec<PathBuf> = (calls.iter())
            .filter(|call| succeeded(call))
            .filter_map(|call| touched(&Call::parse(call).ok()?, &self.config.root))
            .collect();
        if touched.is_empty() {
            return Ok(());
        }
        let mut loaded: Vec<PathBuf> = (self.context_files.iter().map(|path| real(path)))
            .chain(
                (self.conversation.iter())
                    .filter_map(|item| item.get(GUIDANCE)?.as_array())
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(|path| real(Path::new(path))),
            )
            .collect();
        let hidden = self.instruction_hidden();
        let mut problems = Vec::new();
        let root = &self.config.root;
        let brought = bring_in(root, &touched, &mut loaded, &hidden, &mut problems);
        for problem in problems {
            ui.notice(&problem.to_string());
        }
        let Some((files, note)) = brought else {
            return Ok(());
        };
        ui.notice(&format!("Loaded {}", shown(root, &files)));
        let paths: Vec<String> = (files.iter())
            .map(|path| path.display().to_string())
            .collect();
        self.add(json!({"role": "user", "content": note, PROBE: true, GUIDANCE: paths}))
    }
}

#[cfg(test)]
mod tests;
