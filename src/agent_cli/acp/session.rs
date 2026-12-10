//! A session as ACP drives it: its thread, and the front end `drive::run_turn` drives.
use super::drive::Unset;
use super::updates::listed;
use super::*;

/// What a session's thread is given.
pub(super) struct Worker {
    pub(super) out: Out,
    pub(super) notices: bool,
    pub(super) compaction: bool,
    pub(super) forms: bool,
    pub(super) booleans: bool,
    pub(super) scramjet: bool,
    pub(super) terminals: Terminals,
    pub(super) client: String,
    pub(super) renamed: Renamed,
    pub(super) cancel: Arc<AtomicBool>,
    pub(super) turn: Arc<Mutex<Turn>>,
    pub(super) log: Shared,
}

impl Worker {
    pub(super) fn front(
        self,
        session: Session,
        servers: Vec<McpServer>,
        profile: Option<Profile>,
    ) -> Acp {
        let mut log = lock(&self.log);
        log.asks = session.agent.asks();
        if let Some(sandbox) = session.agent.sandbox() {
            log.sandbox = sandbox.mode.name();
        }
        drop(log);
        let ui = Updates {
            notices: self.notices,
            scramjet: self.scramjet,
            terminals: self.terminals,
            compaction: self.compaction,
            forms: self.forms,
            turn: self.turn.clone(),
            steering: session.settings.steering_mode,
            follow_up: session.settings.follow_up_mode,
            cancel: self.cancel.clone(),
            live: Mutex::new(super::super::live::Live::new(Some(self.client))),
            ..Updates::new(
                self.out,
                self.log,
                session.agent.session_id(),
                session.agent.root(),
            )
        };
        Acp {
            session,
            ui,
            cancel: self.cancel,
            turn: self.turn,
            reason: None,
            taken_back: None,
            scramjet: self.scramjet,
            renamed: self.renamed,
            booleans: self.booleans,
            models: Vec::new(),
            shown: Value::Null,
            servers,
            profile,
        }
    }
}

/// A session as ACP drives it.
pub(super) struct Acp {
    pub(super) session: Session,
    pub(super) ui: Updates,
    cancel: Arc<AtomicBool>,
    turn: Arc<Mutex<Turn>>,
    /// The stop reason of a model turn that ended without failing though it went no further:
    /// `max_tokens`, `refusal`.
    reason: Option<&'static str>,
    /// The prompt of a turn cancelled before any reply, taken out of the conversation, for the
    /// prompt's response to give back.
    taken_back: Option<String>,
    scramjet: bool,
    renamed: Renamed,
    /// The client offered `session.configOptions.boolean`.
    booleans: bool,
    /// The providers' models the `model` option lists, read again when the model is not among
    /// them.
    models: Vec<ModelOption>,
    /// The config options the client was last given.
    shown: Value,
    /// The MCP servers the client gave the session.
    servers: Vec<McpServer>,
    /// The session's profile, given or saved.
    profile: Option<Profile>,
}

/// How a prompt's turns ended.
enum Ended {
    /// ACP's stop reason, `cancelled` aside.
    Reason(&'static str),
    Failed(String),
}

impl Acp {
    /// Shows the session's current branch again, as updates, as the full screen shows a resumed
    /// session.
    pub(super) fn replay(&mut self) {
        self.ui.replaying = true;
        self.session.agent.show_conversation_entries(&mut self.ui);
        self.ui.flush();
        (self.ui.replaying, self.ui.entry) = (false, None);
        (self.ui.asked, self.ui.stopped, self.ui.thinking) = (None, None, false);
        lock(&self.ui.log).question = None;
    }

    /// `session/new`'s, `resume`'s or `load`'s result: the session, its options, and in `_meta`
    /// its file (unless the run saves none) and context files.
    pub(super) fn opened(&mut self) -> Value {
        let agent = &self.session.agent;
        let files = json!(agent.context_files());
        lock(&self.ui.log).context_files = files.clone();
        let mut meta = json!({"contextFiles": files, "sandbox": self.sandbox_state()});
        if agent.unsaved_directory().is_none() {
            meta["path"] = json!(agent.session_path());
        }
        json!({"sessionId": self.ui.session, "configOptions": self.shown,
            "_meta": {"io.github.leanandmean.scramjet": meta}})
    }

    /// `reload` in this session: the settings and what they name read again, what is wrong in
    /// them said, and the commands, options and context files listed again.
    pub(super) fn reload(&mut self) {
        let unwritable = self.session.reload(&self.servers);
        if let Some(profile) = &self.profile
            && let Err(error) = profile.confine(&mut self.session.agent, &self.session.settings)
        {
            self.ui
                .say("warning", &format!("the session's profile: {error}"));
        }
        let files = json!(self.session.agent.context_files());
        let mut log = lock(&self.ui.log);
        if log.context_files != files {
            log.context_files = files.clone();
            if self.scramjet {
                let params = json!({"sessionId": self.ui.session, "contextFiles": files});
                log.notify(&self.ui.out, CONTEXT_FILES, params);
            }
        }
        drop(log);
        let settings = &self.session.settings;
        (self.ui.steering, self.ui.follow_up) = (settings.steering_mode, settings.follow_up_mode);
        let installed = self.session.agent.installed();
        let problems = (settings.warnings.iter())
            .map(|warning| format!("settings: {warning}"))
            .chain(
                (installed.problems.iter())
                    .filter(|problem| !super::super::installed::in_plugin(problem, &installed.sets))
                    .map(|problem| problem.text.clone()),
            )
            .chain(self.session.agent.providers().problems().iter().cloned())
            .chain(unwritable);
        for problem in problems.collect::<Vec<_>>() {
            self.ui.say("warning", &problem);
        }
        self.commands();
        self.models.clear();
        self.options_changed();
    }

    /// Reads the providers again after a login or an API key for `provider` was saved or
    /// removed, as `/login` and `/logout` do.
    pub(super) fn credentials_changed(&mut self, provider: &str) {
        self.session.agent.forget_list(provider);
        self.session.agent.load_model_info();
        self.models.clear();
        self.options_changed();
    }

    /// Adds the `bash` commands that ended to the conversation, for the model (`!`) or only to
    /// be shown again (`!!`).
    pub(super) fn add_shells(&mut self, shells: Vec<Shell>) {
        for shell in shells {
            if let Err(error) = self.session.agent.add_shell(shell, &mut self.ui) {
                self.ui.say("warning", &format!("Error: {error}"));
            }
        }
    }

    /// Lists the command sets' commands, Claude Code's and the skills for the client.
    pub(super) fn commands(&mut self) {
        let agent = &self.session.agent;
        let commands = (agent.commands().list().iter())
            .filter(|command| !command.helper)
            .map(|command| {
                let name = command.listed_name();
                let mut listed = json!({"name": name, "description": command.description});
                if let Some(hint) = &command.argument_hint {
                    listed["input"] = json!({"hint": hint});
                }
                listed
            });
        let claude = super::super::interactive::claude_commands(agent).map(|command| {
            let mut listed = json!({"name": command.name, "description": command.description});
            if let Some(hint) = &command.argument_hint {
                listed["input"] = json!({"hint": hint});
            }
            listed
        });
        let skills = (agent.skills().list().iter()).map(|skill| {
            json!({"name": format!("skill:{}", skill.name), "description": skill.description})
        });
        let listed: Vec<Value> = commands.chain(claude).chain(skills).collect();
        let update =
            json!({"sessionUpdate": "available_commands_update", "availableCommands": listed});
        self.ui.update(update);
    }

    /// Runs `prompt`, or with none goes on with the turn the session holds, and the next steps
    /// that follow on their own, then the prompts sent meanwhile that the agent did not take;
    /// answers request `id`, with `result`'s fields beside the stop reason, and theirs when it
    /// ends.
    pub(super) fn run(
        &mut self,
        (id, result): (Value, Value),
        prompt: Option<String>,
        start: Start,
    ) {
        self.configure();
        let (mut prompt, mut start) = (prompt, start);
        let stopped = loop {
            self.ui.title = prompt.as_deref().and_then(|prompt| self.titles(prompt));
            let next = drive::run_turn(self, prompt.as_deref(), start);
            let stopped = self.ui.stopped.take();
            if let Some(reason) = self.reason.take() {
                // What the model finished stays shown; the reason says why it went no further.
                if let Some(Some(error)) = &stopped {
                    self.ui.say("warning", error);
                }
                break Ended::Reason(reason);
            }
            if stopped.is_some() || self.cancel.load(Ordering::Relaxed) {
                break stopped
                    .flatten()
                    .map_or(Ended::Reason("end_turn"), Ended::Failed);
            }
            if let Some((step, how)) = next {
                self.ui.user_message(&step);
                (prompt, start) = (Some(step), how);
                continue;
            }
            let mut turn = lock(&self.turn);
            let queued = turn.messages.take();
            if queued.is_empty() {
                break Ended::Reason("end_turn");
            }
            drop(turn);
            let ids = queued.iter().map(|queued| queued.id.clone()).collect();
            let text = texts(queued).join("\n\n");
            self.ui.taken(&text, ids);
            (prompt, start) = (Some(text), Start::Typed);
        };
        let mut result = result;
        if let Some(text) = self.taken_back.take() {
            result["_meta"]["io.github.leanandmean.scramjet"]["takenBack"] = json!(text);
        }
        match stopped {
            Ended::Reason(reason) => self.end_turn((&id, result), Ok(reason)),
            Ended::Failed(error) => {
                // Signed out since the turn began, or the login's renewal was refused.
                let code = match self.session.agent.login_needed() {
                    Some(_) => AUTH_REQUIRED,
                    None => INTERNAL_ERROR,
                };
                self.end_turn((&id, result), Err((code, &error)));
            }
        }
    }

    /// The title `prompt` gives the session, as `session/list` shows it, if the session has no
    /// name and no prompt yet.
    fn titles(&self, prompt: &str) -> Option<String> {
        let agent = &self.session.agent;
        if agent.session_name().is_some() || !agent.fork_prompts().ok()?.is_empty() {
            return None;
        }
        let title = prompt.lines().next()?.trim();
        (!title.is_empty()).then(|| title.to_owned())
    }

    /// Takes the config options the client set during the turn.
    fn configure(&mut self) {
        let configuring = std::mem::take(&mut lock(&self.turn).configuring);
        for configure in configuring {
            self.configure_with(configure);
        }
    }

    /// Compacts the conversation for request `id`, answered with whether there was anything to
    /// compact; then runs the prompts sent meanwhile as a turn.
    pub(super) fn compact(&mut self, id: &Value, instructions: &str) {
        let agent = &mut self.session.agent;
        let answer = match agent.compact(instructions, None, &mut self.ui, &self.cancel) {
            Ok(Some(compaction)) => {
                self.ui.compacted(&compaction, None);
                Out::response(id, json!({"compacted": true}))
            }
            Ok(None) => Out::response(id, json!({"compacted": false})),
            Err(AgentError::Cancelled) => {
                if self.ui.compacting {
                    self.ui.compaction_update("cancelled", json!({}), None);
                }
                Out::failure(id, REQUEST_CANCELLED, "cancelled")
            }
            Err(error) => {
                self.ui.compaction_failed(&error);
                Out::failure(id, INTERNAL_ERROR, &error.to_string())
            }
        };
        self.after_job(answer);
    }

    /// Moves the conversation to the entry on `line` for request `id`, with the branch left
    /// summarized when `focus` is given, as `/tree` does. Answered with whether it moved and the
    /// prompt gone back to, to edit; a question gone back to is asked again, and the answer
    /// comes when its turn ends, as a prompt's. A next-step list offered there is offered again.
    pub(super) fn navigate(&mut self, id: Value, line: usize, focus: Option<&str>) {
        let agent = &mut self.session.agent;
        let navigated = agent.navigate(line, focus, &mut self.ui, &self.cancel);
        let summarizing = self.ui.compacting;
        let branch = json!({"io.github.leanandmean.scramjet": {"branch": true}});
        let answer = match navigated {
            Ok(Navigated::AlreadyThere) => Out::response(&id, json!({"moved": false})),
            Ok(Navigated::Moved {
                prompt,
                offer,
                question,
            }) => {
                if summarizing {
                    let mut fields = json!({"_meta": branch});
                    if let Some(summary) = self.branch_summary() {
                        fields["summary"] = json!([{"type": "text", "text": summary}]);
                    }
                    let said = "Earlier branch summarized.";
                    self.ui.compaction_update("completed", fields, Some(said));
                }
                self.session_changed("✓ Navigated to selected point", Change::Kept);
                self.switched();
                let result = json!({"moved": true, "prompt": prompt});
                if question {
                    return self.run((id, result), None, Start::Typed);
                }
                return self.reopen(&id, result, offer);
            }
            Err(AgentError::Cancelled) => {
                if summarizing {
                    let fields = json!({"_meta": branch});
                    self.ui.compaction_update("cancelled", fields, None);
                }
                Out::failure(&id, REQUEST_CANCELLED, "cancelled")
            }
            Err(error) => {
                if summarizing {
                    let said = format!("Branch summary failed: {error}");
                    let fields = json!({"error": error.to_string(), "_meta": branch});
                    self.ui.compaction_update("failed", fields, Some(&said));
                }
                Out::failure(&id, code(&error), &error.to_string())
            }
        };
        self.after_job(answer);
    }

    /// The branch summary the conversation now ends with, if any.
    fn branch_summary(&self) -> Option<String> {
        let tree = self.session.agent.tree().ok()?;
        let current = tree
            .entries
            .iter()
            .find(|entry| Some(entry.line) == tree.current)?;
        match &current.item {
            TreeItem::BranchSummary(summary) => Some(summary.clone()),
            _ => None,
        }
    }

    /// After a job the client waited for: `answer`, the usage, then the prompts sent meanwhile
    /// as a turn, or the session left idle. The session is idle before `answer` goes, so the
    /// client's next request on it is not refused as during a turn.
    fn after_job(&mut self, answer: Value) {
        let mut turn = lock(&self.turn);
        let queued = match self.cancel.load(Ordering::Relaxed) {
            true => Vec::new(),
            false => turn.messages.take(),
        };
        if queued.is_empty() {
            turn.running = false;
            let waiting = std::mem::take(&mut turn.waiting);
            let shells = std::mem::take(&mut turn.shells);
            drop(turn);
            self.ui.out.send(&answer);
            self.ui.usage_of(&self.session.agent);
            self.add_shells(shells);
            self.configure();
            // Prompts the client cancelled with the job.
            for id in &waiting {
                self.ui.out.respond(id, json!({"stopReason": "cancelled"}));
            }
            return;
        }
        let first = turn.waiting.remove(0);
        drop(turn);
        self.ui.out.send(&answer);
        self.ui.usage_of(&self.session.agent);
        let ids = queued.iter().map(|queued| queued.id.clone()).collect();
        let text = texts(queued).join("\n\n");
        self.ui.taken(&text, ids);
        self.run((first, json!({})), Some(text), Start::Typed);
    }

    /// Names the session for request `id`, as `/rename`, answered with `result`, and tells the
    /// client its new title.
    fn rename(&mut self, id: &Value, name: &str, result: Value) {
        if let Err(error) = self.session.agent.set_session_name(name) {
            return self.ui.out.error(id, INTERNAL_ERROR, &error.to_string());
        }
        self.ui.out.respond(id, result);
        let now = utc_time(std::time::SystemTime::now());
        self.ui.update(
            json!({"sessionUpdate": "session_info_update", "title": name,
            "updatedAt": now}),
        );
    }

    /// Writes the current branch for request `id` as `/export` does, a relative path within the
    /// project; answered with the file written, null before any conversation.
    fn export(&mut self, id: &Value, path: Option<&str>) {
        let agent = &self.session.agent;
        match super::super::slash::export_branch(agent, path, agent.root()) {
            Ok(path) => {
                let path = path.map(|path| path.display().to_string());
                self.ui.out.respond(id, json!({"path": path}));
            }
            Err(error) => self.ui.out.error(id, INTERNAL_ERROR, &error.to_string()),
        }
    }

    /// Continues in a new session before the prompt at `line`, for request `id`, answered with
    /// the session's id and that prompt to edit; a next-step list offered there is offered again.
    pub(super) fn fork(&mut self, id: &Value, line: usize) {
        let agent = &mut self.session.agent;
        let forked = match agent.fork_index(line) {
            Ok(Some(index)) => agent.fork(index),
            Ok(None) => Ok(None),
            Err(error) => Err(error),
        };
        let answer = match forked {
            Ok(Some((prompt, offer))) => {
                drive::changed(self, "Forked to new session", Change::Kept);
                self.switched();
                let result = json!({"sessionId": self.ui.session, "prompt": prompt});
                return self.reopen(id, result, offer);
            }
            Ok(None) => {
                let message = format!("no prompt at entry {line}");
                Out::failure(id, INVALID_PARAMS, &message)
            }
            Err(error) => Out::failure(id, INTERNAL_ERROR, &error.to_string()),
        };
        self.after_job(answer);
    }

    /// After a fork or a move: the next-step list `offer` gone back to offered again, and
    /// request `id` answered with `result` once it closes; a step chosen runs first as a turn,
    /// and `result` then comes with its stop reason, as a prompt's.
    fn reopen(&mut self, id: &Value, result: Value, offer: Option<Reopened>) {
        if let Some(offer) = offer {
            drive::reopen(self, offer, None);
            if let Some((step, start)) = self.session.chosen.take() {
                self.ui.user_message(&step);
                return self.run((id.clone(), result), Some(step), start);
            }
        }
        self.after_job(Out::response(id, result));
    }

    /// Continues in a new session with the whole conversation for request `id`, named `name`
    /// when given; answered with the session's id.
    pub(super) fn branch(&mut self, id: &Value, name: &str) {
        match self.session.agent.clone_session() {
            Ok(true) => {
                drive::changed(self, "Cloned to new session", Change::Kept);
                self.switched();
                if !name.is_empty() {
                    return self.rename(id, name, json!({"sessionId": self.ui.session}));
                }
                self.ui
                    .out
                    .respond(id, json!({"sessionId": self.ui.session}));
            }
            Ok(false) => self
                .ui
                .out
                .error(id, INVALID_PARAMS, "nothing to branch yet"),
            Err(error) => self.ui.out.error(id, INTERNAL_ERROR, &error.to_string()),
        }
    }

    /// Tells the client what changed with the session: its config options and usage.
    pub(super) fn live(&self, state: State) {
        lock(&self.ui.live).record(&self.session.agent, state);
    }

    fn switched(&mut self) {
        self.options_changed();
        self.ui.usage_of(&self.session.agent);
    }

    /// Labels the entry on `line` for request `id`, or takes its label away; answered with the
    /// label given.
    fn label(&mut self, id: &Value, line: usize, label: Option<&str>) {
        match self.session.agent.set_label(line, label) {
            Ok(label) => {
                let label = label.map(|label| label.text);
                self.ui.out.respond(id, json!({"label": label}));
            }
            Err(error) => self.ui.out.error(id, code(&error), &error.to_string()),
        }
    }

    /// The session's entries as `/tree` lists them, for request `id`.
    fn tree(&mut self, id: &Value) {
        match self.session.agent.tree() {
            Ok(tree) => {
                let entries: Vec<Value> = tree.entries.iter().map(tree_entry).collect();
                let result = json!({"entries": entries, "currentId": tree.current});
                self.ui.out.respond(id, result);
            }
            Err(error) => self.ui.out.error(id, INTERNAL_ERROR, &error.to_string()),
        }
    }

    /// Makes `change`, if any, and answers with the sandbox as it is then.
    fn sandbox(&mut self, id: &Value, change: Option<sandbox::Asked>) {
        if change.is_some() && self.profile.as_ref().is_some_and(Profile::confines) {
            let message = "the session's profile sets its reach: resume it with another profile";
            return self.ui.out.error(id, INVALID_PARAMS, message);
        }
        let change = change.map(|asked| asked.change(&self.session.settings));
        let (message, warnings) = match change.map(|change| self.session.change_sandbox(change)) {
            None => (None, Vec::new()),
            Some(Ok((said, warnings))) => (Some(said), warnings),
            Some(Err(error)) => return self.ui.out.error(id, INVALID_PARAMS, &error),
        };
        let mut result = self.sandbox_state();
        result["message"] = json!(message);
        result["warnings"] = json!(warnings);
        self.ui.out.respond(id, result);
    }

    /// The session's sandbox, as `/sandbox` answers it.
    fn sandbox_state(&self) -> Value {
        let sandbox = self.session.agent.sandbox();
        lock(&self.ui.log).sandbox = sandbox.map_or(FULL_ACCESS, |sandbox| sandbox.mode.name());
        let confined = self.profile.as_ref().is_some_and(Profile::confines);
        sandbox::state(&self.session, confined)
    }

    /// Answers request `id` with the MCP servers, as `/mcp` lists them.
    fn mcp_servers(&mut self, id: &Value) {
        let servers = self.mcp_list();
        self.ui.out.respond(id, json!({"servers": servers}));
    }

    fn mcp_list(&self) -> Vec<Value> {
        let agent = &self.session.agent;
        let (running, disabled) = (agent.mcp_servers(), agent.disabled_mcp());
        (running.iter())
            .map(|(server, state)| mcp_entry(server, Some(state)))
            .chain(disabled.iter().map(|server| mcp_entry(server, None)))
            .collect()
    }

    /// `/mcp reconnect`, `enable` or `disable` for request `id`, on the server named or on all,
    /// answered with the servers then; the client's servers are not enabled or disabled, as the
    /// settings do not list them.
    pub(super) fn mcp(&mut self, id: &Value, action: McpAction, server: Option<&str>) {
        let answer = match self.mcp_change(action, server) {
            Ok(()) => Out::response(id, json!({"servers": self.mcp_list()})),
            Err(error) => Out::failure(id, INVALID_PARAMS, &error),
        };
        self.after_job(answer);
    }

    fn mcp_change(&mut self, action: McpAction, server: Option<&str>) -> Result<(), String> {
        let agent = &mut self.session.agent;
        let names = agent.mcp_names();
        if let Some(name) = server
            && !names.iter().any(|listed| listed == name)
        {
            return Err(format!("no MCP server named {name}"));
        }
        let enable = match action {
            McpAction::Reconnect => {
                if let Some(name) = server
                    && agent.mcp_disabled().iter().any(|listed| listed == name)
                {
                    return Err(format!("MCP server {name} is disabled"));
                }
                agent.reconnect_mcp(server, &mut self.ui, &self.cancel)?;
                return Ok(());
            }
            McpAction::Enable(enable) => enable,
        };
        let given = |name: &str| self.servers.iter().any(|given| given.name == name);
        if let Some(name) = server
            && given(name)
        {
            return Err(format!(
                "MCP server {name} is the client's: the settings do not list it"
            ));
        }
        let disabled = agent.mcp_disabled();
        let changed: Vec<String> = (names.into_iter())
            .filter(|listed| server.is_none_or(|name| listed == name) && !given(listed))
            .filter(|listed| disabled.contains(listed) == enable)
            .collect();
        if changed.is_empty() {
            return Ok(());
        }
        let settings = &mut self.session.settings;
        if let Err(error) = settings.set_mcp_servers_disabled(&changed, !enable) {
            self.ui
                .say("warning", &format!("Settings not saved: {error}"));
        }
        let disabled = self.session.settings.disabled_mcp_servers.clone();
        self.session.agent.set_mcp_disabled(disabled);
        Ok(())
    }

    /// Sets what `configure` names and answers its request, or says why it was not set.
    pub(super) fn configure_with(&mut self, configure: Configure) {
        let Configure { id, setting } = configure;
        let (option, value) = match setting {
            Setting::Option { option, value } => (option, value),
            Setting::Rename(name) => return self.rename(&id, &name, json!({})),
            Setting::Export(path) => return self.export(&id, path.as_deref()),
            Setting::Tree => return self.tree(&id),
            Setting::SystemPrompt => {
                let prompt = self.session.agent.system_prompt();
                return self.ui.out.respond(&id, system_prompt(&prompt));
            }
            Setting::Label(line, label) => return self.label(&id, line, label.as_deref()),
            Setting::Mcp => return self.mcp_servers(&id),
            Setting::Sandbox(change) => return self.sandbox(&id, change),
        };
        match self.set_option(&option, &value) {
            Ok(()) => {
                let shown = self.options();
                self.show(shown);
                self.ui
                    .out
                    .respond(&id, json!({"configOptions": self.shown}));
            }
            Err(error) => self.ui.out.error(&id, INVALID_PARAMS, &error),
        }
    }

    /// Sets `option` to `value` as the full screen's `/model`, Shift+Tab and `/autopilot` do,
    /// the model remembered and the level saved as the settings' default as they are there.
    fn set_option(&mut self, option: &str, value: &Value) -> Result<(), String> {
        let agent = &mut self.session.agent;
        match option {
            "model" => {
                let model = value.as_str().ok_or("model is a provider/id string")?;
                if model == agent.model() {
                    return Ok(());
                }
                let listed = |models: &[ModelOption]| {
                    (models.iter()).any(|listed| listed.reference() == model)
                };
                if !listed(&self.models) {
                    self.models = agent.model_options();
                }
                if !listed(&self.models) {
                    return Err(format!("no model {model} is offered"));
                }
                agent.set_model(model).map_err(|error| error.to_string())?;
                agent.load_model_info();
                self.ui.window = agent.context_window();
                drive::remember_model(self);
            }
            "thought_level" => {
                let level = value.as_str().ok_or("thought_level is a level's name")?;
                let current = agent.effort().unwrap_or(DEFAULT_LEVEL);
                let levels = agent.effort_levels();
                let leveled = agent.reasons() && !levels.is_empty();
                if level == current || (!leveled && level == DEFAULT_LEVEL) {
                    return Ok(());
                }
                if !agent.reasons() || !agent.effort_levels().iter().any(|known| known == level) {
                    return Err(format!("{} takes no thinking level {level}", agent.model()));
                }
                match self.session.set_effort(level) {
                    Err(Unset::Refused(error)) => return Err(error.to_string()),
                    Err(Unset::Unsaved(error)) => {
                        (self.ui).say("warning", &format!("Settings not saved: {error}"))
                    }
                    Ok(()) => {}
                }
            }
            "autopilot" => {
                let on = match value {
                    Value::Bool(on) => *on,
                    Value::String(value) if value == "on" => true,
                    Value::String(value) if value == "off" => false,
                    _ => return Err("autopilot is on or off".to_owned()),
                };
                agent.set_autopilot(on).map_err(|error| error.to_string())?;
            }
            other => return Err(format!("no config option {other}")),
        }
        Ok(())
    }

    /// The config options as they are now.
    pub(super) fn options(&mut self) -> Value {
        let agent = &mut self.session.agent;
        let current = agent.model();
        if !(self.models.iter()).any(|model| model.reference() == current) {
            self.models = agent.model_options();
        }
        config_options(agent, &self.models, self.booleans)
    }

    /// Tells the client of options that changed without its asking: the agent's
    /// `switch_scramjet_model`, a next step's model or level.
    fn options_changed(&mut self) {
        let options = self.options();
        if options != self.shown {
            self.show(options);
            let update =
                json!({"sessionUpdate": "config_option_update", "configOptions": self.shown});
            self.ui.update(update);
        }
    }

    /// Keeps `options` as those the client was given.
    pub(super) fn show(&mut self, options: Value) {
        lock(&self.ui.log).options = options.clone();
        self.shown = options;
    }

    /// The `next_step` request's parameters for `offer`.
    fn next_step_params(&self, offer: &Offer) -> Value {
        let agent = &self.session.agent;
        let steps: Vec<Value> = (offer.steps.iter())
            .map(|step| {
                json!({"message": step.message, "reason": step.reason,
                    "freshSession": step.fresh()})
            })
            .collect();
        let kind = match offer.suggestion {
            true => "suggestion",
            false => "nextStep",
        };
        let mut params = json!({
            "sessionId": self.ui.session,
            "kind": kind,
            "steps": steps,
            "recommended": offer.recommended,
            "model": agent.model(),
            "thinkingLevel": agent.effort(),
        });
        if let Some(wait) = offer.autoselect {
            params["autoselectMs"] = json!(u64::try_from(wait.as_millis()).unwrap_or(u64::MAX));
        }
        params
    }

    /// The step the client's answer to `next_step` chose, with the model, level and fresh
    /// session it changed; `None` when it cancelled or failed.
    fn picked(&self, offer: &Offer, mut message: Value) -> Option<Picked> {
        let Some(result) = message.get_mut("result").map(Value::take) else {
            let error = message["error"]["message"].as_str().unwrap_or("no reason");
            let text = format!("The client failed {NEXT_STEP}: {error}");
            self.ui.say("warning", &text);
            return None;
        };
        if result["cancelled"] == true {
            return None;
        }
        let at = (result["index"].as_u64())
            .and_then(|at| usize::try_from(at).ok())
            .filter(|at| *at < offer.steps.len());
        let Some(at) = at else {
            self.ui.refused(&result);
            return None;
        };
        let agent = &self.session.agent;
        let model = (result["model"].as_str())
            .filter(|model| *model != agent.model())
            .map(str::to_owned);
        let effort = (result["thinkingLevel"].as_str())
            .filter(|level| Some(*level) != agent.effort())
            .map(str::to_owned);
        let fresh =
            (result["freshSession"].as_bool()).filter(|_| offer.steps[at].command.is_some());
        let edit = result["edit"] == true && offer.steps[at].command.is_none();
        let routed = Routed {
            model,
            effort,
            fresh,
            edit,
        };
        Some(Picked {
            at,
            timed: false,
            routed,
        })
    }

    /// Answers request `id` with its result's fields beside the stop reason, and those
    /// of the prompts sent during its turn, the turn having ended for `ended`'s stop reason or
    /// failed with its error; cancelled, it says so.
    pub(super) fn end_turn(&mut self, id: (&Value, Value), ended: Result<&str, (i64, &str)>) {
        self.live(State::Idle);
        let mut turn = lock(&self.turn);
        turn.running = false;
        let waiting = std::mem::take(&mut turn.waiting);
        let shells = std::mem::take(&mut turn.shells);
        drop(turn);
        self.add_shells(shells);
        // Those set after the turn's last look, which no later turn would take.
        self.configure();
        let ended = match self.cancel.load(Ordering::Relaxed) {
            true => Ok("cancelled"),
            false => ended,
        };
        let mut log = lock(&self.ui.log);
        if let (true, Ok("end_turn"), Some(question)) = (self.scramjet, ended, log.question.clone())
        {
            let params = json!({"sessionId": self.ui.session, "question": question});
            log.notify(&self.ui.out, QUESTION, params);
        }
        drop(log);
        let empty = || json!({});
        let answered = std::iter::once(id).chain(waiting.iter().map(|id| (id, empty())));
        for (id, mut result) in answered {
            match ended {
                Err((code, error)) => self.ui.out.error(id, code, error),
                Ok(reason) => {
                    result["stopReason"] = json!(reason);
                    self.ui.out.respond(id, result);
                }
            }
        }
    }
}

impl Front for Acp {
    fn session(&mut self) -> &mut Session {
        &mut self.session
    }
    fn ui(&mut self) -> &mut dyn AgentUi {
        &mut self.ui
    }
    fn turn_starts(&mut self) {
        self.live(State::Running);
        self.ui.window = self.session.agent.context_window();
        self.options_changed();
    }
    fn turn(&mut self, prompt: Option<&str>) -> Result<(), AgentError> {
        let agent = &mut self.session.agent;
        let result = match prompt {
            Some(prompt) => agent.turn(prompt, &mut self.ui, &self.cancel),
            None => agent.resume_turn(&mut self.ui, &self.cancel),
        };
        self.reason = match &result {
            Err(AgentError::OutputLimit(_)) => Some("max_tokens"),
            Err(AgentError::Refusal(_)) => Some("refusal"),
            _ => None,
        };
        result
    }
    fn paused(&mut self) {
        self.configure();
    }
    fn turn_stops(&mut self, _finished: bool) {}
    fn turn_ended(&mut self) {
        self.ui.usage_of(&self.session.agent);
        self.configure();
        self.options_changed();
    }
    fn chooses(&self) -> bool {
        true
    }
    /// A client that knows Scramjet is asked with `next_step`; others are shown the list as an
    /// agent message, which a prompt answers. Until the client answers, the session is cancelled
    /// or a prompt comes; with a countdown not held, the recommended step is taken when it ends.
    fn offer(&mut self, offer: Offer) -> Option<Picked> {
        lock(&self.turn).held = false;
        let mut deadline = offer.autoselect.map(|wait| Instant::now() + wait);
        let request = match self.scramjet {
            true => {
                let params = self.next_step_params(&offer);
                lock(&self.ui.live).waiting();
                Some(lock(&self.ui.log).request(&self.ui.out, NEXT_STEP, params))
            }
            false => {
                self.ui.message(&listed(&offer));
                deadline?;
                None
            }
        };
        let answer = loop {
            let (held, configuring) = {
                let turn = lock(&self.turn);
                if self.cancel.load(Ordering::Relaxed) || !turn.messages.is_empty() {
                    break None;
                }
                (turn.held, !turn.configuring.is_empty())
            };
            if configuring {
                self.configure();
                // Autopilot turned off stops its countdown.
                if !self.session.agent.autopilot() {
                    deadline = None;
                }
            }
            if !held && deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                break Some(None);
            }
            match &request {
                Some((_, answered)) => match answered.recv_timeout(POLL) {
                    Ok(message) => break Some(Some(message)),
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break None,
                },
                None => std::thread::sleep(POLL),
            }
        };
        lock(&self.ui.live).answered();
        let mut log = lock(&self.ui.log);
        match (&request, &answer) {
            (Some((id, _)), None | Some(None)) => log.withdraw(&self.ui.out, id),
            _ => log.settled(),
        }
        drop(log);
        match answer? {
            Some(message) => self.picked(&offer, message),
            None => Some(Picked {
                at: offer.recommended?,
                timed: true,
                routed: Routed::default(),
            }),
        }
    }
    /// A text step the client chose to edit first, for the user to send.
    fn edit(&mut self, text: String) {
        self.ui.agent_message(&format!("\n\nNext: {text}"));
    }
    /// Only a client that knows the extension reads the prompt back from the response.
    fn take_back(&mut self) -> bool {
        if !self.scramjet {
            return false;
        }
        match self.session.agent.take_back() {
            Ok(Some(prompt)) => {
                self.taken_back = Some(prompt);
                true
            }
            Ok(None) => false,
            Err(error) => {
                self.ui.say("warning", &format!("Error: {error}"));
                false
            }
        }
    }
    fn say(&mut self, text: &str) {
        self.ui.say("info", text);
    }
    fn note(&mut self, text: &str) {
        self.ui.say("info", text);
    }
    fn notices(&mut self, notices: &[String]) {
        for notice in notices {
            self.ui.notice(notice);
        }
    }
    fn recorded(&mut self, record: &str) {
        self.ui.next_step(record);
    }
    /// A client that knows Scramjet follows the new session's id; others keep the thread's,
    /// and are told in it.
    fn session_changed(&mut self, message: &str, _change: Change) {
        lock(&self.ui.live).changed(&self.session.agent);
        let id = self.session.agent.session_id();
        if self.scramjet && id != self.ui.session {
            let params = json!({"sessionId": self.ui.session, "newSessionId": id});
            let method = "_io.github.leanandmean.scramjet/session_changed";
            lock(&self.ui.log).notify(&self.ui.out, method, params);
            lock(&self.renamed).insert(id.clone(), self.ui.first.clone());
            self.ui.session = id;
        }
        self.ui.tell(message);
    }
}
