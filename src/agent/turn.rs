//! A turn: model requests and tool calls from a prompt to the final answer, the messages
//! queued during it, and the command it runs: its status checks and what follows it.
use super::calls::Calls;
use super::request::Replying;
use super::{
    Agent, AgentError, AgentUi, AutoCompaction, CONTEXT, Completed, MAX_STEPS, PROBE, PRODUCER,
    Routing, Source, Step, Suggested, TIMING, TYPED, USAGE, autonomy, message_text, status,
    suggest,
};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

/// How often in a turn a local runtime is asked for a model's window before it is left as is.
const RUNTIME_WINDOW_TRIES: u8 = 3;

/// What a local runtime said of a model's window.
pub(super) enum RuntimeWindow {
    Read(u64),
    /// Not said this turn (Ollama, until the model loads) after `tries`; `last` is what it said
    /// before.
    Unread {
        tries: u8,
        last: Option<u64>,
    },
}

/// A turn's prompt, and where the conversation was before it.
pub(super) struct Unanswered {
    parent: Option<usize>,
    /// Its place in the conversation.
    at: usize,
    typed: String,
    attached: Option<super::Attached>,
}

/// What a paused turn left running, shown in a thread of its own (`Agent::show_paused`).
pub struct ShownPaused {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<(Option<Calls>, Option<Replying>)>,
}

impl Agent {
    /// Runs one user prompt to completion: model requests and tool calls until a final answer.
    /// As Scramjet does, the conversation is compacted before the prompt and after the reply if
    /// its context passed the model's window minus the settings' reserve. A request that fails
    /// because its input exceeded the window is compacted and sent again, once per turn. Neither
    /// happens with automatic compaction off.
    /// When `ui` asks for a pause, the turn returns `AgentError::Paused` for `resume_turn`.
    pub fn turn(
        &mut self,
        prompt: &str,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Result<(), AgentError> {
        self.session_start_hooks(ui, cancel)?;
        let Some(told) = self.prompt_hooks(prompt, ui, cancel) else {
            return Ok(());
        };
        (self.stop_blocks, self.stop_active) = (0, false);
        self.follow_runtime(ui, true, cancel);
        self.compaction_failed = None;
        self.compact_before_prompt(ui, cancel)?;
        self.completed = None;
        self.suggestion = suggest::Pending::Nothing;
        self.retrieved.clear();
        self.unanswered = None;
        let parent = self.session.leaf();
        let attached = self.attached.clone();
        // With files the text starts with them, so it is a reply even after a `/`, as in Scramjet.
        let (message, typed) = match self.attached.take() {
            Some(files) => {
                self.lifecycle.prompted(status::Prompt::Reply);
                (files.message(prompt), files.typed(prompt))
            }
            None => {
                let Some(message) = self.user_message(prompt, ui, cancel) else {
                    return Ok(());
                };
                if message.get(TYPED).is_some() {
                    ui.command_sent(prompt, message["content"].as_str().unwrap_or_default());
                }
                (message, prompt.to_owned())
            }
        };
        self.add_shown(message, ui)?;
        self.add_hook_context(told)?;
        self.unanswered = Some(Unanswered {
            parent,
            at: self.conversation.len() - 1,
            typed: prompt.to_owned(),
            attached,
        });
        self.save_command()?;
        self.say_saving(ui);
        self.prompts.push(typed);
        self.resume_turn(ui, cancel)
    }

    /// Takes the last turn's prompt out of the conversation, returning it as typed (its files
    /// sent again with the next prompt), when the turn stopped before any reply: nothing the
    /// model is sent follows the prompt. As Claude Code does on Escape before a reply, from 2.1.83. The turn
    /// stays in the session as a branch left, as `/tree` leaves one.
    pub fn take_back(&mut self) -> Result<Option<String>, AgentError> {
        let Some(unanswered) = self.unanswered.take() else {
            return Ok(None);
        };
        let after = self
            .conversation
            .get(unanswered.at + 1..)
            .unwrap_or_default();
        if after.iter().any(super::sent) {
            return Ok(None);
        }
        self.conversation = self.session.move_to(unanswered.parent)?;
        self.usage.context_tokens = self.session.context_tokens();
        self.autopilot = self.session.autopilot().unwrap_or(self.autopilot);
        self.restore_command();
        self.interrupted = None;
        self.prompts.pop();
        self.attached = unanswered.attached;
        Ok(Some(unanswered.typed))
    }

    /// The message `prompt` sends, typed or queued during a turn, starting the command it names
    /// as Scramjet's input handling does: a command or skill prompt sends its expansion, and the
    /// prompt as typed is kept for recall and display; one of Claude Code's commands is sent as
    /// a skill is, starting no command. A skill or Claude Code command whose file cannot be read
    /// now is said so, and the prompt sent as typed, as Pi does. `None` when one of Claude
    /// Code's commands is not sent, as one of its shell commands failed or was denied.
    fn user_message(
        &mut self,
        prompt: &str,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Option<Value> {
        self.commands.refresh(prompt);
        let command = (self.commands.named(prompt)).map(|command| command.name.clone());
        let claude = (command.is_none())
            .then(|| self.claude_commands.named(prompt))
            .flatten()
            .map(|command| command.name.clone());
        let claude = claude.or_else(|| {
            let skill = self.skills.named(prompt).filter(|skill| skill.claude)?;
            command.is_none().then(|| format!("skill:{}", skill.name))
        });
        let skill = command.is_none().then(|| {
            let variables = self.claude_variables();
            (self.claude_commands.expand(prompt, &variables))
                .or_else(|| self.skills.expand(prompt, &variables))
        });
        let skill = skill.flatten();
        self.lifecycle.prompted(match (&command, &skill) {
            (Some(name), _) => status::Prompt::Command(name),
            (None, None) if prompt.starts_with('/') => status::Prompt::Unknown,
            _ => status::Prompt::Reply,
        });
        let sent = match self.commands.expand(prompt) {
            Some(sent) => Some(sent),
            None => match skill {
                Some(Ok(sent)) => Some(sent),
                Some(Err(error)) => {
                    ui.notice(&error);
                    None
                }
                None => None,
            },
        };
        let sent = match (sent, claude) {
            (Some(sent), Some(name)) => match self.run_shell_commands(&name, sent, ui, cancel) {
                Ok(sent) => Some(sent),
                Err(error) => {
                    ui.notice(&error);
                    return None;
                }
            },
            (sent, _) => sent,
        };
        Some(match sent {
            Some(sent) => json!({"role":"user","content":sent,TYPED:prompt}),
            None => json!({"role":"user","content":prompt}),
        })
    }

    /// Shows on `ui`, from a thread of its own, what the paused turn left running (its calls or
    /// its streaming reply) while the session does something else, until `take_paused`; `None`
    /// when nothing runs. Their questions to the user and their ends wait for `resume_turn`.
    pub fn show_paused(&mut self, mut ui: Box<dyn AgentUi + Send>) -> Option<ShownPaused> {
        let (mut calls, mut replying) = (self.calls.take(), self.replying.take());
        if calls.is_none() && replying.is_none() {
            return None;
        }
        let retries = self.config.retries.attempts;
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let thread = std::thread::spawn(move || {
            if let Some(batch) = calls.as_mut().and_then(Calls::running) {
                batch.pump(&mut *ui, &stopped);
            }
            if let Some(replying) = &mut replying {
                replying.pump(&mut *ui, retries, &stopped);
            }
            (calls, replying)
        });
        Some(ShownPaused { stop, thread })
    }

    /// Takes back what `show_paused` showed, for `resume_turn`.
    pub fn take_paused(&mut self, shown: ShownPaused) {
        shown.stop.store(true, Ordering::Relaxed);
        let (calls, replying) = (shown.thread.join()).unwrap_or_else(|panic| {
            std::panic::resume_unwind(panic);
        });
        (self.calls, self.replying) = (calls, replying);
    }

    /// Goes on with the turn that `turn` or this returned `AgentError::Paused` from: with the
    /// calls the pause left running, else from its next request.
    pub fn resume_turn(
        &mut self,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Result<(), AgentError> {
        let mut ran = self.run(ui, cancel);
        // A command's reply that ends without a report gets a status check.
        loop {
            self.say_saving(ui);
            match ran {
                Err(AgentError::Paused) => return Err(AgentError::Paused),
                Err(error) => {
                    match &error {
                        AgentError::Cancelled => self.interrupt_hooks(),
                        error => self.stop_failure_hooks(error, ui, cancel),
                    }
                    self.suggestion = suggest::Pending::Nothing;
                    self.interrupted = self.lifecycle.interrupted();
                    self.save_command()?;
                    // After the command's state, which `/tree` takes as the state there.
                    let stopped = match &error {
                        AgentError::Cancelled => json!({"type":"turn_stopped"}),
                        error => json!({"type":"turn_stopped","error":error.to_string()}),
                    };
                    // Not saving it leaves the error to report as it is.
                    let _ = self.add(stopped);
                    return Err(error);
                }
                Ok(()) => {}
            }
            let mut ended = self.lifecycle.turn_ended(&self.commands, self.autopilot);
            if let status::Ended::Probe(_) = ended
                && !self.offers(status::NAME)
                && let Some(name) = self.lifecycle.active().map(str::to_owned)
            {
                self.lifecycle.wait();
                ended = status::Ended::Notice(format!(
                    "/{name} is waiting for you: {} is not among this run's tools, so it cannot \
finish and is not checked on. Reply to continue.",
                    status::NAME
                ));
            }
            self.save_command()?;
            match ended {
                status::Ended::Probe(check) => {
                    self.add(json!({"role":"user","content":check,PROBE:true}))?;
                    ran = self.run(ui, cancel);
                }
                status::Ended::Completed(completed) => {
                    self.completed = Some(completed);
                    return Ok(());
                }
                status::Ended::Notice(notice) => {
                    ui.notice(&notice);
                    return Ok(());
                }
                status::Ended::Nothing => return Ok(()),
            }
        }
    }

    /// The command the last turn reported completed, for `route`.
    pub fn take_completed(&mut self) -> Option<Completed> {
        self.completed.take()
    }

    /// What to tell the user, once the turn's stop is shown, of the command the turn left
    /// waiting when it failed or was cancelled.
    pub fn take_interrupted(&mut self) -> Option<String> {
        self.interrupted.take()
    }

    /// The steps the agent suggested in the last turn, which ended as a turn ends without a
    /// command, for the user to choose from.
    pub fn take_suggestion(&mut self) -> Option<Suggested> {
        match std::mem::take(&mut self.suggestion) {
            suggest::Pending::Steps(suggested) => Some(suggested),
            _ => None,
        }
    }

    /// The next step of a completed command, from its `next:` policy and the `autonomy.yaml`
    /// edges; `interactive` when the user can choose from a list, `autopilot` when the
    /// recommended command runs unless the user chooses otherwise (usually `self.autopilot()`).
    /// What is said about the `autonomy.yaml` files is said once, until it changes, as in
    /// Scramjet.
    pub fn route(&mut self, completed: &Completed, interactive: bool, autopilot: bool) -> Routing {
        let mut edges =
            autonomy::Edges::load(self.autonomy.as_deref(), &self.config.root, &self.commands);
        if edges.diagnostics == self.autonomy_diagnostics {
            edges.diagnostics.clear();
        } else {
            self.autonomy_diagnostics = edges.diagnostics.clone();
        }
        status::route(completed, &self.commands, &edges, interactive, autopilot)
    }

    /// Adds Scramjet's record of the next step chosen from `steps` from the command `source`
    /// (`None`: the list was dismissed), `recommended` selected at first, to the conversation,
    /// as Scramjet invokes its harness tool: a call the model never made and its result, which
    /// the model sees. Returns the record as the result has it.
    pub fn record_next_step(
        &mut self,
        source: Source,
        steps: &[Step],
        recommended: Option<usize>,
        chosen: Option<usize>,
    ) -> Result<String, AgentError> {
        let record = status::record(source, steps, chosen);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let call_id = format!("harness-tool-{nanos}");
        let mut arguments = status::record_arguments(source, steps, recommended, chosen);
        self.next_session = None;
        // A fresh session's name is taken now, so that the record names its file.
        if chosen.is_some_and(|at| steps[at].fresh()) {
            let directory = self.session_directory();
            let from = self.session.path();
            if let Ok(next) = super::Session::continuing(directory, &self.config.root, from) {
                arguments["nextSession"] = json!(
                    std::path::absolute(next.path()).unwrap_or_else(|_| next.path().to_owned())
                );
                self.next_session = Some(next);
            }
        }
        let arguments = arguments.to_string();
        self.add(
            json!({"type":"function_call","call_id":call_id,"name":status::RECORD,
            "arguments":arguments}),
        )?;
        self.add(json!({"type":"function_call_output","call_id":call_id,"output":record}))?;
        Ok(record)
    }

    /// Puts back the window the current model's runtime said last, over the saved one that
    /// reading the providers again takes.
    pub(super) fn keep_runtime_window(&mut self) {
        if self.info.runtime.is_none() {
            return;
        }
        let window = match self.runtime_windows.get(&self.config.model) {
            Some(RuntimeWindow::Read(window)) => Some(*window),
            Some(RuntimeWindow::Unread { last, .. }) => *last,
            None => None,
        };
        if let Some(window) = window {
            self.info.window = Some(window);
        }
    }

    /// Takes the window the current model's local runtime serves it with now, in place of the
    /// one saved when it was checked: Ollama picks one when it loads the model (by the GPU's
    /// memory, or `OLLAMA_CONTEXT_LENGTH`) and cuts a longer prompt silently, and llama.cpp and
    /// vLLM take theirs from their flags. Read `again` at each turn's start, as the model may
    /// have been loaded again with another window since (an Ollama model not loaded is loaded to
    /// read it, until `cancel`). Said when it changes.
    fn follow_runtime(&mut self, ui: &mut dyn AgentUi, again: bool, cancel: &AtomicBool) {
        self.keep_runtime_window();
        let (Some(runtime), Some(route)) = (self.info.runtime, &self.info.route) else {
            return;
        };
        let model = self.config.model.clone();
        let (last, tries) = match self.runtime_windows.get(&model) {
            Some(RuntimeWindow::Read(_)) if !again => return,
            Some(RuntimeWindow::Read(window)) => (Some(*window), 0),
            Some(RuntimeWindow::Unread { tries, .. })
                if !again && *tries >= RUNTIME_WINDOW_TRIES =>
            {
                return;
            }
            Some(RuntimeWindow::Unread { tries, last }) => (*last, if again { 0 } else { *tries }),
            None => (None, 0),
        };
        let scheme = if route.tls { "https" } else { "http" };
        let base = format!("{scheme}://{}{}", route.authority, route.path);
        let url = base.strip_suffix("/v1").unwrap_or(&base);
        let key = (route.headers.iter())
            .find(|(name, _)| name.eq_ignore_ascii_case("authorization"))
            .and_then(|(_, value)| value.strip_prefix("Bearer "));
        let Some(window) = super::local::window_now(url, key, &self.info.id, cancel) else {
            let tries = tries + 1;
            (self.runtime_windows).insert(model, RuntimeWindow::Unread { tries, last });
            return;
        };
        self.runtime_windows
            .insert(model, RuntimeWindow::Read(window));
        if self.info.window == Some(window) {
            return;
        }
        let before = match (last, self.info.window) {
            (Some(last), _) => format!("not the {last} it had"),
            (None, Some(saved)) => format!("not the {saved} saved for it"),
            (None, None) => "which was not saved for it".to_owned(),
        };
        let cut = match runtime {
            super::local::Runtime::Ollama => "; Ollama cuts a longer prompt without saying so",
            _ => "",
        };
        ui.notice(&format!(
            "{} serves {} with a {window}-token window, {before}: compaction follows the \
             runtime{cut} (/login → Local models checks it again and saves it)",
            runtime.name(),
            self.info.id
        ));
        self.info.window = Some(window);
    }

    /// Model requests and tool calls until a final answer. As in Pi, messages the user sends
    /// meanwhile go to the model before its next request, and those queued for the end keep
    /// the turn going when it would end.
    fn run(&mut self, ui: &mut dyn AgentUi, cancel: &AtomicBool) -> Result<(), AgentError> {
        let mut overflow_recovered = false;
        let mut past_window_said = false;
        for _ in 0..MAX_STEPS {
            // The calls a pause left running come first.
            if let Some(calls) = self.calls.take()
                && self.after_calls(calls, ui, cancel)?
            {
                return Ok(());
            }
            // As is a request a pause left streaming.
            let replying = match self.replying.take() {
                Some(replying) => replying,
                None => {
                    if cancel.load(Ordering::Relaxed) {
                        return Err(AgentError::Cancelled);
                    }
                    let steering = ui.steering();
                    self.add_queued(steering, ui, cancel)?;
                    if let Some(level) = ui.effort() {
                        self.set_effort(level)?;
                    }
                    if ui.pause() {
                        return Err(AgentError::Paused);
                    }
                    self.settle_mcp(ui, cancel)?;
                    self.follow_runtime(ui, false, cancel);
                    self.compact_within_turn(ui, cancel)?;
                    self.session_start_hooks(ui, cancel)?;
                    if let Some(most) = self.max_turns.filter(|most| self.turns_made >= *most) {
                        return Err(AgentError::MaxTurns(most));
                    }
                    self.keep_to_budget(ui)?;
                    self.turns_made += 1;
                    let parts = self.instruction_parts();
                    let mut request = self.request_with(&parts);
                    self.fit_for_runtime(&mut request, &mut past_window_said, ui);
                    let tools = request.get("tools").cloned().unwrap_or(json!([]));
                    self.sent = Some((parts, tools));
                    self.start_reply(request)?
                }
            };
            let model = replying.model.clone();
            let reply = match self.wait_reply(replying, ui, cancel) {
                Ok(reply) => reply,
                Err(AgentError::ContextOverflow(message)) if !self.config.compacting.automatic => {
                    return Err(AgentError::ContextOverflow(format!(
                        "{message} (automatic compaction is off: /compact, or turn it on in \
/settings)"
                    )));
                }
                Err(AgentError::ContextOverflow(message)) if !overflow_recovered => {
                    overflow_recovered = true;
                    let compacted = match self.auto_compact(AutoCompaction::Overflow, ui, cancel) {
                        // As Claude Code, the overflow is what the turn ends on.
                        Err(AgentError::CompactionFailed(error))
                            if matches!(*error, AgentError::Hook(_)) =>
                        {
                            return Err(AgentError::ContextOverflow(format!(
                                "{message} ({error})"
                            )));
                        }
                        compacted => compacted?,
                    };
                    if !compacted {
                        return Err(AgentError::ContextOverflow(format!(
                            "{message} (nothing is old enough to compact)"
                        )));
                    }
                    continue;
                }
                Err(AgentError::ContextOverflow(message)) => {
                    return Err(AgentError::ContextOverflow(format!(
                        "{message} (again after compacting once; reduce the context or switch \
to a larger-context model)"
                    )));
                }
                Err(error) => return Err(error),
            };
            self.usage.context_tokens = reply.usage.as_ref().and_then(|usage| usage.total_tokens);
            let mut calls = Vec::new();
            let last = reply.items.len().saturating_sub(1);
            let saved = saved_usage(&reply);
            let timing = reply.timing.as_ref().map(saved_timing);
            let unspoken = status::unspoken_answer(&reply.items);
            for (index, mut item) in reply.items.into_iter().enumerate() {
                if let Some(object) = item.as_object_mut() {
                    object.insert(PRODUCER.into(), json!(model));
                    if let Some(tokens) = self.usage.context_tokens.filter(|_| index == last) {
                        object.insert(CONTEXT.into(), json!(tokens));
                    }
                    if let Some(usage) = saved.as_ref().filter(|_| index == last) {
                        object.insert(USAGE.into(), usage.clone());
                    }
                    if let Some(timing) = timing.as_ref().filter(|_| index == last) {
                        object.insert(TIMING.into(), timing.clone());
                    }
                }
                match item["type"].as_str() {
                    Some("message") => ui.assistant(&message_text(&item)),
                    Some("function_call") => calls.push(item.clone()),
                    _ => {}
                }
                self.add_shown(item, ui)?;
            }
            if let Some(answer) = &unspoken {
                ui.assistant(answer);
            }
            self.say_saving(ui);
            ui.usage(
                self.session_tokens(),
                self.context_tokens(),
                self.output_rate(),
            );
            if let Some(message) = reply.incomplete {
                return Err(AgentError::OutputLimit(message));
            }
            self.follow_runtime(ui, false, cancel);
            if calls.is_empty() {
                self.compact_when_full(ui, cancel)?;
                if self.continue_queued(ui, cancel)? || self.stop_hooks_go_on(ui, cancel)? {
                    continue;
                }
                return Ok(());
            }
            self.stop_blocks = 0;
            let calls = self.start_calls(calls, ui);
            if self.after_calls(calls, ui, cancel)? {
                return Ok(());
            }
        }
        Err(AgentError::TooManySteps)
    }

    /// Runs a reply's `calls` on, then returns whether the turn ends.
    fn after_calls(
        &mut self,
        calls: Calls,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Result<bool, AgentError> {
        let items = calls.items().to_vec();
        let ends = self.run_calls(calls, ui, cancel)?;
        // After the results, so one reply's results stay a chain (see `destination`).
        self.add_guidance(&items, ui)?;
        self.save_command()?;
        // As Claude Code's, where a tool's hook's `continue: false` ends the turn with no `Stop`
        // hooks, and what the user queued goes as the next prompt.
        if self.hook_stop.take().is_some() {
            self.compact_when_full(ui, cancel)?;
            return Ok(true);
        }
        if ends {
            self.compact_when_full(ui, cancel)?;
            return Ok(!(self.continue_queued(ui, cancel)? || self.stop_hooks_go_on(ui, cancel)?));
        }
        Ok(false)
    }

    /// Where the turn would end: adds the steering messages queued, else the follow-ups; returns
    /// whether there were any, so the turn goes on.
    fn continue_queued(
        &mut self,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Result<bool, AgentError> {
        let mut messages = ui.steering();
        if messages.is_empty() {
            messages = ui.follow_up();
        }
        self.add_queued(messages, ui, cancel)
    }

    /// Adds messages the user queued during the turn as typed prompts are added: a command
    /// starts there, replacing the one running, as in Scramjet. Returns whether any was added.
    fn add_queued(
        &mut self,
        messages: Vec<String>,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Result<bool, AgentError> {
        if messages.is_empty() {
            return Ok(false);
        }
        // The user went on, as Scramjet drops a suggestion at the user's input.
        self.suggestion = suggest::Pending::Nothing;
        let mut added = false;
        for prompt in messages {
            let Some(told) = self.prompt_hooks(&prompt, ui, cancel) else {
                continue;
            };
            let Some(message) = self.user_message(&prompt, ui, cancel) else {
                continue;
            };
            added = true;
            match message.get(TYPED) {
                Some(_) => {
                    ui.command_prompt(&prompt, message["content"].as_str().unwrap_or_default())
                }
                None => ui.user_prompt(&prompt),
            }
            self.add_shown(message, ui)?;
            self.add_hook_context(told)?;
            self.prompts.push(prompt);
        }
        self.save_command()?;
        Ok(added)
    }
}

/// A response's usage as saved with its last item (`USAGE`), as Scramjet's usage counts it:
/// input tokens neither read from the cache nor written to it, output tokens, cache reads and
/// writes, and the cost when it is known.
pub(super) fn saved_usage(reply: &super::client::Reply) -> Option<Value> {
    let usage = reply.usage.as_ref()?;
    let read = usage.cached_input_tokens.unwrap_or(0);
    let written = usage.cache_write_tokens.unwrap_or(0);
    let mut saved = json!({
        "input": usage.input_tokens.unwrap_or(0).saturating_sub(read + written),
        "output": usage.output_tokens.unwrap_or(0),
        "cache_read": read,
        "cache_write": written,
    });
    if let Some(cost) = reply.cost {
        saved["cost"] = json!(cost);
    }
    Some(saved)
}

/// A response's timing as saved with its last item (`TIMING`).
pub(super) fn saved_timing(timing: &super::client::Timing) -> Value {
    let since = |at: std::time::SystemTime| {
        (at.duration_since(std::time::UNIX_EPOCH)).map_or(0, |since| since.as_millis() as u64)
    };
    let millis = |duration: std::time::Duration| duration.as_millis() as u64;
    let mut saved = json!({
        "started": since(timing.started_at),
        "duration_ms": millis(timing.elapsed),
    });
    if let Some(headers) = timing.headers {
        saved["headers_ms"] = json!(millis(headers));
    }
    if let Some(first) = timing.first_output {
        saved["first_output_ms"] = json!(millis(first));
    }
    if !timing.failed.is_empty() {
        saved["failed"] = (timing.failed.iter())
            .map(|attempt| {
                json!({
                    "started": since(attempt.started_at),
                    "duration_ms": millis(attempt.elapsed),
                    "error": attempt.error,
                })
            })
            .collect();
    }
    saved
}

#[cfg(test)]
mod tests;
