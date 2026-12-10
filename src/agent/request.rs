//! What a model request sends, and sending it again after transient failures as Scramjet
//! does.
use super::client::{self, ClientError, Protocol};
use super::completions;
use super::providers::{Login, ModelInfo};
use super::{
    Agent, AgentError, AgentUi, PRODUCER, Part, Purpose, Retries, StreamProgress, image,
    instructions, messages, rates, sent, status, tools,
};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc,
    },
    time::{Duration, Instant, SystemTime},
};

/// How long providers are asked to keep a request's prefix cached, as Scramjet 1's
/// `cacheRetention`: not at all, their default (5 minutes for Anthropic's), or longer where
/// they take it (an hour; 24 hours on Chat Completions servers that say so).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheRetention {
    None,
    Short,
    Long,
}

impl CacheRetention {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "none" => Some(Self::None),
            "short" => Some(Self::Short),
            "long" => Some(Self::Long),
            _ => None,
        }
    }
}

static RETENTION: AtomicU8 = AtomicU8::new(CacheRetention::Long as u8);

/// Sets the cache retention of every request the process sends from now on.
pub fn set_cache_retention(retention: CacheRetention) {
    RETENTION.store(retention as u8, Ordering::Relaxed);
}

pub(super) fn cache_retention() -> CacheRetention {
    match RETENTION.load(Ordering::Relaxed) {
        0 => CacheRetention::None,
        1 => CacheRetention::Short,
        _ => CacheRetention::Long,
    }
}

impl Agent {
    #[cfg(test)]
    pub(super) fn request(&self) -> Value {
        self.request_with(&self.instruction_parts())
    }

    /// The request, its instructions those of `parts`.
    pub(super) fn request_with(&self, parts: &[Part]) -> Value {
        step_request(Asking {
            info: &self.info,
            instructions: instructions::joined(parts),
            input: self.replay_conversation(),
            tools: self.tool_definitions(),
            cache_key: self.session.id(),
            effort: self.effort(),
            max_output_tokens: self.config.max_output_tokens,
        })
    }

    /// The conversation as sent to the current model: the items a model is sent (`sent`). As in
    /// Scramjet, items another model produced lose what only that model accepts: encrypted
    /// reasoning, `fc_` ids paired with it and a call's `extra_content` (Gemini's signature). The same id from another provider is another
    /// model. A next-step record goes as a note on the user's side: sent as a call, it read as
    /// the model's own after each suggestion, and models made it themselves.
    ///
    /// Where the model changed other than by the agent's own switch, a note says so before the
    /// next item sent, after the results of a call rather than between them.
    fn replay_conversation(&self) -> Vec<Value> {
        let developer = matches!(self.info.protocol, Protocol::Responses | Protocol::Codex);
        // Older sessions name models by id, as `produced` takes them.
        let reference = |model: &str| self.config.providers.reference(model);
        let note = |change: &super::ModelChange| {
            let (from, to) = (reference(&change.from), reference(&change.to));
            (from != to)
                .then(|| instructions::model_change_note(&from, &to, &self.identities, developer))
        };
        let mut records = std::collections::HashSet::new();
        let mut replay = |item: &Value| {
            let mut item = item.clone();
            if item["type"] == "function_call" && item["name"] == status::RECORD {
                records.insert(item["call_id"].clone());
                return Value::Null;
            } else if item["type"] == "function_call_output" && records.contains(&item["call_id"]) {
                let output = item["output"].as_str().unwrap_or_default();
                return json!({"role":"user","content":status::record_note(output)});
            }
            let producer = item.as_object_mut().and_then(|object| {
                let producer = object.remove(PRODUCER);
                object.retain(|key, _| !key.starts_with("_scramjet_"));
                producer
            });
            let current = |producer: &Value| producer.as_str().is_some_and(|p| self.produced(p));
            if producer.is_some_and(|producer| !current(&producer)) {
                if item["type"] == "reasoning" {
                    return Value::Null;
                }
                if item["type"] == "function_call" {
                    let object = item.as_object_mut().unwrap();
                    if (object.get("id").and_then(Value::as_str))
                        .is_some_and(|id| id.starts_with("fc_"))
                    {
                        object.remove("id");
                    }
                    object.remove("extra_content");
                }
            }
            item
        };
        let mut changes = self.session.model_changes().iter().peekable();
        let mut due = Vec::new();
        let mut replayed = Vec::new();
        for (at, item) in self.conversation.iter().enumerate() {
            due.extend(std::iter::from_fn(|| {
                changes.next_if(|change| change.at <= at)
            }));
            if !sent(item) {
                continue;
            }
            if item["type"] != "function_call_output" {
                replayed.extend(due.drain(..).filter_map(note));
            }
            let item = replay(item);
            if !item.is_null() {
                replayed.push(item);
            }
        }
        replayed.extend(due.into_iter().chain(changes).filter_map(note));
        replayed
    }

    /// Fails when no provider offers the current model, after looking again.
    fn routed(&mut self) -> Result<(), AgentError> {
        if self.info.route.is_none() {
            // A provider that could not list its models before may list them now.
            self.config.providers.reload();
            if let Some(model) = self.config.providers.find(&self.config.model) {
                self.info = model.info.clone();
                self.keep_runtime_window();
            }
        }
        match self.info.route {
            Some(_) => Ok(()),
            None => Err(AgentError::Provider(self.unoffered())),
        }
    }

    /// Counts a response's usage, and its output rate when it is a step of the turn.
    fn count(&mut self, model: &str, reply: &client::Reply, purpose: Purpose) {
        self.usage.count(reply);
        if purpose == Purpose::Reply
            && let Some(path) = &self.rates
        {
            // The rates are only shown; a session goes on without them.
            let _ = rates::record(path, model, reply);
        }
    }

    /// Starts sending `request`, the turn's next step, in a thread of its own, so that the turn
    /// can pause for the user's commands while the reply streams (`wait_reply`).
    pub(super) fn start_reply(&mut self, request: Value) -> Result<Replying, AgentError> {
        self.routed()?;
        let (info, retries) = (self.info.clone(), self.config.retries);
        let cancel = Arc::new(AtomicBool::new(false));
        let (to, from) = mpsc::channel();
        let stop = cancel.clone();
        std::thread::spawn(move || {
            let executor = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let ended = match executor {
                Ok(executor) => {
                    let mut on = |event: Sending| {
                        let _ = to.send(match event {
                            Sending::Attempt => Streamed::Attempt,
                            Sending::Sent => Streamed::Sent,
                            Sending::Progress(update) => Streamed::Progress(update.clone()),
                            Sending::Retrying(error, attempt, delay) => {
                                Streamed::Retrying(error.to_owned(), attempt, delay)
                            }
                            Sending::Cooling(delay) => Streamed::Cooling(delay),
                        });
                    };
                    send(&executor, &info, retries, &request, true, &stop, &mut on)
                }
                Err(error) => Err(error.into()),
            };
            let _ = to.send(Streamed::Ended(Box::new(ended)));
        });
        Ok(Replying {
            from,
            cancel,
            model: self.config.model.clone(),
            held: VecDeque::new(),
        })
    }

    /// Shows the reply `replying` streams until it ends, stopping it once `cancel` is set. When
    /// `ui` asks for a pause, it is kept in `self.replying`, going on meanwhile, and this returns
    /// `AgentError::Paused`.
    pub(super) fn wait_reply(
        &mut self,
        mut replying: Replying,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Result<client::Reply, AgentError> {
        let mut looked = Instant::now();
        loop {
            if cancel.load(Ordering::Relaxed) {
                replying.cancel.store(true, Ordering::Relaxed);
            } else if looked.elapsed() >= LOOK {
                looked = Instant::now();
                if ui.pause() {
                    self.replying = Some(replying);
                    return Err(AgentError::Paused);
                }
            }
            let next = match replying.held.pop_front() {
                Some(held) => Ok(held),
                None => replying.from.recv_timeout(LOOK),
            };
            match next {
                Ok(Streamed::Attempt) => ui.waiting(Purpose::Reply),
                Ok(Streamed::Sent) => self.usage.requests += 1,
                Ok(Streamed::Progress(update)) => ui.progress(&update),
                Ok(Streamed::Retrying(error, attempt, delay)) => {
                    ui.retrying(&error, attempt, self.config.retries.attempts, delay)
                }
                Ok(Streamed::Cooling(delay)) => ui.cooling(delay),
                Ok(Streamed::Ended(ended)) => {
                    let reply = (*ended)?;
                    self.count(&replying.model, &reply, Purpose::Reply);
                    return Ok(reply);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    let ended = "the request's thread ended without a reply";
                    return Err(AgentError::Provider(ended.into()));
                }
            }
        }
    }

    /// Sends `request` as `send` does, and counts its usage.
    pub(super) fn respond(
        &mut self,
        request: &Value,
        purpose: Purpose,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Result<client::Reply, AgentError> {
        self.routed()?;
        let retries = self.config.retries;
        let requests = &mut self.usage.requests;
        let reply = send(
            &self.executor,
            &self.info,
            retries,
            request,
            purpose == Purpose::Reply,
            cancel,
            &mut |event| match event {
                Sending::Attempt => ui.waiting(purpose),
                Sending::Sent => *requests += 1,
                Sending::Progress(update) if purpose == Purpose::Reply => ui.progress(update),
                Sending::Progress(_) => {}
                Sending::Retrying(error, attempt, delay) => {
                    ui.retrying(error, attempt, retries.attempts, delay)
                }
                Sending::Cooling(delay) => ui.cooling(delay),
            },
        )?;
        let model = self.config.model.clone();
        self.count(&model, &reply, purpose);
        Ok(reply)
    }
}

/// What a step of a turn, the agent's or a subagent's, asks of the model.
pub(super) struct Asking<'a> {
    pub info: &'a ModelInfo,
    pub instructions: String,
    pub input: Vec<Value>,
    pub tools: Value,
    /// GPT-5.6 and later only reuse cached prefixes reliably when requests share a key.
    pub cache_key: String,
    /// As the model names it (`ModelInfo::fit`).
    pub effort: Option<&'a str>,
    pub max_output_tokens: Option<u64>,
}

/// The request of a turn's step.
pub(super) fn step_request(step: Asking) -> Value {
    let mut request = json!({
        "model": step.info.id,
        "instructions": step.instructions,
        "input": step.input,
        "tools": step.tools,
        "tool_choice": "auto",
        "parallel_tool_calls": true,
        "stream": true,
        "store": false,
        "include": ["reasoning.encrypted_content"],
        "prompt_cache_key": step.cache_key,
    });
    request["reasoning"] = json!({"summary": "auto"});
    if let Some(effort) = step.effort {
        request["reasoning"]["effort"] = json!(effort);
    }
    if let Some(tokens) = step.max_output_tokens {
        let tokens = step.info.output.map_or(tokens, |own| tokens.min(own));
        request["max_output_tokens"] = json!(tokens);
    }
    // As Pi's, a request with no tools (`--no-tools`) says nothing of them.
    if request["tools"].as_array().is_some_and(Vec::is_empty) {
        let object = request.as_object_mut().unwrap();
        for key in ["tools", "tool_choice", "parallel_tool_calls"] {
            object.remove(key);
        }
    }
    request
}

/// How long waiting for a reply's stream goes before it looks whether to pause.
const LOOK: Duration = Duration::from_millis(50);

/// A step's request sent in a thread of its own (`Agent::start_reply`). Dropped, it stops.
pub(super) struct Replying {
    from: mpsc::Receiver<Streamed>,
    cancel: Arc<AtomicBool>,
    /// The model asked, which produces the reply, though the session may change it meanwhile.
    pub(super) model: String,
    /// What `pump` left for the turn: the requests sent and how the reply ended.
    held: VecDeque<Streamed>,
}

impl Replying {
    /// Shows the reply's stream on `ui`, which another thread than the turn's shows while the
    /// turn is paused, until `stop` is set or it ends; what the turn counts waits for it.
    pub(super) fn pump(&mut self, ui: &mut dyn AgentUi, retries: u32, stop: &AtomicBool) {
        while !stop.load(Ordering::Relaxed) {
            match self.from.recv_timeout(LOOK) {
                Ok(Streamed::Attempt) => ui.waiting(Purpose::Reply),
                Ok(Streamed::Progress(update)) => ui.progress(&update),
                Ok(Streamed::Retrying(error, attempt, delay)) => {
                    ui.retrying(&error, attempt, retries, delay)
                }
                Ok(Streamed::Cooling(delay)) => ui.cooling(delay),
                Ok(Streamed::Sent) => self.held.push_back(Streamed::Sent),
                Ok(ended @ Streamed::Ended(_)) => {
                    self.held.push_back(ended);
                    return;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

impl Drop for Replying {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// What a reply's thread tells the turn, as `Sending` says it, then how it ended.
enum Streamed {
    Attempt,
    Sent,
    Progress(StreamProgress),
    Retrying(String, u32, Duration),
    Cooling(Duration),
    Ended(Box<Result<client::Reply, AgentError>>),
}

/// What happens while a request is sent.
pub(super) enum Sending<'a> {
    /// An attempt starts; a login's token is read, and renewed when it expired, before its
    /// request is sent.
    Attempt,
    /// The attempt's request is sent.
    Sent,
    Progress(&'a StreamProgress),
    /// An attempt failed transiently; the next one, the given attempt, starts after the delay.
    Retrying(&'a str, u32, Duration),
    /// The provider asked another request to the model to wait; this one is sent after it.
    Cooling(Duration),
}

type Headers = Vec<(&'static str, String)>;

/// The body `request` is sent as to the model `info` describes, in its protocol, with the headers
/// that protocol adds; the effort in it is sent as the model's `thinkingLevelMap` names it.
fn body(request: &Value, info: &ModelInfo) -> Result<(Vec<u8>, Headers), AgentError> {
    body_retaining(request, info, cache_retention())
}

/// `body`'s, its prefix cached as `retention` asks.
fn body_retaining(
    request: &Value,
    info: &ModelInfo,
    retention: CacheRetention,
) -> Result<(Vec<u8>, Headers), AgentError> {
    let note = match (image::blocked(), info.images) {
        (true, _) => Some(BLOCKED),
        (false, false) => Some(UNSUPPORTED),
        (false, true) => None,
    };
    let without_images = note.and_then(|note| without_images(request, note));
    let request = without_images.as_ref().unwrap_or(request);
    // As Scramjet 1's, no retention sends no cache key, nor the headers made of it, but to
    // ChatGPT's backend, which takes its session from it.
    let uncached = (retention == CacheRetention::None && info.protocol != Protocol::Codex)
        .then(|| request.get("prompt_cache_key").map(|_| request.clone()))
        .flatten()
        .map(|mut request| {
            (request.as_object_mut()).map(|object| object.remove("prompt_cache_key"));
            request
        });
    let request = uncached.as_ref().unwrap_or(request);
    let mut headers = Vec::new();
    let body = match info.protocol {
        Protocol::Responses | Protocol::Codex => {
            let mut request = match info.protocol {
                Protocol::Codex => super::codex::body(request),
                _ => request.clone(),
            };
            // As Scramjet's, a model that does not reason is asked nothing of reasoning.
            if !info.reasoning
                && let Some(object) = request.as_object_mut()
            {
                object.remove("reasoning");
                object.remove("include");
            }
            if let Some(effort) = request["reasoning"]["effort"].as_str() {
                request["reasoning"]["effort"] = info.sent(effort).to_owned().into();
            }
            // As Scramjet 1's Responses provider; its Codex one asks for no retention.
            if info.protocol == Protocol::Responses
                && retention == CacheRetention::Long
                && info.compat.long_cache_retention
            {
                request["prompt_cache_retention"] = json!("24h");
            }
            serde_json::to_vec(&request)
        }
        Protocol::Messages => {
            let effort = request["reasoning"]["effort"].as_str();
            let renamed =
                (effort.map(|effort| info.sent(effort))).filter(|sent| Some(*sent) != effort);
            let body = messages::request(
                request,
                info.output.unwrap_or(messages::DEFAULT_MAX_TOKENS),
                info.reasoning,
                renamed,
            )
            .map_err(AgentError::Provider)?;
            let body = messages::retained(body, retention);
            headers.extend(messages::betas(&body).map(|betas| ("anthropic-beta", betas)));
            serde_json::to_vec(&body)
        }
        Protocol::Completions => {
            let session = request["prompt_cache_key"].as_str();
            if let Some(session) = session.filter(|_| info.compat.session_affinity) {
                for name in ["session_id", "x-client-request-id", "x-session-affinity"] {
                    headers.push((name, session.to_owned()));
                }
            }
            serde_json::to_vec(&completions::request_retaining(request, info, retention))
        }
    };
    Ok((body.map_err(std::io::Error::from)?, headers))
}

/// Sends `request` to the model `info` describes, sending it again after transient failures. A
/// failed response's items are discarded, so a retry never runs a tool call from it. `replying`:
/// it is a step of the user's turn, not a summary or a subagent's, which Copilot bills apart.
pub(super) fn send(
    executor: &tokio::runtime::Runtime,
    info: &ModelInfo,
    retries: Retries,
    request: &Value,
    replying: bool,
    cancel: &AtomicBool,
    on: &mut dyn FnMut(Sending),
) -> Result<client::Reply, AgentError> {
    let Some(route) = &info.route else {
        let model = request["model"].as_str().unwrap_or_default();
        return Err(AgentError::Provider(format!(
            "no provider offers the model {model}"
        )));
    };
    let (body, headers) = body(request, info)?;
    let mut attempt = 0;
    let mut failed = Vec::new();
    let model = request["model"].as_str().unwrap_or_default();
    let max_wait = retries.max_wait.unwrap_or(Duration::MAX);
    // A kept `!command` value refused is run again once, at once, as Claude Code's `apiKeyHelper`.
    let mut renewed = false;
    loop {
        let mut kept = false;
        // A wait longer than the settings allow is the provider's to refuse again.
        while let Some(left) = (retries.shared)
            .then(|| super::cooldown::take(route, model, max_wait))
            .flatten()
        {
            on(Sending::Cooling(left));
            if sleep(executor, left, cancel) {
                return Err(AgentError::Cancelled);
            }
        }
        let mut sent_at = None;
        on(Sending::Attempt);
        // A login's token, renewed when it expired, which it may have during a retry's wait.
        let token = (route.login.as_ref())
            .map(|login| login_token(login, cancel))
            .transpose();
        let mut failure = match token {
            Err(ClientError::Cancelled) => return Err(AgentError::Cancelled),
            Err(ClientError::Failed(failure)) => failure,
            Ok(token) => 'sent: {
                let given = super::configured::headers(&route.headers, &route.commanded);
                let given = executor.block_on(async {
                    tokio::select! {
                        given = given => Ok(given),
                        () = client::cancelled(cancel) => Err(AgentError::Cancelled),
                    }
                })?;
                let given = match given {
                    Ok(given) => {
                        kept = given.kept;
                        given.headers
                    }
                    Err(problem) => break 'sent client::Failure::new(problem, false),
                };
                let mut headers = headers.clone();
                if let (Some(login), Some(token)) = (&route.login, &token) {
                    headers.push(("authorization", format!("Bearer {token}")));
                    if login.provider == super::copilot::PROVIDER {
                        headers.extend(super::copilot::request_headers(request, replying));
                    }
                }
                if info.protocol == Protocol::Codex {
                    // A models.json's key, else the login's, names the account.
                    let keyed = (given.iter())
                        .find(|(name, _)| name == "authorization")
                        .and_then(|(_, value)| value.strip_prefix("Bearer "));
                    let token = keyed.or(token.as_deref()).unwrap_or_default();
                    let codex = super::codex::request_headers(token, request);
                    headers.extend(codex.map_err(AgentError::Provider)?);
                }
                on(Sending::Sent);
                let started = Instant::now();
                sent_at = Some((SystemTime::now(), started));
                let sent = client::Sent {
                    route,
                    protocol: info.protocol,
                    given: &given,
                    headers: &headers,
                    priced_by: info.prices.header(),
                    compat: &info.compat,
                };
                let mut progress = |update: StreamProgress| on(Sending::Progress(&update));
                match executor.block_on(client::respond(sent, body.clone(), cancel, &mut progress))
                {
                    Ok(mut reply) => {
                        super::quota::keep(&route.provider, reply.quota.as_ref());
                        reply.elapsed = started.elapsed();
                        reply.timing = Some(client::Timing {
                            started_at: sent_at.map_or_else(SystemTime::now, |(at, _)| at),
                            headers: reply.headers_at.map(|at| at - started),
                            first_output: reply.first_output_at.map(|at| at - started),
                            elapsed: reply.elapsed,
                            failed,
                        });
                        reply.cost = (reply.usage.as_ref())
                            .and_then(|usage| info.prices.cost(usage, reply.priced_by.as_deref()));
                        return Ok(reply);
                    }
                    Err(ClientError::Cancelled) => return Err(AgentError::Cancelled),
                    Err(ClientError::Failed(failure)) => {
                        super::quota::keep(&route.provider, failure.quota.as_ref());
                        failure
                    }
                }
            }
        };
        if let Some((started_at, started)) = sent_at {
            failed.push(client::FailedAttempt {
                started_at,
                elapsed: started.elapsed(),
                error: (failure.message.lines().next().unwrap_or_default())
                    .chars()
                    .take(300)
                    .collect(),
            });
        }
        if failure.unauthorized && kept && !renewed {
            super::configured::forget(&route.commanded);
            renewed = true;
            continue;
        }
        if let (true, Some(runtime)) = (failure.refused, info.runtime) {
            // A runtime nothing listens for has not been started: waiting will not start it.
            failure.transient = false;
            failure.message = format!("{}\n{}", failure.message, runtime.not_running(model));
        }
        let backoff = jittered(retries.delay.saturating_mul(2u32.pow(attempt.min(5))));
        let delay = backoff.min(max_wait).max(failure.wait.unwrap_or_default());
        let too_long = delay > max_wait || failure.wait == Some(Duration::MAX);
        // A context overflow is not retried as is: only compaction can let the request through.
        let gives_up =
            !failure.transient || failure.overflow || attempt >= retries.attempts || too_long;
        if let Some(wait) = failure
            .wait
            .filter(|wait| retries.shared && failure.transient && *wait < Duration::MAX)
        {
            super::cooldown::hold(route, model, wait, !gives_up && delay == wait);
        }
        // Which provider and model answered, as `--model` names them.
        let mut message = format!("{}/{model}: {}", route.provider, failure.message);
        if gives_up {
            if attempt > 0 {
                message += &format!(" (after {attempt} retries)");
            }
            if too_long && failure.transient && !failure.overflow && attempt < retries.attempts {
                message.push_str(&match failure.wait {
                    Some(Duration::MAX) | None => {
                        " (the provider asked for a wait too long to keep)".to_owned()
                    }
                    Some(wait) => format!(
                        " (the provider asked to wait {}s; retry.provider.maxRetryDelayMs allows {}s)",
                        wait.as_secs_f64().ceil(),
                        max_wait.as_secs_f64().ceil(),
                    ),
                });
            }
            return Err(match (failure.overflow, failure.refusal) {
                (true, _) => AgentError::ContextOverflow(message),
                (false, true) => AgentError::Refusal(message),
                (false, false) => AgentError::Provider(message),
            });
        }
        attempt += 1;
        on(Sending::Retrying(&message, attempt, delay));
        if sleep(executor, delay, cancel) {
            return Err(AgentError::Cancelled);
        }
    }
}

/// `backoff` made up to a tenth shorter or longer, as Codex does, so that requests failed
/// together (a call's children) are not all sent again at the same moment.
fn jittered(backoff: Duration) -> Duration {
    let mut bytes = [0; 2];
    match getrandom::getrandom(&mut bytes) {
        Ok(()) => backoff.mul_f64(0.9 + 0.2 * f64::from(u16::from_le_bytes(bytes)) / 65535.0),
        Err(_) => backoff,
    }
}

/// Waits `delay`; true when `cancel` was set first.
fn sleep(executor: &tokio::runtime::Runtime, delay: Duration, cancel: &AtomicBool) -> bool {
    executor.block_on(async {
        tokio::select! {
            biased;
            () = client::cancelled(cancel) => true,
            () = tokio::time::sleep(delay) => false,
        }
    })
}

/// The token `login` keeps, renewed when it expired. Escape stops the wait at once, but not the
/// renewal, which goes on by itself and saves what it gets: OpenAI's renewal answers with a new
/// refresh token, and the old one may not be taken again.
fn login_token(login: &Login, cancel: &AtomicBool) -> Result<String, ClientError> {
    let login = login.clone();
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let program = login.program.as_ref();
        sender.send(super::login::access(&login.file, &login.provider, program))
    });
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(ClientError::Cancelled);
        }
        match receiver.recv_timeout(Duration::from_millis(50)) {
            Ok(token) => return token.map_err(ClientError::Failed),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let failed = "reading the login's token failed".to_owned();
                return Err(ClientError::Failed(failed.into()));
            }
        }
    }
}

const UNSUPPORTED: &str = "[Image omitted: the current model does not support images.]";
/// Scramjet's text in an image's place when the settings' `images.blockImages` is on.
const BLOCKED: &str = "Image reading is disabled.";

/// `request` without its images, when it has any: each tool result's images become `note` after
/// its text, and a user message's `note` in its place, once for images in a row. `None` when it
/// has none.
fn without_images(request: &Value, note: &str) -> Option<Value> {
    let has_images = |item: &Value| tools::item_images(item) > 0;
    if !request["input"].as_array()?.iter().any(has_images) {
        return None;
    }
    let mut request = request.clone();
    for item in request["input"].as_array_mut()? {
        if tools::result_images(&item["output"]) > 0 {
            let mut text = tools::result_text(&item["output"]);
            text.push('\n');
            text.push_str(note);
            item["output"] = json!(text);
        }
        let Some(parts) = item.get_mut("content").and_then(Value::as_array_mut) else {
            continue;
        };
        let replaced = json!({"type":"input_text","text":format!("\n{note}")});
        let mut kept: Vec<Value> = Vec::with_capacity(parts.len());
        for part in parts.drain(..) {
            match part["type"] == "input_image" {
                true if kept.last() == Some(&replaced) => {}
                true => kept.push(replaced.clone()),
                false => kept.push(part),
            }
        }
        *parts = kept;
    }
    Some(request)
}

#[cfg(test)]
mod tests;
