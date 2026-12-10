//! `scramjet acp`: the agent as an Agent Client Protocol (v1) agent over stdio, for editors and
//! other clients (`docs/RPC.md`). JSON-RPC 2.0, one message per line; diagnostics go to stderr.
//! Each session runs on a thread of its own, driven as the full screen drives its own
//! (`drive::run_turn`), while this thread reads the client's messages.
use super::args::{Options, Start as Launch};
use super::drive::{self, Change, Front, Messages, Offer, Picked, Routed, Session, Start};
use super::live::State;
use super::settings::Settings;
use super::slash::Builtin;
use profile::Profile;
use scramjet::agent::{
    Agent, AgentError, AgentUi, Answer, Attached, Children, Choice, CompactRead, Compaction,
    Ending, KeyFrom, McpServer, McpState, McpTransport, ModelOption, Navigated, Purpose, Reopened,
    Reply, Section, SessionChoice, Shell, StreamProgress, TYPE_SOMETHING, Times, Tokens,
    ToolDetail, TreeEntry, TreeItem, UserCommand,
};
use serde_json::{Value, json};
use std::{
    cell::Cell,
    collections::{HashMap, HashSet, VecDeque},
    ffi::OsString,
    io::{BufRead, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

mod display;
mod profile;
mod sandbox;
mod session;
mod sign_in;
mod updates;
mod watch;

use session::Worker;
use updates::{Updates, add_meta};

const PROTOCOL_VERSION: u64 = 1;
const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const INTERNAL_ERROR: i64 = -32603;
const NEXT_STEP: &str = "_io.github.leanandmean.scramjet/next_step";
const HOLD: &str = "_io.github.leanandmean.scramjet/hold";
const COMPACT: &str = "_io.github.leanandmean.scramjet/compact";
const RENAME: &str = "_io.github.leanandmean.scramjet/rename";
const EXPORT: &str = "_io.github.leanandmean.scramjet/export_html";
const SPENT: &str = "_io.github.leanandmean.scramjet/usage";
const FORK: &str = "_io.github.leanandmean.scramjet/fork";
const BRANCH: &str = "_io.github.leanandmean.scramjet/branch";
const TREE: &str = "_io.github.leanandmean.scramjet/tree";
const NAVIGATE: &str = "_io.github.leanandmean.scramjet/navigate_tree";
const LABEL: &str = "_io.github.leanandmean.scramjet/set_label";
const RELOAD: &str = "_io.github.leanandmean.scramjet/reload";
const BASH: &str = "_io.github.leanandmean.scramjet/bash";
const ABORT_BASH: &str = "_io.github.leanandmean.scramjet/abort_bash";
const USER_COMMAND: &str = "_io.github.leanandmean.scramjet/user_command";
const STATUS: &str = "_io.github.leanandmean.scramjet/status";
const QUESTION: &str = "_io.github.leanandmean.scramjet/question";
const ENTRY: &str = "_io.github.leanandmean.scramjet/entry";
const QUEUED: &str = "_io.github.leanandmean.scramjet/queued";
const SET_API_KEY: &str = "_io.github.leanandmean.scramjet/set_api_key";
const API_KEYS: &str = "_io.github.leanandmean.scramjet/api_keys";
const STATE: &str = "_io.github.leanandmean.scramjet/state";
const EVENTS: &str = "_io.github.leanandmean.scramjet/events";
const MCP: &str = "_io.github.leanandmean.scramjet/mcp";
const FILES: &str = "_io.github.leanandmean.scramjet/files";
const SANDBOX: &str = "_io.github.leanandmean.scramjet/sandbox";
/// A session's context files changed at `reload`.
const CONTEXT_FILES: &str = "_io.github.leanandmean.scramjet/context_files";
const LIVE_SESSIONS: &str = "_io.github.leanandmean.scramjet/live_sessions";
const SYSTEM_PROMPT: &str = "_io.github.leanandmean.scramjet/system_prompt";
/// The extension methods the client may call, as `initialize` lists them.
const EXTENSIONS: [&str; 24] = [
    HOLD,
    COMPACT,
    RENAME,
    EXPORT,
    SPENT,
    FORK,
    BRANCH,
    TREE,
    NAVIGATE,
    LABEL,
    RELOAD,
    BASH,
    ABORT_BASH,
    SET_API_KEY,
    API_KEYS,
    STATE,
    EVENTS,
    MCP,
    FILES,
    SANDBOX,
    LIVE_SESSIONS,
    SYSTEM_PROMPT,
    watch::WATCH,
    watch::UNWATCH,
];
/// JSON-RPC's error for a request the client cancelled, as ACP's `$/cancel_request` answers.
const REQUEST_CANCELLED: i64 = -32800;
/// How often a wait looks again at what may end it.
const POLL: Duration = Duration::from_millis(50);

/// Runs `scramjet acp` with the options in `arguments` until the client closes stdin or SIGTERM
/// comes.
pub(super) fn run(arguments: &[String]) -> Result<(), String> {
    let parse = || Options::parse(arguments.iter().map(OsString::from));
    let Ok(options) = parse()? else {
        outln!("{USAGE}");
        return Ok(());
    };
    refuse_unfit(&options)?;
    options.isolate()?;
    let settings = Settings::load_cloning();
    settings.apply_to_process();
    for warning in &settings.warnings {
        eprintln!("scramjet: settings: {warning}");
    }
    let saved = match options.start {
        Launch::Unsaved => Saved::Nowhere,
        _ => match options.session_dir.or_else(|| settings.session_dir.clone()) {
            Some(directory) => Saved::In(directory),
            None => Saved::ByProject,
        },
    };
    drop(settings);
    let mut connection = Connection {
        out: Out::default(),
        arguments: arguments.to_vec(),
        saved,
        closed: Vec::new(),
        initialized: false,
        notices: false,
        compaction: false,
        forms: false,
        booleans: false,
        scramjet: false,
        client: "ACP client".to_owned(),
        terminals: Terminals::Text,
        sign_in: sign_in::SignIn::default(),
        sessions: HashMap::new(),
        renamed: Arc::default(),
        watches: HashMap::new(),
        display: None,
    };
    let (sent, inputs) = mpsc::channel();
    on_sigterm(sent.clone()).map_err(|e| format!("acp: SIGTERM: {e}"))?;
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let ended = line.is_err();
            if sent.send(Input::Line(line)).is_err() || ended {
                return;
            }
        }
        let _ = sent.send(Input::Ended);
    });
    let mut failed = None;
    for input in inputs {
        match input {
            Input::Line(Ok(line)) => {
                let line = line.strip_suffix('\r').unwrap_or(&line);
                if !line.trim().is_empty() {
                    connection.receive(line);
                }
            }
            Input::Line(Err(error)) => {
                failed = Some(error.to_string());
                break;
            }
            Input::Ended => break,
            Input::Terminated => {
                // A turn that does not stop when cancelled does not hold the exit up.
                std::thread::spawn(|| {
                    std::thread::sleep(Duration::from_secs(5));
                    scramjet::agent::end();
                    std::process::exit(TERMINATED);
                });
                connection.end();
                std::process::exit(TERMINATED);
            }
        }
    }
    connection.end();
    failed.map_or(Ok(()), Err)
}

/// The status a shell gives a process killed by SIGTERM.
const TERMINATED: i32 = 128 + signal_hook::consts::SIGTERM;

/// What the main thread waits for.
enum Input {
    Line(std::io::Result<String>),
    /// The client closed stdin.
    Ended,
    Terminated,
}

/// Has SIGTERM send `Input::Terminated`, which the handler cannot do itself.
fn on_sigterm(sent: mpsc::Sender<Input>) -> std::io::Result<()> {
    let (mut reader, writer) = std::io::pipe()?;
    std::thread::spawn(move || {
        if reader.read_exact(&mut [0]).is_ok() {
            let _ = sent.send(Input::Terminated);
        }
    });
    let wake = move || {
        let _ = (&writer).write(&[0]);
    };
    // SAFETY: a write(2) to a pipe is async-signal-safe.
    unsafe { signal_hook::low_level::register(signal_hook::consts::SIGTERM, wake) }?;
    Ok(())
}

pub(super) const USAGE: &str = "Usage: scramjet acp [options]

Runs Scramjet as an Agent Client Protocol (v1) agent: the client starts it and speaks JSON-RPC on
its stdin and stdout, one message per line. The options are those of the full screen (--model,
--thinking, --sandbox, --tools, --no-session, --bare, --ephemeral, ...; see scramjet --help);
each session the client opens starts with them in the folder it names.";

/// What the full screen's options ask that no ACP session can do yet.
fn refuse_unfit(options: &Options) -> Result<(), String> {
    let unfit = [
        (options.print, "-p"),
        (!options.messages.is_empty(), "prompts"),
        (!options.files.is_empty(), "@FILE"),
        (options.export.is_some(), "--export"),
        (options.list_models.is_some(), "--list-models"),
        (options.list_credential_stores, "--list-credential-stores"),
        (options.version, "--version"),
        (
            !matches!(options.start, Launch::New | Launch::Unsaved),
            "--continue, --resume, --session and --fork (sessions are opened by the client)",
        ),
        (
            options.name.is_some(),
            "--name (the client names its sessions)",
        ),
    ];
    match unfit.iter().find(|(given, _)| *given) {
        Some((_, what)) => Err(format!("acp: {what} cannot be used here")),
        None => Ok(()),
    }
}

/// The client's stdout: each message written whole, as one line; and the requests sent to the
/// client that wait for its response, by id.
#[derive(Clone, Default)]
struct Out {
    written: Arc<Mutex<()>>,
    pending: Arc<Mutex<HashMap<String, mpsc::Sender<Value>>>>,
    ids: Arc<AtomicU64>,
}

impl Out {
    fn send(&self, message: &Value) {
        self.write(&Self::line(message));
    }
    fn line(message: &Value) -> String {
        // Inside JSON these appear only in strings, where escaping them is the same text; some
        // readers split lines at them.
        (message.to_string())
            .replace('\u{2028}', "\\u2028")
            .replace('\u{2029}', "\\u2029")
    }
    fn write(&self, line: &str) {
        let _held = lock(&self.written);
        let mut stdout = std::io::stdout().lock();
        let _ = writeln!(stdout, "{line}").and_then(|()| stdout.flush());
    }
    fn respond(&self, id: &Value, result: Value) {
        self.send(&Self::response(id, result));
    }
    fn response(id: &Value, result: Value) -> Value {
        json!({"jsonrpc": "2.0", "id": id, "result": result})
    }
    fn error(&self, id: &Value, code: i64, message: &str) {
        self.send(&Self::failure(id, code, message));
    }
    fn failure(id: &Value, code: i64, message: &str) -> Value {
        // Again in `data`, where clients such as Toad 0.6.20 look for what to show.
        let error = json!({"code": code, "message": message, "data": {"details": message}});
        json!({"jsonrpc": "2.0", "id": id, "error": error})
    }
    /// ACP's error for a session not known, naming it in `data` as ACP's error page asks.
    fn unknown(&self, id: &Value, session: &str, message: &str) {
        let data = json!({"details": message, "sessionId": session});
        let error = json!({"code": UNKNOWN_SESSION, "message": message, "data": data});
        self.send(&json!({"jsonrpc": "2.0", "id": id, "error": error}));
    }
    /// Sends request `method`; its response comes through the receiver, unless `forget` drops
    /// it first.
    fn request(&self, method: &str, params: Value) -> (Value, mpsc::Receiver<Value>) {
        let (id, answered) = self.register();
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        (id, answered)
    }
    /// A new request's id, and where its response will come.
    fn register(&self) -> (Value, mpsc::Receiver<Value>) {
        let id = json!(self.ids.fetch_add(1, Ordering::Relaxed) + 1);
        let (sent, answered) = mpsc::channel();
        lock(&self.pending).insert(id.to_string(), sent);
        (id, answered)
    }
    /// Hands a response to the request it answers; one nothing waits for any more is dropped.
    fn answered(&self, message: Value) {
        if let Some(waiting) = lock(&self.pending).remove(&message["id"].to_string()) {
            let _ = waiting.send(message);
        }
    }
    fn forget(&self, id: &Value) {
        lock(&self.pending).remove(&id.to_string());
    }
}

/// How much of what a session sent is held for `events`.
const HELD: usize = 8 << 20;

/// What a session sent the client since its turn began, numbered for a client that comes back
/// (`state`, `events`), and what `state` says of it.
struct Log {
    /// The client knows Scramjet's extensions, so each message carries its `seq`.
    numbered: bool,
    /// The last message's number.
    seq: u64,
    /// The messages held, each with its number and size on the wire, at most `limit` bytes.
    held: VecDeque<(u64, Value, usize)>,
    bytes: usize,
    limit: usize,
    /// The request waiting for the client's answer, as it was sent.
    open: Option<Value>,
    /// What a question asked that nothing asked the client since: the next prompt answers it.
    question: Option<String>,
    /// The config options and usage the client was last given.
    options: Value,
    usage: Value,
    /// The context files the session's instructions hold.
    context_files: Value,
    /// `--ask`, and the sandbox's mode.
    asks: bool,
    sandbox: &'static str,
}

type Shared = Arc<Mutex<Log>>;

impl Log {
    fn new(numbered: bool) -> Self {
        Self {
            numbered,
            seq: 0,
            held: VecDeque::new(),
            bytes: 0,
            limit: HELD,
            open: None,
            question: None,
            options: Value::Null,
            usage: Value::Null,
            context_files: Value::Null,
            asks: false,
            sandbox: FULL_ACCESS,
        }
    }
    fn number(&mut self, message: &mut Value) {
        self.seq += 1;
        if self.numbered {
            add_meta(&mut message["params"], json!({"seq": self.seq}));
        }
    }
    fn hold(&mut self, out: &Out, message: Value) {
        let line = Out::line(&message);
        // Written while held, so that the numbers go out in order.
        out.write(&line);
        self.bytes += line.len();
        self.held.push_back((self.seq, message, line.len()));
        while self.bytes > self.limit
            && let Some((.., size)) = self.held.pop_front()
        {
            self.bytes -= size;
        }
    }
    fn send(&mut self, out: &Out, mut message: Value) {
        self.number(&mut message);
        self.hold(out, message);
    }
    fn update(&mut self, out: &Out, session: &str, update: Value) {
        let params = json!({"sessionId": session, "update": update});
        self.send(
            out,
            json!({"jsonrpc": "2.0", "method": "session/update", "params": params}),
        );
    }
    fn notify(&mut self, out: &Out, method: &str, params: Value) {
        self.send(
            out,
            json!({"jsonrpc": "2.0", "method": method, "params": params}),
        );
    }
    /// Sends request `method`, open until `settled` or `withdraw`.
    fn request(
        &mut self,
        out: &Out,
        method: &str,
        params: Value,
    ) -> (Value, mpsc::Receiver<Value>) {
        let (id, answered) = out.register();
        let mut message = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        self.number(&mut message);
        self.open = Some(message.clone());
        self.hold(out, message);
        (id, answered)
    }
    fn settled(&mut self) {
        self.open = None;
    }
    /// Withdraws request `id`, whose answer is no longer waited for.
    fn withdraw(&mut self, out: &Out, id: &Value) {
        out.forget(id);
        self.open = None;
        self.notify(out, "$/cancel_request", json!({"requestId": id}));
    }
    /// A turn begins: what was held before it goes.
    fn turn_starts(&mut self) {
        self.held.clear();
        self.bytes = 0;
        self.question = None;
    }
    /// `events`' result: the messages after `since`, and whether none of them was dropped.
    fn events(&self, since: u64) -> Value {
        let earliest = self.held.front().map_or(self.seq + 1, |(seq, ..)| *seq);
        let events: Vec<&Value> = (self.held.iter())
            .filter(|(seq, ..)| *seq > since)
            .map(|(_, message, _)| message)
            .collect();
        json!({"events": events, "complete": since + 1 >= earliest, "seq": self.seq})
    }
}

struct Connection {
    out: Out,
    /// The options each session starts with.
    arguments: Vec<String>,
    saved: Saved,
    /// The threads of closed sessions, which may still be ending their turns.
    closed: Vec<JoinHandle<()>>,
    initialized: bool,
    /// The client offered `session.notices`.
    notices: bool,
    /// The client offered `session.compaction`.
    compaction: bool,
    /// The client offered `elicitation.form`.
    forms: bool,
    /// The client offered `session.configOptions.boolean`.
    booleans: bool,
    /// The client knows Scramjet's extensions (`_meta["io.github.leanandmean.scramjet"]`).
    scramjet: bool,
    terminals: Terminals,
    /// The client's name, as `initialize` gave it, for its sessions' live records.
    client: String,
    sign_in: sign_in::SignIn,
    sessions: HashMap<String, Handle>,
    /// The ids sessions took later (a next step's fresh session), each with the one `sessions`
    /// holds it under.
    renamed: Renamed,
    /// The sessions terminals hold that the client follows (`watch`), by id.
    watches: HashMap<String, watch::Watch>,
    /// Follows the display settings, for a client that knows the extensions.
    display: Option<display::Watcher>,
}

type Renamed = Arc<Mutex<HashMap<String, String>>>;

/// Where the sessions are saved.
enum Saved {
    /// `--no-session`.
    Nowhere,
    /// `--session-dir` or `sessionDir`, as given: relative to the session's folder.
    In(String),
    /// In each project's directory under the state directory.
    ByProject,
}

/// How many sessions a page of `session/list` holds.
const PAGE: usize = 50;

/// ACP's error for a session the agent does not know.
const UNKNOWN_SESSION: i64 = -32002;
/// The user's logins and the providers their settings' `models.json` files give, as
/// `set_api_key` and `api_keys` read them; else request `id` is answered with why not.
fn keyed_providers(
    out: &Out,
    id: &Value,
) -> Option<(scramjet::agent::login::Logins, scramjet::agent::Providers)> {
    let Some(logins) = scramjet::agent::login::Logins::user() else {
        out.error(
            id,
            INTERNAL_ERROR,
            "neither XDG_CONFIG_HOME nor HOME is set",
        );
        return None;
    };
    let providers =
        scramjet::agent::Providers::read(Settings::load().sources(), Some(logins.clone()));
    Some((logins, providers))
}

/// ACP's error for a request that needs a sign-in first, which `authMethods` offer.
const AUTH_REQUIRED: i64 = -32000;

/// `AUTH_REQUIRED`'s message, saying why.
fn auth_required(why: &str) -> String {
    format!("authentication required: {why}")
}

/// What this thread holds of a session that runs on its own.
struct Handle {
    jobs: mpsc::Sender<Job>,
    cancel: Arc<AtomicBool>,
    turn: Arc<Mutex<Turn>>,
    thread: JoinHandle<()>,
    /// The project, where `bash` runs its commands.
    root: PathBuf,
    log: Shared,
}

/// A prompt sent during a turn, as text, with the id of its request.
struct Queued {
    text: String,
    id: Value,
}

/// The texts of `queued`.
fn texts(queued: Vec<Queued>) -> Vec<String> {
    queued.into_iter().map(|queued| queued.text).collect()
}

/// A session's turn, as both threads see it.
#[derive(Default)]
struct Turn {
    running: bool,
    /// Prompts sent while it runs, for the agent to take: `messages.steering` before its next
    /// request, `messages.follow_ups` when it would end.
    messages: Messages<Queued>,
    /// The requests of those prompts, answered when the turn ends.
    waiting: Vec<Value>,
    /// The client held the countdown of the next-step list open (`hold`).
    held: bool,
    /// Config options and names the client set while it runs, which the session takes at its
    /// next pause.
    configuring: Vec<Configure>,
    /// What stops the `bash` command running, if one runs.
    bash: Option<Arc<AtomicBool>>,
    /// The `bash` commands that ended while it ran, added to the conversation when it ends.
    shells: Vec<Shell>,
}

/// How the client shows a command's output.
#[derive(Clone, Copy, PartialEq)]
enum Terminals {
    /// As the call's text content.
    Text,
    /// As a terminal, from `_meta.terminal_output` (Zed's `clientCapabilities._meta.terminal_output`).
    Meta,
    /// As a terminal, replaced by each update's `rawOutput.formatted_output` (JetBrains, which
    /// offers `_meta.terminal_output_delta`; its text content would show as the call's summary).
    Raw,
}

/// How `session/new`, `resume` and `load` start a session.
#[derive(Clone, Copy, PartialEq)]
enum Opening {
    New,
    Resume,
    /// Resumed, its current branch replayed before the answer.
    Load,
}

/// What a session's thread is sent while it waits between turns.
enum Job {
    /// Request `id`'s prompt.
    Prompt(Value, Prompt),
    Configure(Configure),
    /// Request `id`'s compaction, with its instructions.
    Compact(Value, String),
    /// Request `id`'s fork before the prompt at that line of the session file.
    Fork(Value, usize),
    /// Request `id`'s branch, with the name it is given, if any.
    Branch(Value, String),
    /// Request `id`'s move to the entry on that line, with the branch left summarized when
    /// a focus is given (empty for none).
    Navigate(Value, usize, Option<String>),
    /// `reload`, done when the sender is dropped.
    Reload(mpsc::Sender<()>),
    /// A `bash` command that ended between turns, to add to the conversation.
    Shell(Shell),
    /// A login or an API key saved or removed for that provider: its models are read again.
    Credentials(String),
    /// Request `id`'s `session/load` (true) or `resume` of the session open already.
    Reopen(Value, bool),
    /// Request `id`'s `mcp` action, on the server named or on all.
    Mcp(Value, McpAction, Option<String>),
}

/// What `mcp` does besides listing, as `/mcp reconnect`, `enable` and `disable`.
#[derive(Clone, Copy)]
enum McpAction {
    Reconnect,
    /// Enables them (true) or disables them.
    Enable(bool),
}

/// A `session/set_config_option` or `rename` request, answered once the session takes it.
struct Configure {
    id: Value,
    setting: Setting,
}

enum Setting {
    Option {
        option: String,
        value: Value,
    },
    Rename(String),
    /// `export_html`'s path, if given.
    Export(Option<String>),
    Tree,
    SystemPrompt,
    /// `set_label`'s entry and its label, `None` to take it away.
    Label(usize, Option<String>),
    Mcp,
    /// `sandbox`'s change, if any.
    Sandbox(Option<sandbox::Asked>),
}

impl Connection {
    fn receive(&mut self, line: &str) {
        let Ok(message) = serde_json::from_str::<Value>(line) else {
            return self.out.error(&Value::Null, PARSE_ERROR, "Parse error");
        };
        let id = message.get("id").cloned();
        let Some(method) = message.get("method").and_then(Value::as_str) else {
            if message.get("result").is_some() || message.get("error").is_some() {
                return self.out.answered(message);
            }
            let id = id.unwrap_or(Value::Null);
            return self.out.error(&id, INVALID_REQUEST, "Invalid request");
        };
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        let Some(id) = id else {
            return self.notified(method, &params);
        };
        if !self.initialized && method != "initialize" {
            return self.out.error(&id, INVALID_REQUEST, "initialize first");
        }
        match method {
            "initialize" => self.initialize(&id, &params),
            "session/new" => self.open(&id, &params, Opening::New),
            "session/resume" => self.open(&id, &params, Opening::Resume),
            "session/load" => self.open(&id, &params, Opening::Load),
            "session/list" => self.list(&id, &params),
            "session/close" => self.close(&id, &params),
            "session/delete" => self.delete(&id, &params),
            "session/prompt" => self.prompt(id, &params),
            "session/set_config_option" => self.set_config_option(&id, &params),
            HOLD => match self.hold(&params) {
                true => self.out.respond(&id, json!({})),
                false => self.unknown(&id, &params),
            },
            COMPACT => self.compact(id, &params),
            RENAME => self.rename(&id, &params),
            EXPORT => self.export(&id, &params),
            SPENT => self.usage(id),
            FORK => self.fork(&id, &params),
            BRANCH => self.branch(&id, &params),
            TREE => match self.handle(&params) {
                Some(handle) => Self::settle(handle, &id, Setting::Tree),
                None => self.unknown(&id, &params),
            },
            SYSTEM_PROMPT => match self.handle(&params) {
                Some(handle) => Self::settle(handle, &id, Setting::SystemPrompt),
                None => self.unknown(&id, &params),
            },
            NAVIGATE => self.navigate(id, &params),
            LABEL => self.label(&id, &params),
            RELOAD => self.reload(id),
            SET_API_KEY => self.set_api_key(id, &params),
            API_KEYS => self.api_keys(id),
            "authenticate" => (self.sign_in).authenticate(&self.out, id, &params, self.jobs()),
            "logout" => (self.sign_in).logout(&self.out, &id, &params, self.jobs()),
            BASH => self.bash(id, &params),
            STATE => self.state(&id, &params),
            EVENTS => self.events(&id, &params),
            MCP => self.mcp(id, &params),
            FILES => self.files(id, &params),
            SANDBOX => self.sandbox(&id, &params),
            LIVE_SESSIONS => self.out.respond(&id, json!({"sessions": live_sessions()})),
            watch::WATCH => self.watch(&id, &params),
            watch::UNWATCH => {
                let wanted = params["sessionId"].as_str().unwrap_or_default();
                if let Some(watch) = self.watches.remove(wanted) {
                    watch.stop();
                }
                self.out.respond(&id, json!({}));
            }
            ABORT_BASH => match self.abort_bash(&params) {
                true => self.out.respond(&id, json!({})),
                false => self.unknown(&id, &params),
            },
            _ => self.out.error(&id, METHOD_NOT_FOUND, "Method not found"),
        }
    }

    fn notified(&mut self, method: &str, params: &Value) {
        if method == "session/cancel"
            && let Some(handle) = self.handle(params)
        {
            let mut turn = lock(&handle.turn);
            if turn.running {
                turn.messages.take();
                handle.cancel.store(true, Ordering::Relaxed);
            }
        } else if method == HOLD {
            self.hold(params);
        } else if method == ABORT_BASH {
            self.abort_bash(params);
        } else if method == "$/cancel_request" {
            self.sign_in.cancel(&params["requestId"]);
        }
    }

    /// Follows the session a terminal holds that `params` names, read-only, in place of any
    /// earlier watch of it.
    fn watch(&mut self, id: &Value, params: &Value) {
        let wanted = params["sessionId"].as_str().unwrap_or_default().to_owned();
        if let Some(watch) = self.watches.remove(&wanted) {
            watch.stop();
        }
        let shown = watch::Shown {
            scramjet: self.scramjet,
            terminals: self.terminals,
        };
        if let Some(watch) = watch::start(&self.out, id, &wanted, shown) {
            self.watches.insert(wanted, watch);
        }
    }

    /// Where each session is sent its jobs.
    fn jobs(&self) -> Vec<mpsc::Sender<Job>> {
        self.sessions.values().map(|h| h.jobs.clone()).collect()
    }

    /// Stops the countdown of the next-step list open in the session `params` names; whether
    /// there is that session.
    fn hold(&self, params: &Value) -> bool {
        let Some(handle) = self.handle(params) else {
            return false;
        };
        lock(&handle.turn).held = true;
        true
    }

    /// Hands the option set to the session, which takes it at once between turns, else at the
    /// turn's next pause, as the full screen takes `/model` typed during a turn, and answers.
    fn set_config_option(&self, id: &Value, params: &Value) {
        let Some(handle) = self.handle(params) else {
            return self.unknown(id, params);
        };
        let Some(option) = params["configId"].as_str() else {
            return self.out.error(id, INVALID_PARAMS, "configId is required");
        };
        let setting = Setting::Option {
            option: option.to_owned(),
            value: params["value"].clone(),
        };
        Self::settle(handle, id, setting);
    }

    /// Names the session, as `/rename` does, at once between turns, else at the turn's next
    /// pause.
    fn rename(&self, id: &Value, params: &Value) {
        let Some(handle) = self.handle(params) else {
            return self.unknown(id, params);
        };
        let name = params["name"].as_str().unwrap_or_default().trim();
        if name.is_empty() {
            return self.out.error(id, INVALID_PARAMS, "name is required");
        }
        Self::settle(handle, id, Setting::Rename(name.to_owned()));
    }

    /// Writes the session's current branch as `/export` does, at once between turns, else at the
    /// turn's next pause.
    fn export(&self, id: &Value, params: &Value) {
        let Some(handle) = self.handle(params) else {
            return self.unknown(id, params);
        };
        let path = params["path"].as_str().filter(|path| !path.is_empty());
        Self::settle(handle, id, Setting::Export(path.map(str::to_owned)));
    }

    /// Answers with `/usage`'s summary as data, from a thread of its own, as it reads every saved
    /// session.
    fn usage(&self, id: Value) {
        let out = self.out.clone();
        std::thread::spawn(move || {
            let sessions = match scramjet::agent::state_directory() {
                Ok(state) => state.join("sessions"),
                Err(error) => return out.error(&id, INTERNAL_ERROR, &error.to_string()),
            };
            let history = scramjet::agent::usage::History::read(&sessions, Path::new(""));
            let now = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH))
                .map_or(0, |since| since.as_millis() as u64);
            out.respond(&id, super::usage::data(&history, now));
        });
    }

    /// The project's files and directories an `@` with `query` after it names, as the editor
    /// offers them, from a thread of its own, as the walk may take a while.
    fn files(&self, id: Value, params: &Value) {
        let Some(handle) = self.handle(params) else {
            return self.unknown(&id, params);
        };
        let Some(query) = params["query"].as_str().map(str::to_owned) else {
            return self.out.error(&id, INVALID_PARAMS, "query is required");
        };
        let quoted = params["quoted"].as_bool().unwrap_or(false);
        let (out, root) = (self.out.clone(), handle.root.clone());
        std::thread::spawn(move || {
            let entries: Vec<Value> = super::file_search::lookup(&root, &query, quoted)
                .into_iter()
                .map(|entry| {
                    json!({"value": entry.value, "label": entry.label, "path": entry.description})
                })
                .collect();
            out.respond(&id, json!({"entries": entries}));
        });
    }

    /// `/mcp`: the session's MCP servers, listed at the turn's next pause; `reconnect`, `enable`
    /// and `disable` a server, or all, are refused during a turn, as the full screen refuses them.
    fn mcp(&self, id: Value, params: &Value) {
        let action = match params["action"].as_str() {
            None => {
                return match self.handle(params) {
                    Some(handle) => Self::settle(handle, &id, Setting::Mcp),
                    None => self.unknown(&id, params),
                };
            }
            Some("reconnect") => McpAction::Reconnect,
            Some("enable") => McpAction::Enable(true),
            Some("disable") => McpAction::Enable(false),
            Some(other) => {
                let message = format!("no mcp action {other}: reconnect, enable or disable");
                return self.out.error(&id, INVALID_PARAMS, &message);
            }
        };
        let server = (params["server"].as_str()).filter(|name| !name.is_empty() && *name != "all");
        let job = Job::Mcp(id.clone(), action, server.map(str::to_owned));
        self.busy(&id, params, job);
    }

    /// `/sandbox`: the session's sandbox, after the change `params` gives, if any (at most one,
    /// `sandbox::KEYS`), made at the turn's next pause as the full screen makes it.
    fn sandbox(&self, id: &Value, params: &Value) {
        let change = match sandbox::asked(params) {
            Ok(change) => change,
            Err(message) => return self.out.error(id, INVALID_PARAMS, &message),
        };
        let Some(handle) = self.handle(params) else {
            return self.unknown(id, params);
        };
        Self::settle(handle, id, Setting::Sandbox(change));
    }

    /// Hands `setting` to the session, which takes it at once between turns, else at the turn's
    /// next pause, and answers request `id` then.
    fn settle(handle: &Handle, id: &Value, setting: Setting) {
        let configure = Configure {
            id: id.clone(),
            setting,
        };
        let mut turn = lock(&handle.turn);
        if turn.running {
            return turn.configuring.push(configure);
        }
        drop(turn);
        let _ = handle.jobs.send(Job::Configure(configure));
    }

    /// Compacts the session's conversation, as `/compact` does; refused during a turn, as the
    /// full screen refuses it. Prompts sent meanwhile wait for it, then run as a turn.
    fn compact(&self, id: Value, params: &Value) {
        let instructions = params["instructions"].as_str().unwrap_or_default();
        let job = Job::Compact(id.clone(), instructions.to_owned());
        self.busy(&id, params, job);
    }

    /// Moves the session's conversation to the entry `entryId`, as `/tree` does; with
    /// `summarize` (`true`, or the focus as a string) the branch left is summarized first.
    /// Refused during a turn; prompts sent meanwhile wait for it.
    fn navigate(&self, id: Value, params: &Value) {
        let Some(line) = params["entryId"].as_u64() else {
            return self.out.error(&id, INVALID_PARAMS, "entryId is required");
        };
        let focus = match &params["summarize"] {
            Value::Bool(true) => Some(String::new()),
            Value::String(focus) => Some(focus.trim().to_owned()),
            _ => None,
        };
        self.busy(&id, params, Job::Navigate(id.clone(), line as usize, focus));
    }

    /// Labels the entry `entryId`, or takes its label away (no `label`, or an empty one), at
    /// the turn's next pause.
    fn label(&self, id: &Value, params: &Value) {
        let Some(line) = params["entryId"].as_u64() else {
            return self.out.error(id, INVALID_PARAMS, "entryId is required");
        };
        let Some(handle) = self.handle(params) else {
            return self.unknown(id, params);
        };
        let label = (params["label"].as_str().map(str::trim))
            .filter(|label| !label.is_empty())
            .map(str::to_owned);
        Self::settle(handle, id, Setting::Label(line as usize, label));
    }

    /// Hands `job` to the session `params` names as its turn, unless one runs there:
    /// `session/cancel` stops it, and prompts sent meanwhile wait for it.
    fn busy(&self, id: &Value, params: &Value, job: Job) {
        let Some(handle) = self.handle(params) else {
            return self.unknown(id, params);
        };
        let mut turn = lock(&handle.turn);
        if turn.running {
            drop(turn);
            return self.out.error(id, INVALID_PARAMS, "a turn is running");
        }
        turn.running = true;
        lock(&handle.log).turn_starts();
        handle.cancel.store(false, Ordering::Relaxed);
        drop(turn);
        let _ = handle.jobs.send(job);
    }

    /// Continues in a new session before the prompt at `entryId`, as `/fork` does; refused
    /// during a turn, as the full screen refuses it.
    fn fork(&self, id: &Value, params: &Value) {
        let Some(line) = params["entryId"].as_u64() else {
            return self.out.error(id, INVALID_PARAMS, "entryId is required");
        };
        self.busy(id, params, Job::Fork(id.clone(), line as usize));
    }

    /// Continues in a new session with the whole conversation, as `/branch` does; refused during
    /// a turn.
    fn branch(&self, id: &Value, params: &Value) {
        let name = params["name"].as_str().unwrap_or_default().trim();
        self.between_turns(id, params, Job::Branch(id.clone(), name.to_owned()));
    }

    /// Reads the settings and what they name again in every session, as `/reload` does, and
    /// answers once all have; refused while a turn runs in any, as the full screen refuses it.
    fn reload(&self, id: Value) {
        let busy = |handle: &Handle| lock(&handle.turn).running;
        if self.sessions.values().any(busy) {
            return self.out.error(&id, INVALID_PARAMS, "a turn is running");
        }
        let (done, finished) = mpsc::channel();
        for handle in self.sessions.values() {
            let _ = handle.jobs.send(Job::Reload(done.clone()));
        }
        drop(done);
        let out = self.out.clone();
        std::thread::spawn(move || {
            while finished.recv().is_ok() {}
            out.respond(&id, json!({}));
        });
    }

    /// Saves the API key `params` gives in `auth.json` for its provider, one `/login` takes a key
    /// for, as `/login`'s key entry does; every session then reads its providers again, after
    /// its turn if one runs. The key is never echoed.
    fn set_api_key(&self, id: Value, params: &Value) {
        let (Some(provider), Some(key)) = (params["provider"].as_str(), params["key"].as_str())
        else {
            return self
                .out
                .error(&id, INVALID_PARAMS, "provider and key are required");
        };
        let (provider, key) = (provider.to_owned(), key.to_owned());
        let sessions = self.jobs();
        let out = self.out.clone();
        // Reading the providers may run their programs.
        std::thread::spawn(move || {
            let Some((logins, providers)) = keyed_providers(&out, &id) else {
                return;
            };
            if !(providers.keyed().iter()).any(|(name, _)| *name == provider) {
                let message = format!("no provider {provider:?} takes an API key");
                return out.error(&id, INVALID_PARAMS, &message);
            }
            let origins = providers.origins(&provider);
            if let Err(error) =
                scramjet::agent::login::save_key(&logins.auth, &provider, &key, origins)
            {
                let message = format!("the API key for {provider} was not saved: {error}");
                return out.error(&id, INVALID_PARAMS, &message);
            }
            for jobs in sessions {
                let _ = jobs.send(Job::Credentials(provider.clone()));
            }
            out.respond(&id, json!({}));
        });
    }

    /// Lists the providers `set_api_key` takes a key for, as `/login`'s API keys rows, each
    /// with where its key comes from now, never the key.
    fn api_keys(&self, id: Value) {
        let out = self.out.clone();
        std::thread::spawn(move || {
            let Some((_, providers)) = keyed_providers(&out, &id) else {
                return;
            };
            let listed: Vec<Value> = (providers.keyed().iter())
                .map(|(provider, from)| {
                    let (key, variable) = match from {
                        KeyFrom::Saved => (json!("saved"), None),
                        KeyFrom::Variable(variable) => (json!("variable"), Some(variable)),
                        KeyFrom::Entry => (json!("models.json"), None),
                        KeyFrom::Given => (json!("given"), None),
                        KeyFrom::Nowhere => (Value::Null, None),
                    };
                    let mut entry = json!({"provider": provider, "key": key});
                    if let Some(variable) = variable {
                        entry["variable"] = json!(variable);
                    }
                    entry
                })
                .collect();
            out.respond(&id, json!({"providers": listed}));
        });
    }

    /// Runs `command` in the session's project as `!` does, or `!!` with `exclude`, alongside
    /// its turn if one runs: its output goes into the conversation at once between turns, else
    /// when the turn ends, as the full screen adds a `!` typed during a turn. Answered when it
    /// ends, with its output, exit code and whether it was aborted; one at a time per session.
    fn bash(&self, id: Value, params: &Value) {
        let Some(handle) = self.handle(params) else {
            return self.unknown(&id, params);
        };
        let command = params["command"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_owned();
        if command.is_empty() {
            return self.out.error(&id, INVALID_PARAMS, "command is required");
        }
        let include = params["exclude"] != true;
        let cancel = Arc::<AtomicBool>::default();
        let mut turn = lock(&handle.turn);
        if turn.bash.is_some() {
            drop(turn);
            return self.out.error(&id, INVALID_PARAMS, "a command is running");
        }
        turn.bash = Some(cancel.clone());
        drop(turn);
        let (out, turn, jobs) = (self.out.clone(), handle.turn.clone(), handle.jobs.clone());
        let (root, scramjet, session) = (handle.root.clone(), self.scramjet, &params["sessionId"]);
        let log = handle.log.clone();
        let said = json!({"sessionId": session, "command": command, "include": include});
        let tell = move |params: &Value| {
            if scramjet {
                lock(&log).notify(&out, USER_COMMAND, params.clone());
            }
        };
        tell(&said);
        let (out, answered) = (self.out.clone(), id.clone());
        let ended = move |shell: Shell| {
            let result = ran(&shell.shown());
            let mut held = lock(&turn);
            held.bash = None;
            match held.running {
                true => held.shells.push(shell),
                false => {
                    let _ = jobs.send(Job::Shell(shell));
                }
            }
            drop(held);
            let mut said = said;
            said["result"] = result.clone();
            tell(&said);
            out.respond(&answered, result);
        };
        let started = drive::run_bang(root, (command, include), cancel, |_| {}, ended);
        if let Err(error) = started {
            lock(&handle.turn).bash = None;
            let error = format!("cannot run the command: {error}");
            self.out.error(&id, INTERNAL_ERROR, &error);
        }
    }

    /// Stops the `bash` command running in the session `params` names, if one runs; whether
    /// there is that session.
    fn abort_bash(&self, params: &Value) -> bool {
        let Some(handle) = self.handle(params) else {
            return false;
        };
        if let Some(cancel) = &lock(&handle.turn).bash {
            cancel.store(true, Ordering::Relaxed);
        }
        true
    }

    /// What the session shows now, for a client that comes back.
    fn state(&self, id: &Value, params: &Value) {
        let Some(handle) = self.handle(params) else {
            return self.unknown(id, params);
        };
        let turn = lock(&handle.turn);
        let log = lock(&handle.log);
        let question = log.question.as_ref().filter(|_| !turn.running);
        let result = json!({
            "running": turn.running,
            "request": log.open,
            "question": question,
            "queue": {
                "steering": turn.messages.steering.iter().map(|queued| &queued.text).collect::<Vec<_>>(),
                "followUp": turn.messages.follow_ups.iter().map(|queued| &queued.text).collect::<Vec<_>>(),
            },
            "bash": turn.bash.is_some(),
            "configOptions": log.options,
            "ask": log.asks,
            "sandbox": log.sandbox,
            "usage": log.usage,
            "contextFiles": log.context_files,
            "seq": log.seq,
        });
        drop((log, turn));
        self.out.respond(id, result);
    }

    /// The messages the session sent after `since` that are held, since its turn began.
    fn events(&self, id: &Value, params: &Value) {
        let Some(handle) = self.handle(params) else {
            return self.unknown(id, params);
        };
        let Some(since) = params["since"].as_u64() else {
            return self.out.error(id, INVALID_PARAMS, "since is required");
        };
        let result = lock(&handle.log).events(since);
        self.out.respond(id, result);
    }

    /// Hands `job` to the session `params` names unless a turn runs there.
    fn between_turns(&self, id: &Value, params: &Value, job: Job) {
        let Some(handle) = self.handle(params) else {
            return self.unknown(id, params);
        };
        if lock(&handle.turn).running {
            return self.out.error(id, INVALID_PARAMS, "a turn is running");
        }
        let _ = handle.jobs.send(job);
    }

    /// The error for the session `params` names, which this connection does not have open.
    fn unknown(&self, id: &Value, params: &Value) {
        let session = params["sessionId"].as_str().unwrap_or_default();
        self.out.unknown(id, session, "no such session");
    }

    /// The session `params` names, by any id it had.
    fn handle(&self, params: &Value) -> Option<&Handle> {
        let id = params["sessionId"].as_str()?;
        match lock(&self.renamed).get(id) {
            Some(first) => self.sessions.get(first),
            None => self.sessions.get(id),
        }
    }

    fn initialize(&mut self, id: &Value, params: &Value) {
        self.initialized = true;
        let capabilities = &params["clientCapabilities"];
        self.notices = capabilities["session"]["notices"].is_object();
        self.compaction = capabilities["session"]["compaction"].is_object();
        self.forms = capabilities["elicitation"]["form"].is_object();
        self.booleans = capabilities["session"]["configOptions"]["boolean"].is_object();
        self.scramjet = capabilities["_meta"]["io.github.leanandmean.scramjet"].is_object();
        self.terminals = match &capabilities["_meta"] {
            meta if meta["terminal_output"] == true => Terminals::Meta,
            meta if meta["terminal_output_delta"] == true => Terminals::Raw,
            _ => Terminals::Text,
        };
        self.sign_in = sign_in::SignIn::read(capabilities["elicitation"]["url"].is_object());
        let info = &params["clientInfo"];
        let named = (info["title"].as_str()).or(info["name"].as_str());
        if let Some(named) = named.map(str::trim).filter(|named| !named.is_empty()) {
            self.client = named.chars().take(80).collect();
        }
        let settings = Settings::load();
        let shown = display::of(&settings);
        let result = json!({
            "protocolVersion": PROTOCOL_VERSION,
            "agentCapabilities": {
                "loadSession": true,
                "sessionCapabilities": {"list": {}, "resume": {}, "close": {}, "delete": {}},
                "promptCapabilities": {"image": true, "audio": false, "embeddedContext": true},
                "mcpCapabilities": {"http": true, "sse": false},
                "auth": {"logout": {}},
            },
            "agentInfo": {
                "name": "scramjet",
                "title": "Scramjet",
                "version": env!("CARGO_PKG_VERSION"),
            },
            "authMethods": self.sign_in.advertised(),
            "_meta": {"io.github.leanandmean.scramjet":
                {"version": 1, "methods": EXTENSIONS, "display": shown}},
        });
        if self.scramjet && self.display.is_none() {
            let path = settings.path().map(Path::to_path_buf);
            self.display = Some(display::Watcher::start(self.out.clone(), path, shown));
        }
        self.out.respond(id, result);
    }

    /// Starts a session in the folder `params` names: a new one, or the saved one it names,
    /// which the client already shows when resumed, and is shown again when loaded.
    fn open(&mut self, id: &Value, params: &Value, opening: Opening) {
        let Some(cwd) = params["cwd"].as_str().map(PathBuf::from) else {
            return self.out.error(id, INVALID_PARAMS, "cwd is required");
        };
        if !cwd.is_absolute() || !cwd.is_dir() {
            let message = format!("cwd {} is not an absolute path to a folder", cwd.display());
            return self.out.error(id, INVALID_PARAMS, &message);
        }
        let servers = match mcp_servers(&params["mcpServers"]) {
            Ok(servers) => servers,
            Err(error) => return self.out.error(id, INVALID_PARAMS, &error),
        };
        let asked = match &params["_meta"]["io.github.leanandmean.scramjet"]["profile"] {
            Value::Null => None,
            given => match Profile::parse(given) {
                Ok(profile) => Some(profile),
                Err(error) => return self.out.error(id, INVALID_PARAMS, &error),
            },
        };
        if opening != Opening::New
            && let Some(handle) = self.handle(params)
        {
            if asked.is_some() {
                let message = "the session is open on this connection: close it first to give \
it another profile";
                return self.out.error(id, INVALID_PARAMS, message);
            }
            return self.reopen(id, handle, &cwd, opening == Opening::Load);
        }
        let named = match opening {
            Opening::New => match self.named(params, &cwd) {
                Ok(named) => named,
                Err(error) => return self.out.error(id, INVALID_PARAMS, &error),
            },
            Opening::Resume | Opening::Load => None,
        };
        let file = match opening {
            Opening::New => None,
            Opening::Resume | Opening::Load => match self.resumable(params, &cwd) {
                Ok(file) => Some(file),
                Err((UNKNOWN_SESSION, message)) => {
                    let session = params["sessionId"].as_str().unwrap_or_default();
                    return self.out.unknown(id, session, &message);
                }
                Err((code, message)) => return self.out.error(id, code, &message),
            },
        };
        let saved = match (&asked, &file) {
            (None, Some(file)) => match scramjet::agent::read_profile(file) {
                Ok(None) => None,
                Ok(Some(saved)) => match Profile::parse(&saved) {
                    Ok(profile) => Some(profile),
                    Err(error) => {
                        let message = format!("the session's saved profile: {error}");
                        return self.out.error(id, INVALID_PARAMS, &message);
                    }
                },
                Err(error) => return self.out.error(id, INTERNAL_ERROR, &error.to_string()),
            },
            _ => None,
        };
        let profile = (asked, saved);
        let (started, starts) = mpsc::channel::<Result<(String, PathBuf), (i64, String)>>();
        let (jobs, given) = mpsc::channel();
        let (cancel, turn) = (Arc::<AtomicBool>::default(), Arc::<Mutex<Turn>>::default());
        let log = Arc::new(Mutex::new(Log::new(self.scramjet)));
        let worker = Worker {
            out: self.out.clone(),
            notices: self.notices,
            compaction: self.compaction,
            forms: self.forms,
            booleans: self.booleans,
            scramjet: self.scramjet,
            terminals: self.terminals,
            client: self.client.clone(),
            renamed: self.renamed.clone(),
            cancel: cancel.clone(),
            turn: turn.clone(),
            log: log.clone(),
        };
        let (arguments, out, answered) = (self.arguments.clone(), self.out.clone(), id.clone());
        let directives = params["_meta"]["io.github.leanandmean.scramjet"]["directives"] != false;
        let thread = std::thread::spawn(move || {
            let (asked, kept) = profile;
            let profile = asked.clone().or(kept);
            let chosen = (file, named);
            let session = start_session(
                &arguments,
                &cwd,
                &servers,
                chosen,
                directives,
                profile.as_ref(),
            );
            let mut session = match session {
                Ok(session) => session,
                Err(error) => {
                    let _ = started.send(Err(error));
                    return;
                }
            };
            if let Some(asked) = &asked
                && let Err(error) = session.agent.record_profile(&asked.given)
            {
                let _ = started.send(Err((INTERNAL_ERROR, error.to_string())));
                return;
            }
            if opening == Opening::New
                && let Some(why) = session.agent.login_needed()
            {
                let _ = started.send(Err((AUTH_REQUIRED, auth_required(&why))));
                return;
            }
            let mut front = worker.front(session, servers, profile);
            front.live(State::Idle);
            if opening == Opening::Load {
                front.replay();
            }
            let shown = front.options();
            front.show(shown);
            // Answered here, so that the commands' update follows it.
            let result = front.opened();
            out.respond(&answered, result);
            let root = front.session.agent.root().to_path_buf();
            let _ = started.send(Ok((front.ui.session.clone(), root)));
            front.commands();
            front.ui.usage_of(&front.session.agent);
            for job in given {
                let (id, Prompt { text, images }) = match job {
                    Job::Prompt(id, prompt) => (id, prompt),
                    Job::Configure(configure) => {
                        front.configure_with(configure);
                        continue;
                    }
                    Job::Compact(id, instructions) => {
                        front.compact(&id, &instructions);
                        continue;
                    }
                    Job::Fork(id, line) => {
                        front.fork(&id, line);
                        continue;
                    }
                    Job::Branch(id, name) => {
                        front.branch(&id, &name);
                        continue;
                    }
                    Job::Navigate(id, line, focus) => {
                        front.navigate(id, line, focus.as_deref());
                        continue;
                    }
                    Job::Reload(_done) => {
                        front.reload();
                        continue;
                    }
                    Job::Mcp(id, action, server) => {
                        front.mcp(&id, action, server.as_deref());
                        continue;
                    }
                    Job::Shell(shell) => {
                        front.add_shells(vec![shell]);
                        continue;
                    }
                    Job::Credentials(provider) => {
                        front.credentials_changed(&provider);
                        continue;
                    }
                    Job::Reopen(id, load) => {
                        if load {
                            front.replay();
                        }
                        let shown = front.options();
                        front.show(shown);
                        front.ui.used = None;
                        front.ui.usage_of(&front.session.agent);
                        let result = front.opened();
                        out.respond(&id, result);
                        continue;
                    }
                };
                if let Some(why) = front.session.agent.login_needed() {
                    front.end_turn((&id, json!({})), Err((AUTH_REQUIRED, &auth_required(&why))));
                    continue;
                }
                if !images.is_empty() {
                    match Attached::images(&images) {
                        Ok(attached) => front.session.agent.attach(attached),
                        Err(error) => {
                            front.end_turn((&id, json!({})), Err((INVALID_PARAMS, &error)));
                            continue;
                        }
                    }
                }
                front.run((id, json!({})), Some(text), Start::Typed);
            }
        });
        match starts.recv() {
            Ok(Ok((session, root))) => {
                let handle = Handle {
                    jobs,
                    cancel,
                    turn,
                    thread,
                    root,
                    log,
                };
                self.sessions.insert(session, handle);
            }
            Ok(Err((code, error))) => self.out.error(id, code, &error),
            Err(_) => self
                .out
                .error(id, INTERNAL_ERROR, "the session failed to start"),
        }
    }

    /// `session/load` or `resume` of a session open on this connection: between turns it goes on
    /// as it is, its branch shown again when loaded; its MCP servers stay those it has.
    fn reopen(&self, id: &Value, handle: &Handle, cwd: &Path, load: bool) {
        let root = super::project_root(Some(cwd.to_owned())).unwrap_or_else(|_| cwd.to_owned());
        if root != handle.root {
            let message = format!(
                "the session is open in {}, not {}: close it first to resume it there",
                handle.root.display(),
                root.display()
            );
            return self.out.error(id, INVALID_PARAMS, &message);
        }
        if lock(&handle.turn).running {
            return self.out.error(id, INVALID_PARAMS, "a turn is running");
        }
        let _ = handle.jobs.send(Job::Reopen(id.clone(), load));
    }

    /// The id `session/new`'s `_meta` gives the session, which names its file, if any: one no
    /// session of this connection has and no file in its session directory.
    fn named(&self, params: &Value, cwd: &Path) -> Result<Option<String>, String> {
        let given = &params["_meta"]["io.github.leanandmean.scramjet"]["sessionId"];
        if given.is_null() {
            return Ok(None);
        }
        let valid = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        let wanted = (given.as_str())
            .filter(|id| (1..=128).contains(&id.len()) && id.chars().all(valid))
            .ok_or("_meta sessionId must be 1 to 128 letters, digits, '-' or '_'")?;
        if self.handle(&json!({"sessionId": wanted})).is_some() {
            return Err(format!("session {wanted} is open on this connection"));
        }
        let directory = match &self.saved {
            Saved::Nowhere => return Err("--no-session: no session file to name".into()),
            Saved::In(directory) => super::given_path(directory, cwd),
            Saved::ByProject => {
                let root = super::project_root(Some(cwd.to_owned()))?;
                scramjet::agent::session_directory(&root).map_err(|e| e.to_string())?
            }
        };
        let file = directory.join(format!("{wanted}.jsonl"));
        if std::fs::symlink_metadata(&file).is_ok() {
            return Err(format!(
                "session {wanted} exists ({}): resume or load it instead",
                file.display()
            ));
        }
        Ok(Some(wanted.to_owned()))
    }

    /// The file of the saved session `params` names, to resume in `cwd`: a session with a
    /// conversation, not open on this connection. One of another project's goes on in `cwd`, as
    /// ACP's `cwd` says, its file staying where it is.
    fn resumable(&self, params: &Value, cwd: &Path) -> Result<PathBuf, (i64, String)> {
        let invalid = |message: String| (INVALID_PARAMS, message);
        let wanted = params["sessionId"].as_str().unwrap_or_default();
        // An id names a file, so it never holds a path.
        let valid = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        if wanted.is_empty() || !wanted.chars().all(valid) {
            return Err((UNKNOWN_SESSION, format!("no session {wanted:?}")));
        }
        let unknown = || (UNKNOWN_SESSION, format!("no saved session {wanted}"));
        let root = super::project_root(Some(cwd.to_owned())).map_err(invalid)?;
        let directories = match &self.saved {
            Saved::Nowhere => {
                return Err(invalid("--no-session: no saved sessions to resume".into()));
            }
            Saved::In(directory) => vec![super::given_path(directory, cwd)],
            Saved::ByProject => {
                let projects =
                    scramjet::agent::projects_directory().map_err(|e| invalid(e.to_string()))?;
                let mut directories = vec![
                    scramjet::agent::session_directory(&root)
                        .map_err(|e| invalid(e.to_string()))?,
                ];
                let others = std::fs::read_dir(projects).into_iter().flatten().flatten();
                directories.extend(others.map(|entry| entry.path()));
                directories
            }
        };
        let file = (directories.iter())
            .map(|directory| directory.join(format!("{wanted}.jsonl")))
            .find(|file| file.is_file())
            .ok_or_else(unknown)?;
        let info = scramjet::agent::Session::info(&file).map_err(|_| unknown())?;
        if info.item_count == 0 {
            return Err(unknown());
        }
        if let Some(holder) = super::live::holder(&file) {
            return Err(invalid(format!(
                "session {wanted} is open in {holder}: follow it with watch"
            )));
        }
        Ok(file)
    }

    /// `/resume`'s sessions, newest first, those of the folder `params` names or every
    /// project's, a page at a time.
    fn list(&self, id: &Value, params: &Value) {
        let cwd = params["cwd"].as_str().map(PathBuf::from);
        if cwd.as_ref().is_some_and(|cwd| !cwd.is_absolute()) {
            return self
                .out
                .error(id, INVALID_PARAMS, "cwd is not an absolute path");
        }
        let start = match params["cursor"].as_str().map(str::parse::<usize>) {
            None => 0,
            Some(Ok(start)) => start,
            Some(Err(_)) => return self.out.error(id, INVALID_PARAMS, "invalid cursor"),
        };
        let sessions = self.saved_sessions(cwd.as_deref());
        let page: Vec<Value> = (sessions.iter().skip(start).take(PAGE))
            .filter_map(listed_session)
            .collect();
        let mut result = json!({"sessions": page});
        if sessions.len() > start + PAGE {
            result["nextCursor"] = json!((start + PAGE).to_string());
        }
        self.out.respond(id, result);
    }

    /// The saved sessions with a conversation, newest first: those of the project `cwd`, else
    /// every project's. Unreadable ones are left out, as `/resume` leaves them.
    fn saved_sessions(&self, cwd: Option<&Path>) -> Vec<scramjet::agent::SessionInfo> {
        let root = cwd.map(|cwd| {
            super::project_root(Some(cwd.to_owned())).unwrap_or_else(|_| cwd.to_owned())
        });
        let directories = match &self.saved {
            Saved::Nowhere => Vec::new(),
            Saved::In(directory) => {
                let base = match cwd {
                    Some(cwd) => cwd.to_owned(),
                    None => std::env::current_dir().unwrap_or_default(),
                };
                vec![super::given_path(directory, &base)]
            }
            Saved::ByProject => match &root {
                Some(root) => scramjet::agent::session_directory(root)
                    .into_iter()
                    .collect(),
                None => (scramjet::agent::projects_directory().into_iter())
                    .flat_map(std::fs::read_dir)
                    .flatten()
                    .flatten()
                    .map(|entry| entry.path())
                    .collect(),
            },
        };
        let mut sessions: Vec<_> = (directories.iter())
            .flat_map(|directory| scramjet::agent::Session::list(directory).unwrap_or_default())
            .filter(|session| session.item_count > 0)
            .filter(|session| root.is_none() || session.root == root)
            .collect();
        sessions.sort_by(|a, b| (b.modified, &b.path).cmp(&(a.modified, &a.path)));
        sessions
    }

    /// Cancels the session's turn, as `session/cancel`, and lets it go; its file stays. A session
    /// not open is closed already.
    fn close(&mut self, id: &Value, params: &Value) {
        let wanted = params["sessionId"].as_str().unwrap_or_default();
        let first = lock(&self.renamed).get(wanted).cloned();
        let first = first.unwrap_or_else(|| wanted.to_owned());
        if let Some(handle) = self.sessions.remove(&first) {
            lock(&self.renamed).retain(|_, held| *held != first);
            let mut turn = lock(&handle.turn);
            if turn.running {
                turn.messages.take();
                handle.cancel.store(true, Ordering::Relaxed);
            }
            if let Some(bash) = &turn.bash {
                bash.store(true, Ordering::Relaxed);
            }
            drop(turn);
            drop(handle.jobs);
            self.closed.push(handle.thread);
        }
        self.out.respond(id, json!({}));
    }

    /// Removes a saved session as Ctrl+D in `/resume` does: to the trash when a `trash` command
    /// exists. One open on this connection is refused; one not found is deleted already (ACP).
    fn delete(&self, id: &Value, params: &Value) {
        let wanted = params["sessionId"].as_str().unwrap_or_default();
        let valid = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        if wanted.is_empty() || !wanted.chars().all(valid) {
            return self.out.respond(id, json!({}));
        }
        if self.handle(params).is_some() {
            let message = format!("session {wanted} is open: close it first");
            return self.out.error(id, INVALID_PARAMS, &message);
        }
        let directories = match &self.saved {
            Saved::Nowhere => Vec::new(),
            Saved::In(directory) => {
                let base = std::env::current_dir().unwrap_or_default();
                vec![super::given_path(directory, &base)]
            }
            Saved::ByProject => (scramjet::agent::projects_directory().into_iter())
                .flat_map(std::fs::read_dir)
                .flatten()
                .flatten()
                .map(|entry| entry.path())
                .collect(),
        };
        let file = (directories.iter())
            .map(|directory| directory.join(format!("{wanted}.jsonl")))
            .find(|file| file.is_file());
        match file.map(|file| scramjet::agent::Session::delete(&file)) {
            None | Some(Ok(_)) => self.out.respond(id, json!({})),
            Some(Err(error)) => {
                let message = format!("Failed to delete: {error}");
                self.out.error(id, INTERNAL_ERROR, &message)
            }
        }
    }

    fn prompt(&mut self, id: Value, params: &Value) {
        let Some(handle) = self.handle(params) else {
            return self.unknown(&id, params);
        };
        let prompt = match prompt_content(&params["prompt"]) {
            Ok(prompt) => prompt,
            Err(error) => return self.out.error(&id, INVALID_PARAMS, &error),
        };
        // With images the text goes after them, so it is never a command, as with `@` files.
        if prompt.images.is_empty()
            && let Some(builtin) = Builtin::parse(&prompt.text)
        {
            let name = prompt.text.split_whitespace().next().unwrap_or_default();
            let instead = match builtin {
                Builtin::Model(_) | Builtin::Effort(_) | Builtin::Autopilot(_) => {
                    "; session/set_config_option sets the model, thinking level and autopilot"
                        .to_owned()
                }
                Builtin::Compact(_) => format!("; {COMPACT} compacts"),
                Builtin::Rename(_) => format!("; {RENAME} renames"),
                Builtin::Export(_) => format!("; {EXPORT} exports"),
                Builtin::Usage(_) => format!("; {SPENT} gives the usage"),
                Builtin::SystemPrompt => format!("; {SYSTEM_PROMPT} gives it"),
                Builtin::Fork(_) => format!("; {FORK} forks"),
                Builtin::Branch(_) => format!("; {BRANCH} branches"),
                Builtin::Tree(_) => format!("; {TREE} lists the entries, {NAVIGATE} moves"),
                Builtin::Sandbox(_) | Builtin::AddDir(_) => format!("; {SANDBOX} changes it"),
                Builtin::Theme(_) => "; the client draws its own colors".to_owned(),
                _ => String::new(),
            };
            let message =
                format!("{name} is a built-in command, which ACP mode does not run{instead}");
            return self.out.error(&id, INVALID_PARAMS, &message);
        }
        let follow_up = params["_meta"]["io.github.leanandmean.scramjet"]["queue"] == "followUp";
        let mut turn = lock(&handle.turn);
        if turn.running {
            let text = match queued_text(prompt) {
                Ok(text) => text,
                Err(error) => {
                    drop(turn);
                    return self.out.error(&id, INVALID_PARAMS, &error);
                }
            };
            // Told under the turn's lock, so before the agent can take it.
            if self.scramjet {
                let queue = if follow_up { "followUp" } else { "steering" };
                let told = json!({"sessionId": params["sessionId"], "promptId": id,
                    "queue": queue});
                lock(&handle.log).notify(&self.out, QUEUED, told);
            }
            turn.messages.push(
                Queued {
                    text,
                    id: id.clone(),
                },
                follow_up,
            );
            turn.waiting.push(id);
            return;
        }
        turn.running = true;
        lock(&handle.log).turn_starts();
        handle.cancel.store(false, Ordering::Relaxed);
        drop(turn);
        let _ = handle.jobs.send(Job::Prompt(id, prompt));
    }

    /// At the end of input or SIGTERM: every turn cancelled, and each session's thread waited for, which
    /// writes its session file as it goes.
    fn end(self) {
        for (_, watch) in self.watches {
            watch.stop();
        }
        if let Some(display) = self.display {
            display.stop();
        }
        for handle in self.sessions.values() {
            handle.cancel.store(true, Ordering::Relaxed);
            if let Some(bash) = &lock(&handle.turn).bash {
                bash.store(true, Ordering::Relaxed);
            }
        }
        for (_, handle) in self.sessions {
            drop(handle.jobs);
            let _ = handle.thread.join();
        }
        for thread in self.closed {
            let _ = thread.join();
        }
    }
}

/// `bash`'s result for the command `shown`, as Scramjet 1's RPC gives it: what it printed, its
/// exit code (null when it did not exit), whether it was aborted, and why it failed otherwise.
fn ran(shown: &UserCommand) -> Value {
    let mut result = json!({"output": shown.output, "exitCode": null, "cancelled": false});
    match &shown.ending {
        Ending::Done => result["exitCode"] = json!(0),
        Ending::Exited(code) => result["exitCode"] = json!(code),
        Ending::Cancelled => result["cancelled"] = json!(true),
        Ending::Failed(why) => result["error"] = json!(why),
    }
    result
}

/// The JSON-RPC error for `error`: the client's when it named no entry of the session.
fn code(error: &AgentError) -> i64 {
    match error {
        AgentError::Session(error) if error.kind() == std::io::ErrorKind::InvalidInput => {
            INVALID_PARAMS
        }
        _ => INTERNAL_ERROR,
    }
}

/// An entry of the session tree as `tree` gives it: `entryId` its line in the session file, which
/// `fork` takes, `parentId` the listed entry it continues, `kind` and what that kind shows.
fn tree_entry(entry: &TreeEntry) -> Value {
    let mut listed = match &entry.item {
        TreeItem::Prompt(text) => json!({"kind": "prompt", "text": text}),
        TreeItem::Command(text) => json!({"kind": "command", "text": text}),
        TreeItem::Reply(text) => json!({"kind": "reply", "text": text}),
        TreeItem::Stopped(error) => json!({"kind": "stopped", "error": error}),
        TreeItem::Tool(name, summary) => {
            json!({"kind": "toolResult", "name": name, "summary": summary})
        }
        TreeItem::Call(name, summary) => {
            json!({"kind": "toolCall", "name": name, "summary": summary})
        }
        TreeItem::Compaction(tokens) => json!({"kind": "compaction", "tokensBefore": tokens}),
        TreeItem::BranchSummary(text) => json!({"kind": "branchSummary", "text": text}),
        TreeItem::Reasoning => json!({"kind": "reasoning"}),
        TreeItem::Model(model) => json!({"kind": "model", "model": model}),
        TreeItem::Effort(level) => json!({"kind": "thoughtLevel", "level": level}),
    };
    listed["entryId"] = json!(entry.line);
    listed["parentId"] = json!(entry.parent);
    listed["active"] = json!(entry.active);
    if let Some(label) = &entry.label {
        listed["label"] = json!(label.text);
    }
    listed
}

/// A saved session as `session/list` shows it: its title its name, else its first prompt's
/// first line; `_meta` its file, whether the title is a name (`named`), its conversation's
/// `itemCount`, its last reply's first line (`outcome`), its latest `completed` report's
/// `summary`, the session before it in its chain (`parentSession`) and the one it was forked
/// from (`forkedFrom`). One whose header names no project is left out, as ACP's `cwd` is
/// required.
fn listed_session(session: &scramjet::agent::SessionInfo) -> Option<Value> {
    let id = |path: &Path| Some(path.file_stem()?.to_str()?.to_owned());
    let mut listed = json!({
        "sessionId": id(&session.path)?,
        "cwd": session.root.as_ref()?,
        "updatedAt": utc_time(session.modified),
    });
    let named = session.name.as_ref().filter(|name| !name.trim().is_empty());
    let title = named.cloned().or_else(|| {
        Some(
            session
                .first_prompt
                .as_ref()?
                .lines()
                .next()?
                .trim()
                .to_owned(),
        )
    });
    if let Some(title) = title.filter(|title| !title.is_empty()) {
        listed["title"] = json!(title);
    }
    let mut meta = json!({
        "path": session.path,
        "named": named.is_some(),
        "itemCount": session.item_count,
    });
    if let Some(outcome) = &session.outcome {
        meta["outcome"] = json!(outcome);
    }
    if let Some(summary) = &session.summary {
        meta["summary"] = json!(summary);
    }
    if let Some(before) = session.continues.as_deref().and_then(id) {
        meta["parentSession"] = json!(before);
    }
    if let Some(parent) = session.parent.as_deref().and_then(id) {
        meta["forkedFrom"] = json!(parent);
    }
    listed["_meta"] = json!({"io.github.leanandmean.scramjet": meta});
    Some(listed)
}

/// The sessions the user's terminals and other ACP clients hold now, as `session/list` lists
/// them, each with its process (`pid`), its `state` (`idle`, `running` or `waiting`), `since`
/// when, and for an ACP client's its `client` name.
fn live_sessions() -> Vec<Value> {
    let mut sessions: Vec<Value> = (super::live::list().into_iter())
        .filter_map(|record| {
            let path = PathBuf::from(record["path"].as_str()?);
            let info = scramjet::agent::Session::info(&path).ok();
            let mut listed = info.as_ref().and_then(listed_session).unwrap_or_else(|| {
                json!({
                    "sessionId": record["sessionId"],
                    "cwd": record["cwd"],
                    "_meta": {"io.github.leanandmean.scramjet": {"path": path}},
                })
            });
            let since = std::time::Duration::from_millis(record["since"].as_u64()?);
            listed["pid"] = record["pid"].clone();
            listed["state"] = record["state"].clone();
            if record["client"].is_string() {
                listed["client"] = record["client"].clone();
            }
            listed["since"] = json!(utc_time(std::time::UNIX_EPOCH + since));
            Some(listed)
        })
        .collect();
    sessions.sort_by(|a, b| b["since"].as_str().cmp(&a["since"].as_str()));
    sessions
}

/// `at` in ISO 8601, in UTC to the second.
/// A saved timing (`{started, duration_ms, first_output_ms?}`) as ACP's updates give it:
/// `startedAt` in UTC to the millisecond, `durationMs`, and `firstOutputMs` when saved.
fn times(saved: &Value) -> Value {
    let started = saved["started"].as_u64().unwrap_or(0);
    let at = std::time::UNIX_EPOCH + Duration::from_millis(started);
    let stamp = utc_time(at);
    let started_at = format!("{}.{:03}Z", stamp.trim_end_matches('Z'), started % 1000);
    let mut shown = json!({"startedAt": started_at, "durationMs": saved["duration_ms"]});
    if saved["first_output_ms"].is_u64() {
        shown["firstOutputMs"] = saved["first_output_ms"].clone();
    }
    shown
}

fn utc_time(at: std::time::SystemTime) -> String {
    let seconds = (at.duration_since(std::time::UNIX_EPOCH)).map_or(0, |since| since.as_secs());
    let (year, month, day) = super::usage::civil_date((seconds / 86_400) as i64);
    let (hour, minute, second) = (seconds % 86_400 / 3600, seconds % 3600 / 60, seconds % 60);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// A session's config options, as ACP shows them: `model`, the providers' `models` grouped by
/// provider, the current model's first, as `/model` lists them; `thought_level`, the levels
/// Shift+Tab cycles through, for a model that has them; `autopilot`, a boolean for clients that
/// offer those, else `on` or `off`.
fn config_options(agent: &Agent, models: &[ModelOption], booleans: bool) -> Value {
    let current = agent.model();
    let provider = |model: &ModelOption| model.provider.clone().unwrap_or_default();
    let mut providers: Vec<String> = Vec::new();
    for model in models {
        if !providers.contains(&provider(model)) {
            providers.push(provider(model));
        }
    }
    if let Some(at) = (models.iter())
        .find(|model| model.reference() == current)
        .and_then(|model| providers.iter().position(|name| *name == provider(model)))
    {
        let first = providers.remove(at);
        providers.insert(0, first);
    }
    let groups: Vec<Value> = (providers.iter())
        .map(|name| {
            let options: Vec<Value> = (models.iter())
                .filter(|model| provider(model) == *name)
                .map(|model| {
                    let shown = model.name.as_deref().unwrap_or(&model.id);
                    json!({"value": model.reference(), "name": shown})
                })
                .collect();
            let (group, shown) = match name.is_empty() {
                true => ("_none", "Offered by no provider"),
                false => (name.as_str(), name.as_str()),
            };
            json!({"group": group, "name": shown, "options": options})
        })
        .collect();
    let mut options = vec![json!({
        "id": "model",
        "name": "Model",
        "category": "model",
        "type": "select",
        "currentValue": current,
        "options": groups,
    })];
    // A model with no levels keeps the option, with the model's own only: a client keeps every
    // option a session showed (ACP's "complete" state, as ACP's TCK reads it).
    let levels = agent.effort_levels();
    let (effort, mut values) = match agent.reasons() && !levels.is_empty() {
        true => (
            agent.effort().unwrap_or(DEFAULT_LEVEL),
            levels.iter().map(String::as_str).collect(),
        ),
        false => (DEFAULT_LEVEL, Vec::new()),
    };
    if !values.contains(&effort) {
        values.insert(0, effort);
    }
    let values: Vec<Value> = (values.into_iter())
        .map(|level| json!({"value": level, "name": level_name(level)}))
        .collect();
    // `default` alone is offered both for a model that does not reason and for one that
    // reasons with no levels, which `reasons` tells apart.
    options.push(json!({
        "id": "thought_level",
        "name": "Thinking",
        "category": "thought_level",
        "type": "select",
        "currentValue": effort,
        "options": values,
        "_meta": {"io.github.leanandmean.scramjet": {"reasons": agent.reasons()}},
    }));
    let mut option = json!({
        "id": "autopilot",
        "name": "Autopilot",
        "description": "When a command finishes, the next step it recommends runs after a \
            3-second countdown, unless you choose.",
        "category": "_autopilot",
    });
    let autopilot = agent.autopilot();
    match booleans {
        true => {
            option["type"] = json!("boolean");
            option["currentValue"] = json!(autopilot);
        }
        false => {
            option["type"] = json!("select");
            option["currentValue"] = json!(if autopilot { "on" } else { "off" });
            option["options"] = json!([{"value": "on", "name": "On"},
                {"value": "off", "name": "Off"}]);
        }
    }
    options.push(option);
    Value::Array(options)
}

/// `thought_level`'s value while no level is set, which leaves it to the model.
const DEFAULT_LEVEL: &str = "default";
/// The sandbox's mode when there is none, by Codex's name.
const FULL_ACCESS: &str = "danger-full-access";

/// A thinking level as the client shows it, in Scramjet's words: `none` is off.
fn level_name(level: &str) -> String {
    if level == DEFAULT_LEVEL {
        return "Model's default".to_owned();
    }
    let level = super::settings::scramjet_level(level);
    let mut chars = level.chars();
    (chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect()))
    .unwrap_or_default()
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A prompt as the client sent it.
struct Prompt {
    text: String,
    /// The images' bytes, decoded from base64.
    images: Vec<Vec<u8>>,
}

/// The text of a prompt's content blocks (text as given, an embedded resource's text under its
/// URI, a link's URI), and its images.
fn prompt_content(blocks: &Value) -> Result<Prompt, String> {
    let blocks = blocks
        .as_array()
        .ok_or("prompt must be an array of content blocks")?;
    let (mut parts, mut images) = (Vec::new(), Vec::new());
    for block in blocks {
        match block["type"].as_str() {
            Some("text") => parts.push(block["text"].as_str().unwrap_or_default().to_owned()),
            Some("resource") => {
                let resource = &block["resource"];
                let uri = resource["uri"].as_str().unwrap_or_default();
                let Some(text) = resource["text"].as_str() else {
                    return Err(format!(
                        "resource {uri} has no text; binary ones are not taken"
                    ));
                };
                parts.push(format!("{uri}:\n```\n{text}\n```"));
            }
            Some("resource_link") => {
                parts.push(block["uri"].as_str().unwrap_or_default().to_owned());
            }
            Some("image") => {
                let data = block["data"].as_str().ok_or("an image without data")?;
                let bytes =
                    scramjet::agent::decode_base64(data).ok_or("an image's data is not base64")?;
                images.push(bytes);
            }
            Some(other) => return Err(format!("{other} content is not taken")),
            None => return Err("a content block without a type".to_owned()),
        }
    }
    let text = parts.join("\n\n");
    Ok(Prompt { text, images })
}

/// A prompt queued during a turn, which takes text only: its images saved to temporary files
/// whose paths go before the text, as the full screen pastes an image.
fn queued_text(prompt: Prompt) -> Result<String, String> {
    let mut extensions = Vec::new();
    for (at, bytes) in prompt.images.iter().enumerate() {
        let mime = scramjet::agent::image_type(bytes)
            .ok_or_else(|| format!("image {} is not a PNG, JPEG, GIF or WebP image", at + 1))?;
        extensions.push(mime.trim_start_matches("image/"));
    }
    let directory = std::env::temp_dir().to_string_lossy().into_owned();
    let mut words = Vec::new();
    for (bytes, extension) in prompt.images.iter().zip(extensions) {
        let path = super::clipboard::save(bytes, extension, &directory)?;
        words.push(match path.contains(char::is_whitespace) {
            true => format!("\"{path}\""),
            false => path,
        });
    }
    if !prompt.text.is_empty() {
        words.push(prompt.text);
    }
    Ok(words.join(" "))
}

/// `/system-prompt` as data: the instructions by part, each with its estimated tokens, then the
/// tool definitions.
fn system_prompt(prompt: &scramjet::agent::context::SystemPrompt) -> Value {
    let parts: Vec<Value> = (prompt.parts.iter())
        .map(|part| {
            let section = match part.section {
                Section::Opening => "opening",
                Section::ContextFile => "contextFile",
                Section::Skills => "skills",
                Section::Directives => "directives",
                Section::Agents => "agents",
                Section::Commands => "commands",
                Section::Mcp => "mcp",
                Section::Sandbox => "sandbox",
                Section::Identity => "identity",
                Section::Environment => "environment",
            };
            json!({"section": section, "name": part.name, "text": part.text,
                "tokens": super::system_prompt::estimate(&part.text)})
        })
        .collect();
    json!({"sent": prompt.sent, "parts": parts, "tools": prompt.tools})
}

/// The MCP servers `session/new` gives: stdio ones `{name, command, args, env}`, HTTP ones
/// `{type: "http", name, url, headers}`, their variables and headers lists of `{name, value}`.
/// An MCP server as `mcp` lists it, with `state` how it is, or `None` when it is disabled: a
/// program by its name alone, as its arguments may hold a key, and a URL without its query.
fn mcp_entry(server: &McpServer, state: Option<&McpState>) -> Value {
    let mut entry = json!({"name": server.name});
    let transport = match &server.transport {
        McpTransport::Unset { entry, .. } => entry,
        transport => transport,
    };
    match transport {
        McpTransport::Program { command, .. } => entry["command"] = json!(command),
        McpTransport::Http { .. } | McpTransport::Unset { .. } => {
            entry["url"] = json!(server.address().1);
        }
    }
    let Some(state) = state else {
        entry["state"] = json!("disabled");
        return entry;
    };
    match state {
        McpState::Starting => entry["state"] = json!("starting"),
        McpState::Ready {
            tools,
            about,
            direct,
        } => {
            entry["state"] = json!("ready");
            entry["tools"] = json!(tools);
            entry["about"] = json!(about);
            entry["offered"] = match direct {
                Some(true) => json!("direct"),
                Some(false) => json!("search"),
                None => Value::Null,
            };
        }
        McpState::Failed(why) => {
            entry["state"] = json!("failed");
            entry["error"] = json!(why);
        }
    }
    entry
}

fn mcp_servers(servers: &Value) -> Result<Vec<McpServer>, String> {
    let servers = match servers {
        Value::Null => return Ok(Vec::new()),
        Value::Array(servers) => servers,
        _ => return Err("mcpServers must be a list of servers".to_owned()),
    };
    let pairs = |server: &Value, key: &str| -> Result<Vec<(String, String)>, String> {
        let Some(pairs) = server.get(key) else {
            return Ok(Vec::new());
        };
        let wrong = || format!("{key} must be a list of {{name, value}}");
        (pairs.as_array().ok_or_else(wrong)?.iter())
            .map(
                |pair| match (pair["name"].as_str(), pair["value"].as_str()) {
                    (Some(name), Some(value)) => Ok((name.to_owned(), value.to_owned())),
                    _ => Err(wrong()),
                },
            )
            .collect()
    };
    let mut taken: Vec<McpServer> = Vec::new();
    for server in servers {
        let name = (server["name"].as_str())
            .filter(|name| !name.trim().is_empty())
            .ok_or("an MCP server without a name")?;
        let given = |error: String| format!("MCP server {name}: {error}");
        let server = match server["type"].as_str() {
            None | Some("stdio") => {
                let command = (server["command"].as_str())
                    .filter(|command| !command.trim().is_empty())
                    .ok_or_else(|| given("command is required".to_owned()))?;
                let args = match &server["args"] {
                    Value::Null => Vec::new(),
                    Value::Array(args) => (args.iter())
                        .map(|arg| arg.as_str().map(str::to_owned))
                        .collect::<Option<_>>()
                        .ok_or_else(|| given("args must be a list of strings".to_owned()))?,
                    _ => return Err(given("args must be a list of strings".to_owned())),
                };
                let env = pairs(server, "env").map_err(given)?;
                McpServer {
                    name: name.to_owned(),
                    transport: McpTransport::Program {
                        command: command.to_owned(),
                        args,
                        env,
                    },
                }
            }
            Some("http") => {
                let url = server["url"].as_str().unwrap_or_default();
                let headers = pairs(server, "headers").map_err(given)?;
                McpServer::http(name, url, headers).map_err(given)?
            }
            Some(other) => return Err(given(format!("the {other} transport is not supported"))),
        };
        if taken.iter().any(|known| known.name == server.name) {
            return Err(given("given twice".to_owned()));
        }
        taken.push(server);
    }
    Ok(taken)
}

/// Starts a session in `cwd` with the options `arguments` give, as the full screen starts one,
/// named `id` when given, or continues the saved session `file`, with the client's MCP `servers` beside the settings' (in place of those of the same name,
/// and started though the settings disable that name), without Scramjet's directives unless
/// `directives` (`session/new`'s `_meta` `directives: false`), and with `profile` over the
/// options, whose reach refuses the session where the sandbox cannot start.
fn start_session(
    arguments: &[String],
    cwd: &Path,
    servers: &[McpServer],
    (file, id): (Option<PathBuf>, Option<String>),
    directives: bool,
    profile: Option<&Profile>,
) -> Result<Session, (i64, String)> {
    let failed = |error: String| (INTERNAL_ERROR, error);
    let mut options = (Options::parse(arguments.iter().map(OsString::from)).map_err(failed)?)
        .map_err(|_| failed("--help is not a session's option".into()))?;
    options.prompt.no_directives |= !directives;
    if let Some(profile) = profile {
        profile.apply(&mut options);
    }
    let choice = match (file, id, &options.start) {
        (Some(file), ..) => SessionChoice::Open(file),
        (None, Some(id), _) => SessionChoice::Named(id),
        (None, None, Launch::Unsaved) => SessionChoice::Unsaved,
        (None, None, _) => SessionChoice::New,
    };
    let root = super::project_root(Some(cwd.to_owned())).map_err(failed)?;
    let mut settings = Settings::load();
    settings.in_project(&root);
    settings.retries_given = options.retries;
    settings.set_run_mcp(super::run_mcp(&options).map_err(failed)?);
    settings.with_servers(servers);
    let session_dir = (options.session_dir.as_deref())
        .or(settings.session_dir.as_deref())
        .map(|directory| super::given_path(directory, cwd));
    let patterns = (options.models.clone()).unwrap_or_else(|| settings.enabled_models.clone());
    let source = match options.models {
        Some(_) => "--models",
        None => "settings: enabledModels",
    };
    let (mut agent, warnings) = super::start(
        options,
        (root, session_dir),
        choice,
        &settings,
        (&patterns, source),
    )
    .map_err(|error| match profile.and_then(Profile::model) {
        Some(model) if error.starts_with("--model ") => (
            INVALID_PARAMS,
            format!("profile.model: no model {model} is offered"),
        ),
        _ => failed(error),
    })?;
    for warning in warnings {
        eprintln!("scramjet: {warning}");
    }
    if let Some(profile) = profile {
        agent.set_keeps_grants(false);
        agent.set_profile(profile.given.clone());
        (profile.confine(&mut agent, &settings)).map_err(|error| (INVALID_PARAMS, error))?;
    }
    Ok(Session {
        agent,
        settings,
        scope: patterns,
        chosen: None,
        remembers: profile.is_none(),
    })
}

#[cfg(test)]
mod tests;
