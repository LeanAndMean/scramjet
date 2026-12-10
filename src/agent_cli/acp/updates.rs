//! The agent's interface in a session: `session/update` notifications to the client.
use super::*;

/// The agent's interface in a session: `session/update` notifications to the client.
pub(super) struct Updates {
    pub(super) out: Out,
    /// What the session sent, numbered and held for `state` and `events`.
    pub(super) log: Shared,
    /// The session's id at its start, and the one its updates carry.
    pub(super) first: String,
    pub(super) session: String,
    pub(super) notices: bool,
    /// The client knows Scramjet's extensions.
    pub(super) scramjet: bool,
    pub(super) terminals: Terminals,
    /// The client offered `session.compaction`.
    pub(super) compaction: bool,
    /// The client offered `elicitation.form`.
    pub(super) forms: bool,
    /// The compactions so far, which number them, and whether the last one has not ended.
    pub(super) compactions: usize,
    pub(super) compacting: bool,
    pub(super) turn: Arc<Mutex<Turn>>,
    /// `steeringMode` and `followUpMode`.
    pub(super) steering: super::super::settings::Delivery,
    pub(super) follow_up: super::super::settings::Delivery,
    /// The model responses so far, which number their messages.
    pub(super) responses: usize,
    /// Text of the current response was sent as it streamed.
    pub(super) streamed: bool,
    /// The tool calls so far, which number them.
    pub(super) calls: usize,
    /// The project directory, which relative paths in tool calls are in.
    pub(super) root: PathBuf,
    /// The call shown now, and those of the calls running together (`running_calls`) that
    /// are not, by their index, with the one shown now's (`of`).
    pub(super) call: Call,
    pub(super) together: Vec<Option<Call>>,
    pub(super) of: Option<usize>,
    pub(super) window: Option<u64>,
    /// The usage last sent, which is not sent again.
    pub(super) used: Option<Value>,
    /// How the last turn stopped before its end: cancelled (`None`), or failed with an error.
    pub(super) stopped: Option<Option<String>>,
    /// What `question` showed since the last tool call, which a permission request repeats.
    pub(super) asked: Option<String>,
    /// The session's cancellation, for what is asked without the turn's.
    pub(super) cancel: Arc<AtomicBool>,
    /// The session's branch is being shown again (`session/load`).
    pub(super) replaying: bool,
    /// A replayed tool call not sent yet, which takes its result's status and content, so
    /// that it goes as one `tool_call`.
    pub(super) held: Cell<Option<Value>>,
    /// Watched (`watch`): the replayed calls announced while they ran, which their results
    /// update rather than announce again.
    pub(super) running: HashSet<String>,
    /// Watched: the calls replayed now are still running.
    pub(super) unsettled: bool,
    /// The last replayed update was reasoning, whose response the next message is part of.
    pub(super) thinking: bool,
    /// The session file's line of the item replayed now, which its updates carry as `entryId`.
    pub(super) entry: Option<usize>,
    /// What was saved of that item's times, which its updates carry with the line.
    pub(super) times: Times,
    /// The ids given to the calls whose results are not saved yet, by the model's.
    pub(super) call_ids: HashMap<String, String>,
    /// The message that showed the prompt saved next, if one did.
    pub(super) prompt_shown: Option<String>,
    /// The requests of the queued prompts the turn took, in order, not yet shown as taken.
    pub(super) taken_ids: std::collections::VecDeque<Value>,
    /// The title the prompt saved next gives a session with no name and no prompt yet.
    pub(super) title: Option<String>,
    /// The session's live record, which keeps terminals from opening it while it is here.
    pub(super) live: Mutex<super::super::live::Live>,
}

/// A tool call as ACP shows it.
#[derive(Default)]
pub(super) struct Call {
    /// Its number among the session's calls, which its id carries.
    number: usize,
    name: String,
    /// Its arguments, and the model's id of it until it is announced; given before (`tool_input`).
    arguments: Value,
    model_id: String,
    /// What it was announced with (`title`, `kind`, `rawInput`, `locations`), which a
    /// permission request about it repeats.
    shown: Value,
}

/// Puts `fields` into `update`'s `_meta["io.github.leanandmean.scramjet"]`, beside what is there.
pub(super) fn add_meta(update: &mut Value, fields: Value) {
    let ours = &mut update["_meta"]["io.github.leanandmean.scramjet"];
    if !ours.is_object() {
        *ours = json!({});
    }
    if let (Some(ours), Value::Object(fields)) = (ours.as_object_mut(), fields) {
        ours.extend(fields);
    }
}

impl Updates {
    /// Updates of session `session`, in the project `root`, before what the client offered is
    /// known.
    pub(super) fn new(out: Out, log: Shared, session: String, root: &Path) -> Self {
        Updates {
            out,
            log,
            first: session.clone(),
            session,
            notices: false,
            scramjet: false,
            terminals: Terminals::Text,
            compaction: false,
            forms: false,
            compactions: 0,
            compacting: false,
            turn: Arc::default(),
            steering: super::super::settings::Delivery::OneAtATime,
            follow_up: super::super::settings::Delivery::OneAtATime,
            responses: 0,
            streamed: false,
            calls: 0,
            root: root.to_path_buf(),
            call: Call::default(),
            together: Vec::new(),
            of: None,
            window: None,
            used: None,
            stopped: None,
            asked: None,
            cancel: Arc::default(),
            replaying: false,
            held: Cell::new(None),
            running: HashSet::new(),
            unsettled: false,
            thinking: false,
            entry: None,
            times: Times::default(),
            call_ids: HashMap::new(),
            prompt_shown: None,
            taken_ids: Default::default(),
            title: None,
            live: Mutex::new(super::super::live::Live::new(None)),
        }
    }

    pub(super) fn update(&self, mut update: Value) {
        self.flush();
        self.stamp(&mut update);
        lock(&self.log).update(&self.out, &self.session, update);
    }
    /// A replayed message, reasoning, tool call or compaction carries its entry's line, and the
    /// times saved of it: a tool call's run (`ran`), a response's of its last item's updates.
    fn stamp(&self, update: &mut Value) {
        let kinds = [
            "user_message_chunk",
            "agent_message_chunk",
            "agent_thought_chunk",
            "tool_call",
            "compaction_update",
        ];
        if let (true, Some(line)) = (self.replaying, self.entry)
            && kinds.contains(&update["sessionUpdate"].as_str().unwrap_or(""))
        {
            let mut fields = json!({"entryId": line});
            let saved = [("response", &self.times.response), ("ran", &self.times.ran)];
            for (key, timing) in saved {
                if let Some(timing) = timing {
                    fields[key] = times(timing);
                }
            }
            add_meta(update, fields);
        }
    }
    /// Sends the replayed tool call held, if any.
    pub(super) fn flush(&self) {
        if let Some(held) = self.held.take() {
            lock(&self.log).update(&self.out, &self.session, held);
        }
    }
    /// Replayed, a message or reasoning starts a response of its own unless it follows the
    /// reasoning of its own.
    fn replayed(&mut self, thought: bool) {
        if !self.thinking {
            self.responses += 1;
        }
        self.thinking = thought;
    }
    fn chunk(&self, kind: &str, text: &str) {
        self.update(self.chunked(kind, text));
    }
    fn chunked(&self, kind: &str, text: &str) -> Value {
        let id = format!("response-{}", self.responses);
        let content = json!({"type": "text", "text": text});
        json!({"sessionUpdate": kind, "messageId": id, "content": content})
    }
    pub(super) fn agent_message(&self, text: &str) {
        self.chunk("agent_message_chunk", text);
    }
    pub(super) fn user_message(&mut self, text: &str) {
        self.responses += 1;
        self.prompt_shown = Some(format!("response-{}", self.responses));
        self.chunk("user_message_chunk", text);
    }
    /// The queued prompts the turn took, kept to be shown as they are added (`take_queued`).
    fn taking(&mut self, taken: Vec<Queued>) -> Vec<String> {
        self.taken_ids
            .extend(taken.iter().map(|queued| queued.id.clone()));
        texts(taken)
    }
    /// The queued prompt the turn adds now, `text`, shown where it goes in.
    fn take_queued(&mut self, text: &str) {
        if let Some(id) = self.taken_ids.pop_front() {
            self.taken(text, vec![id]);
        }
    }
    /// The prompts of requests `ids`, sent during a turn and given to the agent as `text`: a
    /// client that knows Scramjet is told where they go into the conversation; others showed
    /// them when they sent them.
    pub(super) fn taken(&mut self, text: &str, ids: Vec<Value>) {
        if !self.scramjet {
            return;
        }
        self.responses += 1;
        self.prompt_shown = Some(format!("response-{}", self.responses));
        let mut update = self.chunked("user_message_chunk", text);
        add_meta(&mut update, json!({"promptIds": ids}));
        self.update(update);
    }
    /// What the command or skill `typed` sent in its place, as a message of its own.
    fn expansion(&mut self, typed: &str, sent: &str) {
        self.responses += 1;
        self.prompt_shown = Some(format!("response-{}", self.responses));
        let mut update = self.chunked("user_message_chunk", sent);
        update["_meta"] = json!({"io.github.leanandmean.scramjet": {"expands": typed}});
        self.update(update);
    }
    /// The compaction under way, or a new one, has `status`, with `fields` beside it; without
    /// `session.compaction` an ended one is said in `said`, as an agent message of its own.
    pub(super) fn compaction_update(&mut self, status: &str, fields: Value, said: Option<&str>) {
        if !self.compacting {
            self.compactions += 1;
        }
        self.compacting = status == "in_progress";
        let id = format!("compaction-{}", self.compactions);
        if !self.compaction {
            if let Some(said) = said {
                let content = json!({"type": "text", "text": said});
                let update = json!({"sessionUpdate": "agent_message_chunk", "messageId": id,
                    "content": content});
                self.update(update);
            }
            return;
        }
        let mut update =
            json!({"sessionUpdate": "compaction_update", "compactionId": id, "status": status});
        if let (Some(update), Some(fields)) = (update.as_object_mut(), fields.as_object()) {
            update.extend(fields.clone());
        }
        self.update(update);
    }
    fn call_id(&self) -> String {
        format!("call-{}", self.call.number)
    }
    /// The call shown now runs a command, which this client shows as a terminal.
    fn terminal(&self) -> bool {
        self.terminals == Terminals::Meta && kind(&self.call.name) == "execute"
    }
    /// The call shown now runs a command, whose output this client reads from `rawOutput`.
    fn raw_terminal(&self) -> bool {
        self.terminals == Terminals::Raw && kind(&self.call.name) == "execute"
    }
    /// The terminal's whole text as `output`: the progress is the end of the output so far,
    /// so each one clears the screen and its scrollback first.
    fn terminal_output(&self, output: &str) -> Value {
        let data = format!("\x1b[H\x1b[2J\x1b[3J{output}");
        json!({"_meta": {"terminal_output": {"terminal_id": self.call_id(), "data": data}}})
    }
    fn call_update(&self, fields: Value) {
        let mut held = self.held.take();
        if let (Some(held), Value::Object(fields)) = (&mut held, &fields) {
            for (key, value) in fields {
                match key.as_str() {
                    "_meta" => add_meta(held, value["io.github.leanandmean.scramjet"].clone()),
                    _ => held[key] = value.clone(),
                }
            }
        }
        if held.is_some() {
            return self.held.set(held);
        }
        let mut update = json!({"sessionUpdate": "tool_call_update", "toolCallId": self.call_id()});
        if let (Some(update), Some(fields)) = (update.as_object_mut(), fields.as_object()) {
            update.extend(fields.clone());
        }
        self.update(update);
    }
    /// `agent`'s window and usage, as `usage_update` sends it.
    pub(super) fn usage_of(&mut self, agent: &scramjet::agent::Agent) {
        self.window = agent.context_window();
        let usage = (
            agent.session_tokens(),
            agent.context_tokens(),
            agent.output_rate(),
        );
        self.usage_update(usage);
    }
    /// The session's tokens, its context and the model's output rate, with the tokens and the
    /// rate in `_meta`; not sent again unchanged.
    fn usage_update(&mut self, (tokens, context, rate): (Tokens, Option<u64>, Option<f64>)) {
        let (Some(used), Some(size)) = (context, self.window) else {
            return;
        };
        let cost = json!({"amount": tokens.cost, "currency": "USD"});
        let mut update =
            json!({"sessionUpdate": "usage_update", "used": used, "size": size, "cost": cost});
        let mut meta = json!({"tokens": {"input": tokens.input, "output": tokens.output,
            "cacheRead": tokens.cache_read, "cacheWrite": tokens.cache_write},
            "unpriced": tokens.unpriced});
        if let Some(rate) = rate {
            meta["outputRate"] = json!(rate);
        }
        add_meta(&mut update, meta);
        if self.used.as_ref() == Some(&update) {
            return;
        }
        self.used = Some(update.clone());
        lock(&self.log).usage = json!({"used": used, "size": size, "cost": update["cost"]});
        self.update(update);
    }
    /// Where the tool call announced last reads or changes files, as absolute paths.
    fn locations(&self) -> Vec<Value> {
        let Call {
            name, arguments, ..
        } = &self.call;
        let path = match (name.as_str(), arguments["path"].as_str()) {
            ("read" | "edit" | "write", Some(path)) => self.path(path),
            _ => return Vec::new(),
        };
        let mut location = json!({"path": path});
        // ACP's lines count from 0, as Zed reads them; `read`'s offset from 1.
        if let (Some(offset), "read") = (arguments["offset"].as_u64(), name.as_str()) {
            location["line"] = json!(offset.saturating_sub(1));
        }
        vec![location]
    }
    /// `path` as the tools resolve it: a leading `~` is the home directory.
    fn path(&self, path: &str) -> PathBuf {
        match scramjet::os::after_tilde(path).zip(std::env::home_dir()) {
            Some((rest, home)) => home.join(rest),
            None => self.root.join(path),
        }
    }
    /// What the edit or write shown now changed, as ACP's diffs: for an edit the text each
    /// replacement replaced, for a write that made its file (`detail`) its content.
    fn diffs(&self, detail: Option<&ToolDetail>) -> Vec<Value> {
        let Call {
            name, arguments, ..
        } = &self.call;
        let Some(path) = arguments["path"].as_str().map(|path| self.path(path)) else {
            return Vec::new();
        };
        match (name.as_str(), detail) {
            ("edit", _) => {}
            (
                "write",
                Some(ToolDetail::Written {
                    content,
                    created: true,
                    ..
                }),
            ) => {
                return vec![
                    json!({"type": "diff", "path": path, "oldText": null, "newText": content}),
                ];
            }
            _ => return Vec::new(),
        }
        let parsed;
        let mut edits: Vec<&Value> = match &arguments["edits"] {
            Value::Array(edits) => edits.iter().collect(),
            Value::String(text) => {
                parsed = serde_json::from_str::<Value>(text).ok();
                (parsed.as_ref().and_then(Value::as_array))
                    .map_or_else(Vec::new, |edits| edits.iter().collect())
            }
            _ => Vec::new(),
        };
        edits.push(arguments);
        (edits.into_iter())
            .filter_map(|edit| Some((edit["oldText"].as_str()?, edit["newText"].as_str()?)))
            .map(|(old, new)| json!({"type": "diff", "path": path, "oldText": old, "newText": new}))
            .collect()
    }
    /// A notice that matters, as an agent message of its own without `session.notices`.
    pub(super) fn tell(&mut self, text: &str) {
        if self.notices {
            return self.say("info", text);
        }
        self.message(text);
    }
    /// An agent message of its own.
    pub(super) fn message(&mut self, text: &str) {
        self.responses += 1;
        self.agent_message(text);
    }
    /// The client's result for request `method`; `None` once `cancel` is set, or when the
    /// client answered with an error, which a notice says.
    fn ask(&self, method: &str, params: Value, cancel: &AtomicBool) -> Option<Value> {
        let (id, answered) = lock(&self.log).request(&self.out, method, params);
        lock(&self.live).waiting();
        let answer = self.answer(method, &id, &answered, cancel);
        lock(&self.live).answered();
        if answer.is_some() {
            lock(&self.log).settled();
        }
        answer
    }
    /// `ask`'s wait for the answer to request `id`.
    fn answer(
        &self,
        method: &str,
        id: &Value,
        answered: &mpsc::Receiver<Value>,
        cancel: &AtomicBool,
    ) -> Option<Value> {
        loop {
            match answered.recv_timeout(POLL) {
                Ok(mut message) => match message.get_mut("result") {
                    Some(result) => return Some(result.take()),
                    None => {
                        lock(&self.log).settled();
                        let error = message["error"]["message"].as_str().unwrap_or("no reason");
                        self.say("warning", &format!("The client failed {method}: {error}"));
                        return None;
                    }
                },
                Err(mpsc::RecvTimeoutError::Timeout) if !cancel.load(Ordering::Relaxed) => {}
                Err(_) => {
                    lock(&self.log).withdraw(&self.out, id);
                    return None;
                }
            }
        }
    }
    /// Asks the client's permission for the tool call announced last, `text` shown with it;
    /// the index of the option of `options` (id, name, kind, description) chosen, `None` when
    /// cancelled or answered with one not offered.
    fn permission(
        &mut self,
        text: &str,
        options: &[(&str, &str, &str, Option<&str>)],
        cancel: &AtomicBool,
    ) -> Option<usize> {
        let mut content =
            vec![json!({"type": "content", "content": {"type": "text", "text": text}})];
        // The request's content replaces the call's, which holds its terminal.
        if self.terminal() {
            content.insert(0, json!({"type": "terminal", "terminalId": self.call_id()}));
        }
        let offered: Vec<Value> = (options.iter())
            .map(|(id, name, kind, description)| {
                let mut option = json!({"optionId": id, "name": name, "kind": kind});
                if let Some(description) = description {
                    add_meta(&mut option, json!({"description": description}));
                }
                option
            })
            .collect();
        let mut call = match &self.call.shown {
            Value::Object(_) => self.call.shown.clone(),
            _ => json!({}),
        };
        call["toolCallId"] = json!(self.call_id());
        call["content"] = json!(content);
        let params = json!({"sessionId": self.session, "toolCall": call, "options": offered});
        let outcome = self.ask("session/request_permission", params, cancel)?;
        let outcome = &outcome["outcome"];
        if outcome["outcome"] != "selected" {
            return None;
        }
        let chosen = (options.iter()).position(|(id, ..)| outcome["optionId"] == *id);
        if chosen.is_none() {
            self.say(
                "warning",
                &format!(
                    "Denied: the client chose {}, which was not offered",
                    outcome["optionId"]
                ),
            );
        }
        chosen
    }
    /// The text a request about the tool call announced last shows: what `question` showed
    /// with `title` above it, else `title`.
    fn asking(&mut self, title: &str) -> String {
        lock(&self.log).question = None;
        match self.asked.take() {
            Some(shown) => format!("{title}\n\n{shown}"),
            None => title.to_owned(),
        }
    }
    /// The answer the client's form gives for `property`, asked with what `question` showed;
    /// `None` when declined or cancelled.
    fn elicit(&mut self, title: &str, property: Value) -> Option<Value> {
        let properties = json!({"answer": property});
        Some(self.form(title, properties, &["answer"])?["answer"].take())
    }
    /// A form with `properties`, of which `required` must be given; what the client accepted.
    fn form(&mut self, title: &str, properties: Value, required: &[&str]) -> Option<Value> {
        lock(&self.log).question = None;
        let message = self.asked.take().unwrap_or_else(|| title.to_owned());
        let schema = json!({"type": "object", "properties": properties, "required": required});
        let params = json!({
            "sessionId": self.session,
            "toolCallId": self.call_id(),
            "mode": "form",
            "message": message,
            "requestedSchema": schema,
        });
        let mut result = self.ask("elicitation/create", params, &self.cancel.clone())?;
        match result["action"] == "accept" {
            true => Some(result["content"].take()),
            false => None,
        }
    }
    /// Without forms: `title` and `options` said after the question, for the next prompt to
    /// answer.
    fn unanswered(&mut self, title: &str, options: &[Choice]) -> Option<usize> {
        let labels: Vec<String> = (options.iter())
            .map(|option| format!("- {}", option.label))
            .collect();
        self.asked = None;
        self.agent_message(&format!(
            "\n\n{title} Reply with one of:\n{}",
            labels.join("\n")
        ));
        None
    }
    /// The option a form's `answer` gave: a value of `options`, or for a yes-or-no question
    /// (`confirm`) a boolean, `true` the first.
    fn chosen(&self, answer: &Value, options: &[Choice], confirm: bool) -> Option<usize> {
        let chosen = match (confirm, answer) {
            (true, Value::Bool(yes)) => Some(if *yes { 0 } else { 1 }),
            (true, _) => None,
            (false, answer) => (options.iter()).position(|option| *answer == option.value.as_str()),
        };
        if chosen.is_none() {
            self.refused(answer);
        }
        chosen
    }
    pub(super) fn refused(&self, answer: &Value) {
        self.say(
            "warning",
            &format!("Cancelled: the client answered {answer}, which was not asked"),
        );
    }
    /// What the full screen's working line says now, for a client that knows the extension.
    fn status(&self, state: &str, text: &str, delay: Option<Duration>) {
        if !self.scramjet || self.replaying {
            return;
        }
        let mut params = json!({"sessionId": self.session, "state": state, "text": text});
        if let Some(delay) = delay {
            params["delayMs"] = json!(delay.as_millis() as u64);
        }
        lock(&self.log).notify(&self.out, STATUS, params);
    }
    pub(super) fn say(&self, severity: &str, text: &str) {
        match self.notices {
            true => {
                self.update(json!({"sessionUpdate": "notice", "severity": severity, "title": text}))
            }
            false => eprintln!("scramjet: {text}"),
        }
    }
}

/// A form's string property with an option per value of `options`, the recommended one the default.
fn one_of(title: &str, options: &[Choice], recommended: Option<usize>) -> Value {
    let one_of: Vec<Value> = (options.iter())
        .map(|option| {
            let mut one = json!({"const": option.value, "title": option.label});
            if let Some(description) = &option.description {
                one["description"] = json!(description);
            }
            one
        })
        .collect();
    let mut property = json!({"type": "string", "title": title, "oneOf": one_of});
    if let Some(option) = recommended.and_then(|index| options.get(index)) {
        property["default"] = json!(option.value);
    }
    property
}

/// A form's boolean property, `true` for yes.
fn yes_or_no(title: &str, recommended: Option<usize>) -> Value {
    let mut property = json!({"type": "boolean", "title": title});
    if let Some(recommended) = recommended {
        property["default"] = json!(recommended == 0);
    }
    property
}

/// `offer` as text, for a client that does not know `next_step`.
pub(super) fn listed(offer: &Offer) -> String {
    let mut lines = vec![format!("{}:", offer.title)];
    for (at, step) in offer.steps.iter().enumerate() {
        let recommended = match offer.recommended == Some(at) {
            true => " (recommended)",
            false => "",
        };
        let reason = match step.description() {
            reason if reason.is_empty() => reason,
            reason => format!(" — {reason}"),
        };
        lines.push(format!(
            "- {}{}{recommended}{reason}",
            step.label(),
            step.fresh_mark()
        ));
    }
    lines.push(match offer.autoselect {
        Some(wait) => format!(
            "\nThe recommended step runs in {} s unless you send a prompt.",
            wait.as_secs()
        ),
        None => "\nSend one to run it.".to_owned(),
    });
    lines.join("\n")
}

/// The ACP kind of the tool `name`.
/// A command's output for a client that shows it from `rawOutput`, without the text content it
/// would show as the call's summary in place of the command.
fn raw_output(output: &str) -> Value {
    json!({"content": [], "rawOutput": {"formatted_output": output}})
}

fn kind(name: &str) -> &'static str {
    match name {
        "read" => "read",
        "edit" | "write" => "edit",
        "grep" | "find" | "ls" => "search",
        "bash" | "powershell" | "cmd" => "execute",
        _ => "other",
    }
}

impl AgentUi for Updates {
    fn waiting(&mut self, purpose: Purpose) {
        let state = match purpose {
            Purpose::Reply => "waiting",
            Purpose::Compaction(_) => "compacting",
            Purpose::BranchSummary => "summarizing",
            Purpose::GoalCheck => "checking",
        };
        self.status(state, super::super::terminal::waiting_for(purpose), None);
        match purpose {
            Purpose::Reply => {
                self.responses += 1;
                self.streamed = false;
            }
            // A compaction may ask for two summaries.
            Purpose::Compaction(_) if !self.compacting => {
                self.compaction_update("in_progress", json!({}), None);
            }
            Purpose::BranchSummary if !self.compacting => {
                let branch = json!({"io.github.leanandmean.scramjet": {"branch": true}});
                self.compaction_update("in_progress", json!({"_meta": branch}), None);
            }
            _ => {}
        }
    }
    fn progress(&mut self, update: &StreamProgress) {
        match update {
            StreamProgress::Text(text) => {
                self.streamed = true;
                self.agent_message(text);
            }
            StreamProgress::Reasoning(text) => {
                if self.replaying {
                    self.replayed(true);
                }
                self.chunk("agent_thought_chunk", text)
            }
            StreamProgress::Call(name) => {
                self.status("preparing", &format!("Preparing {name}"), None)
            }
        }
    }
    fn retrying(&mut self, error: &str, attempt: u32, retries: u32, delay: Duration) {
        let seconds = delay.as_secs_f64().ceil();
        let text = format!("Retrying ({attempt}/{retries}) in {seconds} s: {error}");
        self.say("warning", &text);
        let shown = format!(
            "{} {seconds}s",
            super::super::terminal::retrying(attempt, retries)
        );
        self.status("retrying", &shown, Some(delay));
    }
    fn cooling(&mut self, delay: Duration) {
        let seconds = delay.as_secs_f64().ceil();
        let text = format!("{} {seconds}s", super::super::terminal::COOLING);
        self.say("info", &text);
        self.status("cooling", &text, Some(delay));
    }
    fn assistant(&mut self, text: &str) {
        if self.replaying {
            self.replayed(false);
        }
        if !self.streamed && !text.is_empty() {
            self.agent_message(text);
        }
        self.streamed = false;
    }
    fn tool_call(&mut self, name: &str, summary: &str, _compact: Option<&CompactRead>) {
        self.calls += 1;
        self.asked = None;
        let model_id = std::mem::take(&mut self.call.model_id);
        self.call = Call {
            number: self.calls,
            name: name.to_owned(),
            arguments: std::mem::take(&mut self.call.arguments),
            ..Call::default()
        };
        if !self.replaying && !model_id.is_empty() {
            self.call_ids.insert(model_id, self.call_id());
        }
        let title = match summary.trim() {
            "" => name,
            summary => summary,
        };
        let mut update = json!({
            "sessionUpdate": "tool_call",
            "toolCallId": self.call_id(),
            "title": title,
            "name": name,
            "kind": kind(name),
            "status": "pending",
        });
        if !self.call.arguments.is_null() {
            update["rawInput"] = self.call.arguments.clone();
        }
        let locations = self.locations();
        if !locations.is_empty() {
            update["locations"] = json!(locations);
        }
        if self.terminal() {
            let id = self.call_id();
            update["content"] = json!([{"type": "terminal", "terminalId": id}]);
            update["_meta"] = json!({"terminal_info": {"terminal_id": id, "cwd": self.root}});
        }
        self.call.shown = json!({});
        for key in ["title", "kind", "rawInput", "locations"] {
            if let Some(value) = update.get(key) {
                self.call.shown[key] = value.clone();
            }
        }
        if self.replaying {
            self.thinking = false;
            self.flush();
            self.stamp(&mut update);
            let id = self.call_id();
            if self.running.contains(&id) {
                update["sessionUpdate"] = json!("tool_call_update");
            }
            if self.unsettled {
                update["status"] = json!("in_progress");
                self.running.insert(id);
            } else {
                self.running.remove(&id);
            }
            if !self.terminal() {
                return self.held.set(Some(update));
            }
        }
        self.update(update);
    }
    fn running_calls(&mut self, count: usize) -> bool {
        self.together = (0..count).map(|_| None).collect();
        self.of = None;
        true
    }
    fn of_call(&mut self, index: Option<usize>) {
        if let Some(shown) = self.of.take() {
            self.together[shown] = Some(std::mem::take(&mut self.call));
        }
        if let Some(index) = index {
            self.call = self.together[index].take().unwrap_or_default();
            self.of = Some(index);
        }
    }
    fn tool_input(&mut self, call_id: &str, arguments: &Value) {
        self.call.model_id = call_id.to_owned();
        self.call.arguments = arguments.clone();
    }
    fn entry(&mut self, line: Option<usize>, times: Times) {
        (self.entry, self.times) = (line, times);
    }
    /// Names the update that showed what was saved, for a client that knows the extension.
    fn saved(&mut self, saved: scramjet::agent::Saved, line: usize) {
        use scramjet::agent::Saved as Kept;
        let prompt = self.prompt_shown.take();
        if let (Kept::Prompt | Kept::Command, Some(title)) = (&saved, self.title.take()) {
            let now = utc_time(std::time::SystemTime::now());
            self.update(
                json!({"sessionUpdate": "session_info_update", "title": title, "updatedAt": now}),
            );
        }
        if !self.scramjet || self.replaying {
            return;
        }
        let response = format!("response-{}", self.responses);
        let compaction = format!("compaction-{}", self.compactions);
        let (kind, shown) = match saved {
            Kept::Prompt => ("prompt", prompt.map(|id| ("messageId", id))),
            Kept::Command => ("command", prompt.map(|id| ("messageId", id))),
            Kept::Reply => ("reply", Some(("messageId", response))),
            Kept::Reasoning => ("reasoning", Some(("messageId", response))),
            Kept::ToolResult(id) => {
                let shown = self.call_ids.remove(id);
                ("toolResult", shown.map(|id| ("toolCallId", id)))
            }
            Kept::Compaction if self.compaction => {
                ("compaction", Some(("compactionId", compaction)))
            }
            Kept::Compaction => ("compaction", Some(("messageId", compaction))),
        };
        let mut params = json!({"sessionId": self.session, "entryId": line, "kind": kind});
        if let Some((field, id)) = shown {
            params[field] = json!(id);
        }
        lock(&self.log).notify(&self.out, ENTRY, params);
    }
    fn tool_running(&mut self, _since: Instant) {
        self.call_update(json!({"status": "in_progress"}));
    }
    fn tool_output(&mut self, output: &str) {
        if self.terminal() {
            return self.call_update(self.terminal_output(output));
        }
        if self.raw_terminal() {
            return self.call_update(raw_output(output));
        }
        let content = json!([{"type": "content", "content": {"type": "text", "text": output}}]);
        self.call_update(json!({"content": content}));
    }
    /// A line per child as the content, for clients that read no `_meta`.
    fn subagents(&mut self, children: &Children) {
        let text = super::super::children::activity(children, 1000).join("\n");
        let content = json!([{"type": "content", "content": {"type": "text", "text": text}}]);
        let meta = json!({"io.github.leanandmean.scramjet": {"children": children}});
        self.call_update(json!({"content": content, "_meta": meta}));
    }
    fn tool_result(
        &mut self,
        _name: &str,
        output: &str,
        detail: Option<&ToolDetail>,
        failed: bool,
    ) {
        if self.terminal() {
            let mut update = self.terminal_output(output);
            update["status"] = json!(if failed { "failed" } else { "completed" });
            update["_meta"]["terminal_exit"] =
                json!({"terminal_id": self.call_id(), "exit_code": null, "signal": null});
            return self.call_update(update);
        }
        if self.raw_terminal() {
            let mut update = raw_output(output);
            update["status"] = json!(if failed { "failed" } else { "completed" });
            return self.call_update(update);
        }
        let text = match detail {
            Some(ToolDetail::Diff(diff)) if !failed => format!("```diff\n{diff}\n```"),
            _ => output.to_owned(),
        };
        let diffs = if failed {
            Vec::new()
        } else {
            self.diffs(detail)
        };
        // Other clients draw ACP's diffs, and would show the fenced one beside them again.
        let mut content = match self.scramjet || diffs.is_empty() {
            true => vec![json!({"type": "content", "content": {"type": "text", "text": text}})],
            false => Vec::new(),
        };
        content.extend(diffs);
        let status = match failed {
            true => "failed",
            false => "completed",
        };
        let mut update = json!({"status": status, "content": content});
        if let Some(ToolDetail::Subagents(children)) = detail {
            update["_meta"] = json!({"io.github.leanandmean.scramjet": {"children": children}});
        }
        self.call_update(update);
    }
    fn command_started(&mut self, _command: &str, _include: bool) {}
    /// Replayed, as `bash` tells it when it ends; live, `bash` itself tells it.
    fn command_result(&mut self, shown: &UserCommand) {
        if !self.replaying || !self.scramjet {
            return;
        }
        self.flush();
        let mut params = json!({"sessionId": self.session, "command": shown.command,
            "include": shown.include, "result": ran(shown)});
        if let Some(line) = self.entry {
            params["entryId"] = json!(line);
        }
        lock(&self.log).notify(&self.out, USER_COMMAND, params);
    }
    fn stopped(&mut self, error: Option<&str>) {
        if self.replaying {
            if let Some(error) = error {
                self.message(&format!("The turn failed: {error}"));
            }
            return;
        }
        if self.compacting {
            match error {
                Some(error) => {
                    let said = format!("Compaction failed: {error}");
                    self.compaction_update("failed", json!({"error": error}), Some(&said));
                }
                None => self.compaction_update("cancelled", json!({}), None),
            }
        }
        self.stopped = Some(error.map(str::to_owned));
    }
    fn compacted(
        &mut self,
        compaction: &Compaction,
        automatic: Option<scramjet::agent::AutoCompaction>,
    ) {
        let said = match automatic {
            Some(automatic) => format!("Context compacted. {}", automatic.reason()),
            None => "Context compacted.".to_owned(),
        };
        let summary = json!([{"type": "text", "text": compaction.summary}]);
        let mut meta = json!({"tokensBefore": compaction.tokens_before,
            "keptItems": compaction.kept_items});
        if let Some(automatic) = automatic {
            meta["automatic"] = json!(automatic.name());
            meta["reason"] = json!(automatic.reason());
        }
        let meta = json!({"io.github.leanandmean.scramjet": meta});
        let fields = json!({"summary": summary, "_meta": meta});
        self.compaction_update("completed", fields, Some(&said));
    }
    fn compaction_failed(&mut self, error: &AgentError) {
        let said = format!("Compaction failed: {error}");
        let fields = json!({"error": error.to_string()});
        self.compaction_update("failed", fields, Some(&said));
    }
    fn command_sent(&mut self, typed: &str, sent: &str) {
        self.expansion(typed, sent);
    }
    /// A command queued during the turn: the client sent it as typed. Replayed, as typed too.
    fn command_prompt(&mut self, typed: &str, sent: &str) {
        match self.replaying {
            true => self.user_message(typed),
            false => self.take_queued(typed),
        }
        self.expansion(typed, sent);
    }
    /// Replayed; live, a prompt queued during the turn, taken.
    fn user_prompt(&mut self, prompt: &str) {
        match self.replaying {
            true => {
                self.thinking = false;
                self.user_message(prompt);
            }
            false => self.take_queued(prompt),
        }
    }
    fn compaction_summary(&mut self, summary: &str) {
        self.replayed_compaction(summary, &scramjet::agent::SavedCompaction::default());
    }
    fn replayed_compaction(&mut self, summary: &str, saved: &scramjet::agent::SavedCompaction) {
        if !self.replaying {
            return;
        }
        let mut meta = json!({});
        if let Some(tokens) = saved.tokens_before {
            meta["tokensBefore"] = json!(tokens);
        }
        if let Some(kept) = saved.kept_items {
            meta["keptItems"] = json!(kept);
        }
        let said = match saved.automatic {
            Some(automatic) => {
                meta["automatic"] = json!(automatic.name());
                meta["reason"] = json!(automatic.reason());
                format!("Context compacted. {}", automatic.reason())
            }
            None => "Context compacted.".to_owned(),
        };
        let mut fields = json!({"summary": [{"type": "text", "text": summary}]});
        if meta.as_object().is_some_and(|meta| !meta.is_empty()) {
            fields["_meta"] = json!({"io.github.leanandmean.scramjet": meta});
        }
        self.compaction_update("completed", fields, Some(&said));
    }
    fn branch_summary(&mut self, summary: &str) {
        if self.replaying {
            let fields = json!({"summary": [{"type": "text", "text": summary}],
                "_meta": {"io.github.leanandmean.scramjet": {"branch": true}}});
            self.compaction_update("completed", fields, Some("Earlier branch summarized."));
        }
    }
    fn approve(&mut self, question: &str, cancel: &AtomicBool) -> Answer {
        let text = self.asking(question);
        let options = [
            ("allow_once", "Allow", "allow_once", None),
            (
                "allow_always",
                "Allow all calls this session",
                "allow_always",
                None,
            ),
            ("reject_once", "Deny", "reject_once", None),
        ];
        match self.permission(&text, &options, cancel) {
            Some(0) => Answer::Allow,
            Some(1) => Answer::AllowAll,
            _ => Answer::Deny,
        }
    }
    /// The preview `question` showed, under `title`.
    fn approve_publication(&mut self, title: &str) -> bool {
        let text = self.asking(title);
        let options = [
            ("approve", "Approve publication", "allow_once", None),
            ("cancel", "Cancel", "reject_once", None),
        ];
        self.permission(&text, &options, &self.cancel.clone()) == Some(0)
    }
    /// What a question asks, which the next prompt answers.
    fn question(&mut self, message: &str) {
        self.asked = Some(message.to_owned());
        lock(&self.log).question = Some(message.to_owned());
        self.agent_message(message);
    }
    /// The full screen shows a core notice in the warning color, a next step's record muted.
    fn notice(&mut self, text: &str) {
        self.say("warning", text);
    }
    fn next_step(&mut self, record: &str) {
        self.say("info", record);
    }
    fn steering(&mut self) -> Vec<String> {
        let taken = lock(&self.turn).messages.steer(self.steering);
        self.taking(taken)
    }
    fn follow_up(&mut self) -> Vec<String> {
        let taken = lock(&self.turn).messages.follow_up(self.follow_up);
        self.taking(taken)
    }
    fn usage(&mut self, tokens: Tokens, context: Option<u64>, rate: Option<f64>) {
        self.usage_update((tokens, context, rate));
    }
    /// A form with one of `options`, each by its value, the recommended one the default.
    fn choose(
        &mut self,
        title: &str,
        options: &[Choice],
        recommended: Option<usize>,
    ) -> Option<usize> {
        if !self.forms {
            return self.unanswered(title, options);
        }
        let answer = self.elicit(title, one_of(title, options, recommended))?;
        self.chosen(&answer, options, false)
    }
    /// A form with a boolean, `true` the first of `options`.
    fn confirm(
        &mut self,
        title: &str,
        options: &[Choice],
        recommended: Option<usize>,
    ) -> Option<usize> {
        if !self.forms {
            return self.unanswered(title, options);
        }
        let answer = self.elicit(title, yes_or_no(title, recommended))?;
        self.chosen(&answer, options, true)
    }
    /// A form with the options and a text field for an answer of the user's own, either given.
    fn reply(
        &mut self,
        title: &str,
        options: &[Choice],
        recommended: Option<usize>,
        confirm: bool,
    ) -> Option<Reply> {
        if !self.forms {
            return self.unanswered(title, options).map(Reply::Chosen);
        }
        let answer = match confirm {
            true => yes_or_no(title, recommended),
            false => one_of(title, options, recommended),
        };
        let typed = json!({"type": "string", "title": TYPE_SOMETHING,
            "description": "An answer of your own, in place of the options"});
        let mut content = self.form(title, json!({"answer": answer, "typed": typed}), &[])?;
        if let Some(typed) = content["typed"].as_str().map(str::trim)
            && !typed.is_empty()
        {
            return Some(Reply::Typed(typed.to_owned()));
        }
        let answer = content["answer"].take();
        self.chosen(&answer, options, confirm).map(Reply::Chosen)
    }
    /// A permission request: the first option allows once, the last denies, any between
    /// allows for longer.
    fn permit(&mut self, title: &str, options: &[Choice]) -> Option<usize> {
        let text = self.asking(title);
        let last = options.len().saturating_sub(1);
        let kinds: Vec<&str> = (0..options.len())
            .map(|index| match index {
                _ if index == last => "reject_once",
                0 => "allow_once",
                _ => "allow_always",
            })
            .collect();
        let ids: Vec<String> = (kinds.iter().enumerate())
            .map(|(index, kind)| match kinds[..index].contains(kind) {
                true => format!("{kind}-{index}"),
                false => kind.to_string(),
            })
            .collect();
        let offered: Vec<_> = (ids.iter().zip(options).zip(&kinds))
            .map(|((id, option), kind)| {
                let description = option.description.as_deref();
                (id.as_str(), option.label.as_str(), *kind, description)
            })
            .collect();
        self.permission(&text, &offered, &self.cancel.clone())
    }
    fn offers_choices(&mut self) -> bool {
        self.forms
    }
    /// `Acp::offer` asks a client knowing Scramjet with `next_step` and lists them to others.
    fn offers_suggestions(&mut self) -> bool {
        true
    }
    /// A config option set during the turn, which its pause takes (`Acp::paused`).
    fn pause(&mut self) -> bool {
        !lock(&self.turn).configuring.is_empty()
    }
}
