//! A reply's tool calls: which run together, the approval question, the harness's own tools
//! (questions, reports, suggestions, model switches, delegations, publications), and the
//! coding tools and subagents.
use super::batch::{self, Batch, Ran, Waited};
use super::commands::Sets;
use super::providers::{ModelInfo, Providers};
use super::sandbox::Sandbox;
use super::skills::Skills;
use super::tools::{self, Approval, Call, Output};
use super::{
    Agent, AgentError, AgentUi, Answer, DIFF, FAILED, SUBAGENTS, ToolDetail, Usage, forge,
    get_command, hooks, mcp, permissions, publish, question, sandbox, status, subagent, suggest,
    switch,
};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// What a call does next.
pub(super) enum Called {
    /// Its output, and whether the turn ends after it.
    Done(Output, bool),
    /// It runs in the background.
    Running(Batch),
}

/// What `not_run` answers a call with.
pub(super) const NOT_RUN: &str =
    "Error: the turn was stopped before this tool call ran; it did not run.";

/// A reply's calls as the turn runs them, kept while it pauses (`AgentUi::pause`).
pub(super) struct Calls {
    items: Vec<Value>,
    run: Run,
    again: Again,
}

impl Calls {
    /// The reply's calls.
    pub(super) fn items(&self) -> &[Value] {
        &self.items
    }
}

/// What going back to a question asked among a reply's calls keeps of them (`Agent::navigate`).
#[derive(Default)]
pub(super) struct Again {
    /// The results the calls after the question had, added again rather than run again, by
    /// call id.
    pub kept: std::collections::HashMap<String, Value>,
    /// The summary of the branch left there, added after the calls' results.
    pub summary: Option<super::compaction::LeftSummary>,
}

impl Calls {
    /// The calls from `items` on to run again one after another, `ends` saying whether every
    /// call before them ended the turn.
    pub(super) fn again(items: Vec<Value>, ends: bool, again: Again) -> Self {
        let run = Run::OneByOne {
            next: 0,
            ends,
            running: None,
        };
        Self { items, run, again }
    }

    /// Whether the call `id` is among them.
    pub(super) fn has(&self, id: &str) -> bool {
        (self.items.iter()).any(|item| item["call_id"].as_str() == Some(id))
    }

    /// Those of the calls running now.
    pub(super) fn running(&mut self) -> Option<&mut Batch> {
        match &mut self.run {
            Run::Together(batch) => Some(batch),
            Run::OneByOne { running, .. } => running.as_mut(),
        }
    }
}

enum Run {
    Together(Batch),
    /// One after another: the next to start, whether every call so far ends the turn, and the
    /// one running in the background.
    OneByOne {
        next: usize,
        ends: bool,
        running: Option<Batch>,
    },
}

impl Agent {
    /// The calls of a reply that run at the same time, as Pi runs them: when there are several
    /// and each is a coding tool or `subagent` that asks no approval question. Otherwise they
    /// run one after another, as the user's questions, the command's reports and delegations and
    /// the publications (sequential in Scramjet too) need.
    pub(super) fn together<'a>(&self, calls: &'a [Value]) -> Option<Vec<Call<'a>>> {
        let parsed: Vec<Call> = calls
            .iter()
            .map(Call::parse)
            .collect::<Result<_, _>>()
            .ok()?;
        let offered = self.offered();
        let runs = |call: &Call| {
            let tool = (call.name == subagent::NAME || tools::CODING_TOOLS.contains(&call.name))
                && offered.contains(&call.name);
            tool && self.question_for(call).is_none()
        };
        (parsed.len() > 1 && parsed.iter().all(runs)).then_some(parsed)
    }

    /// The question `--ask` asks before `call` runs.
    fn question_for(&self, call: &Call) -> Option<String> {
        match call.approval(&self.config.root) {
            Approval::Ask(question) if self.config.ask => Some(question),
            _ => None,
        }
    }

    /// What the agent's coding tools and subagents take from it now, theirs while they run.
    fn kit(&self) -> Kit {
        Kit {
            providers: self.config.providers.clone(),
            retries: self.config.retries,
            model: self.config.model.clone(),
            info: self.info.clone(),
            effort: self.effort().map(str::to_owned),
            max_output_tokens: self.config.max_output_tokens,
            compacting: self.config.compacting,
            root: self.config.root.clone(),
            cache_key: self.session.id(),
            user_agents: self.agents_directories.clone(),
            claude: self.config.claude_code,
            sets: self.sets.clone(),
            skills: self.skills.clone(),
            agent_directory: self.agent_directory.clone(),
            approvals: self.approvals.clone(),
            rates: self.rates.clone(),
            worktrees: self.worktrees.clone(),
            coding_tools: match self.command_line_tools() {
                Some(tools) => tools.into_iter().map(str::to_owned).collect(),
                None => self.config.tools.clone(),
            },
            hide_credentials: self.hide_credentials,
            asks_for_writes: self.config.sandbox.is_some() && self.offers(permissions::NAME),
            offline: self.offline && self.config.sandbox.is_none(),
            reads: self.reads.clone(),
            writable: match &self.config.sandbox {
                Some(sandbox) => sandbox.writable_roots(&self.config.root),
                None => (self.writable.iter())
                    .filter(|path| path.is_dir())
                    .cloned()
                    .collect(),
            },
            subagents: self.subagents.clone(),
            sandbox: self.config.sandbox.clone(),
            mcp: self.mcp.clone(),
            scratch: self.scratch.clone(),
            hooks: self.bound_hooks(),
        }
    }

    /// The settings' hooks with what their input says of the session, if there are any.
    pub(super) fn bound_hooks(&self) -> Option<hooks::Bound> {
        (!self.hooks.is_empty() && !super::bare()).then(|| hooks::Bound {
            hooks: self.hooks.clone(),
            session_id: self.session.id(),
            transcript: self.session.path().to_owned(),
            mode: match self.config.ask {
                true => "default",
                false => "bypassPermissions",
            },
            project: self.config.root.clone(),
            agent: None,
            stopped: self.hook_stop.clone(),
            crons: (self.recurring.iter())
                .map(|looping| {
                    json!({"id": "loop", "schedule": looping.schedule(), "recurring": true,
                        "prompt": hooks::capped(&looping.prompt)})
                })
                .collect(),
        })
    }

    /// Runs a coding tool's `call` as the agent's calls run, without their display:
    /// `ui` sees only what it tells or asks the user.
    pub(super) fn run_aside(
        &self,
        call: &Call,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Output {
        let kit = self.kit();
        kit.tools()
            .run_tool(call, &mut super::ui::Aside(ui), cancel)
            .0
    }

    /// Runs a call as `Tools::run` does.
    fn runner(&self) -> batch::Run {
        let kit = self.kit();
        Arc::new(
            move |call: &Call, ui: &mut dyn AgentUi, cancel: &AtomicBool| {
                kit.tools().run(call, ui, cancel)
            },
        )
    }

    /// Starts running a reply's `calls`: together when they can (`together`), else one after
    /// another.
    pub(super) fn start_calls(&self, calls: Vec<Value>, ui: &mut dyn AgentUi) -> Calls {
        self.hook_stop.take();
        let run = match self.together(&calls) {
            Some(_) => {
                let together = ui.running_calls(calls.len());
                let batch = Batch::start(
                    calls.clone(),
                    &self.config.root,
                    self.runner(),
                    together,
                    true,
                );
                Run::Together(batch)
            }
            None => Run::OneByOne {
                next: 0,
                ends: true,
                running: None,
            },
        };
        Calls {
            items: calls,
            run,
            again: Again::default(),
        }
    }

    /// Runs `calls` on to their end, adding their results; returns whether the turn ends after
    /// them, as it does when every call ends it (as in Pi). A tool's hook saying `continue:
    /// false` leaves the calls after its own not run (`hook_stop`), for the turn to end on. When `ui` asks for a pause, the
    /// calls are kept in `self.calls` and the turn returns `AgentError::Paused`, those running
    /// going on meanwhile.
    pub(super) fn run_calls(
        &mut self,
        calls: Calls,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Result<bool, AgentError> {
        let Calls {
            items,
            run,
            mut again,
        } = calls;
        match run {
            Run::Together(mut batch) => {
                let ran = match batch.wait(ui, cancel) {
                    Waited::Ended(ran) => ran,
                    Waited::Paused => {
                        let run = Run::Together(batch);
                        self.calls = Some(Calls { items, run, again });
                        return Err(AgentError::Paused);
                    }
                };
                for (item, (output, usage, ran)) in items.iter().zip(ran) {
                    self.usage.add(&usage);
                    self.add_result(item, &output, ran, ui)?;
                }
                if cancel.load(Ordering::Relaxed) {
                    return Err(AgentError::Cancelled);
                }
                Ok(false)
            }
            Run::OneByOne {
                mut next,
                mut ends,
                mut running,
            } => {
                while let Some(item) = items.get(next) {
                    let id = item["call_id"].as_str().unwrap_or_default();
                    if let Some(output) = again.kept.remove(id) {
                        super::show_items(&[item.clone(), output.clone()], Some(self.root()), ui);
                        ends &= ended(item, &output);
                        self.replay(item, &output);
                        self.add_shown(output, ui)?;
                        next += 1;
                        continue;
                    }
                    let start = Ran::start();
                    let called = match running.take() {
                        Some(batch) => Called::Running(batch),
                        None => self.call(item, ui, cancel),
                    };
                    let (output, ends_turn, ran) = match called {
                        Called::Done(output, ends_turn) => (output, ends_turn, Some(start.end())),
                        Called::Running(mut batch) => match batch.wait(ui, cancel) {
                            Waited::Ended(mut ran) => {
                                let (output, usage, ran) = ran.pop().expect("one call");
                                self.usage.add(&usage);
                                (output, false, ran)
                            }
                            Waited::Paused => {
                                let running = Some(batch);
                                let run = Run::OneByOne {
                                    next,
                                    ends,
                                    running,
                                };
                                self.calls = Some(Calls { items, run, again });
                                return Err(AgentError::Paused);
                            }
                        },
                    };
                    ends &= ends_turn;
                    self.add_result(item, &output, ran, ui)?;
                    next += 1;
                    if self.hook_stop.is_set() {
                        for item in &items[next..] {
                            self.not_run(item, ui)?;
                        }
                        break;
                    }
                    if cancel.load(Ordering::Relaxed) {
                        // Every call gets a result, as in Pi, or the next request is refused.
                        for item in &items[next..] {
                            self.not_run(item, ui)?;
                        }
                        if let Some(left) = again.summary {
                            self.add_branch_summary(&left)?;
                        }
                        return Err(AgentError::Cancelled);
                    }
                }
                if let Some(left) = again.summary {
                    self.add_branch_summary(&left)?;
                }
                Ok(ends)
            }
        }
    }

    /// Does again what the call `item`, kept with its earlier `output` rather than run again,
    /// did to the turn's state as it ran: a question's answer to the active command, and a
    /// delegation's place in the cycle check.
    fn replay(&mut self, item: &Value, output: &Value) {
        if output[super::FAILED] == true {
            return;
        }
        let Ok(call) = Call::parse(item) else { return };
        match call.name {
            question::NAME => {
                let answer: Value = (output["output"].as_str())
                    .and_then(|text| serde_json::from_str(text).ok())
                    .unwrap_or_default();
                if answer.get("parked").is_some() {
                    self.lifecycle.wait();
                    self.suggestion = suggest::Pending::Reply;
                } else if answer["cancelled"] == true {
                    self.lifecycle.wait();
                } else if ["confirmed", "selected", "typed"]
                    .iter()
                    .any(|field| answer.get(field).is_some())
                {
                    self.lifecycle.answered();
                }
            }
            get_command::NAME => {
                if let Ok((name, args)) = get_command::given(&call.arguments) {
                    self.retrieved.push((name.to_owned(), args.to_owned()));
                }
            }
            _ => {}
        }
    }

    /// Adds `output` as the result of the call `item`, with what is shown of it on a resume and
    /// how long it ran.
    pub(super) fn add_result(
        &mut self,
        item: &Value,
        output: &Output,
        ran: Option<Ran>,
        ui: &mut dyn AgentUi,
    ) -> Result<(), AgentError> {
        let mut result =
            json!({"type":"function_call_output","call_id":item["call_id"],"output":output.sent()});
        if output.failed {
            result[FAILED] = json!(true);
        }
        if let Some(ran) = ran {
            result[super::TIMING] = ran.saved();
        }
        match &output.detail {
            Some(ToolDetail::Diff(diff)) => result[DIFF] = json!(diff),
            Some(ToolDetail::Subagents(children)) => {
                result[SUBAGENTS] = serde_json::to_value(children).unwrap_or_default()
            }
            _ => {}
        }
        let spent = result.get(SUBAGENTS).is_some();
        self.add_shown(result, ui)?;
        if spent {
            ui.usage(
                self.session_tokens(),
                self.context_tokens(),
                self.output_rate(),
            );
        }
        Ok(())
    }

    /// Answers a call of a reply whose turn stopped before it ran.
    pub(super) fn not_run(&mut self, item: &Value, ui: &mut dyn AgentUi) -> Result<(), AgentError> {
        let name = item["name"].as_str().unwrap_or_default();
        let call = Call::parse(item).ok();
        let summary = call.as_ref().map(Call::summary).unwrap_or_default();
        if let Some(call) = &call {
            ui.tool_input(
                item["call_id"].as_str().unwrap_or_default(),
                &call.arguments,
            );
        }
        let compact = call.and_then(|call| call.compact(&self.config.root));
        ui.tool_call(name, &summary, compact.as_ref());
        ui.tool_result(name, NOT_RUN, None, true);
        self.add_shown(
            json!({"type":"function_call_output","call_id":item["call_id"],
            "output":NOT_RUN,FAILED:true}),
            ui,
        )
    }

    /// Runs a tool call, after any approval; also says whether the turn ends after it, as a
    /// question the user cancelled or is to answer at the prompt ends it.
    pub(super) fn call(
        &mut self,
        item: &Value,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> Called {
        let failure = |text: String| Output {
            text,
            detail: None,
            failed: true,
            images: Vec::new(),
        };
        let call = match Call::parse(item) {
            Ok(call) => call,
            Err(error) => {
                let output = format!("Error: {error}");
                ui.tool_result(item["name"].as_str().unwrap_or(""), &output, None, true);
                return Called::Done(failure(output), false);
            }
        };
        let compact = call.compact(&self.config.root);
        let runs = call.name == subagent::NAME
            || tools::CODING_TOOLS.contains(&call.name)
            || [mcp::SEARCH, mcp::CALL].contains(&call.name);
        // A call that runs in the background shows in its place, under what the session shows
        // while the turn pauses for the user's commands.
        let together = runs && self.offers(call.name) && ui.running_calls(1);
        if together {
            ui.of_call(Some(0));
        }
        ui.tool_input(
            item["call_id"].as_str().unwrap_or_default(),
            &call.arguments,
        );
        ui.tool_call(call.name, &call.summary(), compact.as_ref());
        if !self.offers(call.name) {
            let output = tools::not_found(call.name, &self.offered());
            ui.tool_result(call.name, &output, None, true);
            return Called::Done(failure(output), false);
        }
        if call.name == question::NAME {
            let (output, ends) = ask(&call.arguments, &mut self.lifecycle, ui);
            let freetext = question::Question::parse(&call.arguments)
                .is_ok_and(|question| question.kind == question::Kind::Freetext);
            if freetext {
                self.suggestion = suggest::Pending::Reply;
            }
            return Called::Done(output, ends);
        }
        if call.name == status::NAME && self.lifecycle.active().is_some() {
            let (text, failed, ends) = match self.lifecycle.report(&call.arguments) {
                status::Reported::Answer(text, failed, ends) => (text, failed, ends),
                status::Reported::Abandon(abandon) => {
                    ui.question(&abandon.message());
                    let choices = status::Abandon::choices();
                    let chosen = ui.confirm(&abandon.title(), &choices, Some(1));
                    self.lifecycle.abandon(&abandon, chosen)
                }
            };
            ui.tool_result(call.name, &text, None, failed);
            let output = Output {
                text,
                detail: None,
                failed,
                images: Vec::new(),
            };
            return Called::Done(output, ends);
        }
        if call.name == status::NAME {
            let shows = ui.offers_suggestions();
            let (commands, pending) = (&self.commands, &self.suggestion);
            let (text, failed, ends) = match suggest::run(&call.arguments, commands, shows, pending)
            {
                Ok((suggested, text)) => {
                    self.suggestion = suggest::Pending::Steps(suggested);
                    (text, false, true)
                }
                Err((text, failed)) => (text, failed, false),
            };
            ui.tool_result(call.name, &text, None, failed);
            let output = Output {
                text,
                detail: None,
                failed,
                images: Vec::new(),
            };
            return Called::Done(output, ends);
        }
        if call.name == switch::NAME {
            let (text, failed) = match self.switch_model(&call.arguments) {
                switch::Switched::To(text) => {
                    ui.model_switched(self);
                    (text, false)
                }
                switch::Switched::Not(text, failed) => (text, failed),
            };
            ui.tool_result(call.name, &text, None, failed);
            let output = Output {
                text,
                detail: None,
                failed,
                images: Vec::new(),
            };
            return Called::Done(output, false);
        }
        if call.name == permissions::NAME {
            let output = self.request_permissions(&call.arguments, ui);
            ui.tool_result(call.name, &output.text, None, output.failed);
            return Called::Done(output, false);
        }
        if call.name == get_command::NAME {
            let agent = (get_command::given(&call.arguments).ok())
                .map(|(name, _)| name)
                .filter(|name| self.commands.get(name).is_none())
                .is_some_and(|name| self.kit().tools().is_agent(name));
            let active = self.lifecycle.active();
            let output = get_command::run(
                &call.arguments,
                &self.commands,
                active,
                &mut self.retrieved,
                &|_| agent,
            );
            ui.tool_result(call.name, &output.text, None, output.failed);
            return Called::Done(output, false);
        }
        if publish::TOOLS.contains(&call.name) {
            let policy = publish::Policy {
                commands: &self.commands,
                active: self.lifecycle.active(),
                root: &self.config.root,
                autonomy: self.autonomy.as_deref(),
            };
            let mut forge = forge::System {
                root: &self.config.root,
                cancel,
            };
            let output = publish::run(call.name, &call.arguments, &policy, ui, &mut forge, cancel);
            let detail = output.detail.as_ref();
            ui.tool_result(call.name, &output.text, detail, output.failed);
            return Called::Done(output, false);
        }
        let mut item = std::borrow::Cow::Borrowed(item);
        let question = self.question_for(&call);
        let permission = (question.is_some())
            .then(|| self.bound_hooks())
            .flatten()
            .map(|hooks| hooks.permission(&call, &self.config.root, ui, cancel));
        let answer = match (permission, question) {
            (Some(hooks::Permission::Deny(output)), _) => {
                ui.tool_result(call.name, &output.text, None, true);
                if together {
                    ui.of_call(None);
                }
                return Called::Done(output, false);
            }
            (Some(hooks::Permission::Allow(updated)), _) => {
                if let Some(mut arguments) = updated {
                    // A server's tool offered by its own name takes its own arguments.
                    if call.name == mcp::CALL && item["name"] != mcp::CALL {
                        arguments = arguments["arguments"].take();
                    }
                    item.to_mut()["arguments"] = json!(arguments.to_string());
                }
                Answer::Allow
            }
            (_, Some(question)) => {
                if let Some(arguments) = (call.name == mcp::CALL)
                    .then(|| mcp::unseen_arguments(&call.arguments))
                    .flatten()
                {
                    ui.question(&arguments);
                }
                ui.approve(&question, cancel)
            }
            _ => Answer::Allow,
        };
        if answer == Answer::AllowAll {
            self.config.ask = false;
        }
        if answer == Answer::Deny {
            let output = if cancel.load(Ordering::Relaxed) {
                "The user cancelled the turn before this tool call ran."
            } else {
                "The user denied this tool call."
            };
            ui.tool_result(call.name, output, None, true);
            if together {
                ui.of_call(None);
            }
            return Called::Done(failure(output.to_owned()), false);
        }
        if together {
            ui.of_call(None);
        }
        let (root, run) = (&self.config.root, self.runner());
        Called::Running(Batch::start(
            vec![item.into_owned()],
            root,
            run,
            together,
            false,
        ))
    }
}

/// What the agent's coding tools and subagents take from it, theirs while they run.
struct Kit {
    providers: Providers,
    retries: super::Retries,
    model: String,
    info: ModelInfo,
    effort: Option<String>,
    max_output_tokens: Option<u64>,
    compacting: super::Compacting,
    root: PathBuf,
    cache_key: String,
    user_agents: Vec<PathBuf>,
    claude: super::ClaudeCode,
    sets: Sets,
    skills: Skills,
    agent_directory: Option<PathBuf>,
    approvals: Option<PathBuf>,
    rates: Option<PathBuf>,
    worktrees: Option<PathBuf>,
    /// The coding tools of this run, which children take by default.
    coding_tools: Vec<String>,
    hide_credentials: bool,
    /// Whether the agent can ask for more of the sandbox's reach (`request_permissions`).
    asks_for_writes: bool,
    /// Whether commands are kept off the network with no sandbox (`Agent::set_offline`).
    offline: bool,
    reads: sandbox::Reads,
    /// The writable directories: the sandbox's (`Sandbox::writable_roots`), or those granted
    /// without one, which the reach re-opens.
    writable: Vec<PathBuf>,
    subagents: sandbox::Subagents,
    sandbox: Option<Sandbox>,
    mcp: Option<Arc<mcp::Servers>>,
    scratch: Arc<sandbox::Scratch>,
    hooks: Option<hooks::Bound>,
}

impl Kit {
    fn tools(&self) -> Tools<'_> {
        Tools {
            parent: subagent::Parent {
                providers: &self.providers,
                retries: self.retries,
                model: &self.model,
                info: &self.info,
                effort: self.effort.as_deref(),
                max_output_tokens: self.max_output_tokens,
                compacting: self.compacting,
                root: &self.root,
                cache_key: self.cache_key.clone(),
                sources: subagent::Sources {
                    user: &self.user_agents,
                    sets: &self.sets,
                    claude: self.claude,
                },
                skills: &self.skills,
                agent_directory: self.agent_directory.as_deref(),
                approvals: self.approvals.as_deref(),
                rates: self.rates.as_deref(),
                worktrees: self.worktrees.as_deref(),
                tools: &self.coding_tools,
                reads: &self.reads,
                subagents: &self.subagents,
                writable: self.writable.clone(),
                sandbox: self.sandbox.as_ref(),
                hooks: self.hooks.as_ref(),
            },
            hide_credentials: self.hide_credentials,
            asks_for_writes: self.asks_for_writes,
            offline: self.offline,
            sandbox: self.sandbox.as_ref(),
            mcp: self.mcp.as_deref(),
            scratch: &self.scratch,
        }
    }
}

/// What running coding tools and `subagent` calls takes from the agent.
pub(super) struct Tools<'a> {
    parent: subagent::Parent<'a>,
    hide_credentials: bool,
    asks_for_writes: bool,
    offline: bool,
    sandbox: Option<&'a Sandbox>,
    mcp: Option<&'a mcp::Servers>,
    /// What the agent's sandboxed commands have as `/tmp`.
    scratch: &'a Arc<sandbox::Scratch>,
}

impl Tools<'_> {
    /// Runs `call` between the hooks matching it and shows its result; with the usage of its
    /// children, if any.
    pub(super) fn run(
        &self,
        call: &Call,
        ui: &mut dyn AgentUi,
        cancel: &AtomicBool,
    ) -> (Output, Usage) {
        let (output, usage) = match self.parent.hooks {
            Some(hooks) => hooks.around(call, self.parent.root, ui, cancel, |call, ui| {
                self.run_tool(call, ui, cancel)
            }),
            None => self.run_tool(call, ui, cancel),
        };
        ui.tool_result(
            call.name,
            &output.text,
            output.detail.as_ref(),
            output.failed,
        );
        (output, usage)
    }

    /// Whether `name` is an agent's that `subagent` would find.
    fn is_agent(&self, name: &str) -> bool {
        let found = subagent::discover(
            &self.parent.sources,
            self.parent.root,
            subagent::Scope::Both,
        );
        found.agents.iter().any(|agent| agent.name == name)
    }

    /// Runs `call`, leaving its result to show.
    fn run_tool(&self, call: &Call, ui: &mut dyn AgentUi, cancel: &AtomicBool) -> (Output, Usage) {
        let failure = |error: String| Output {
            text: format!("Error: {error}"),
            detail: None,
            failed: true,
            images: Vec::new(),
        };
        let (output, usage) = match call.name {
            subagent::NAME => subagent::run(&call.arguments, &self.parent, ui, cancel),
            mcp::SEARCH | mcp::CALL => {
                ui.tool_running(std::time::Instant::now());
                let servers = self
                    .mcp
                    .ok_or_else(|| "no MCP server is configured".to_owned());
                let output = match call.name {
                    mcp::SEARCH => (servers.and_then(|mcp| mcp.search(&call.arguments, cancel)))
                        .map(|text| Output {
                            text,
                            detail: None,
                            failed: false,
                            images: Vec::new(),
                        }),
                    _ => servers.and_then(|mcp| mcp.call(&call.arguments, cancel)),
                };
                (output.unwrap_or_else(failure), Usage::default())
            }
            _ => {
                ui.tool_running(std::time::Instant::now());
                let named = self.parent.providers.credential_files();
                let shell = tools::is_shell(call.name);
                // Without a sandbox commands are kept within the reach where the stores can be
                // hidden from them (not on Windows); the file tools always.
                let reads = match shell && self.sandbox.is_none() && !tools::HIDES_COMMANDS {
                    true => self.parent.reads.without_reach(),
                    false => self.parent.reads.clone(),
                };
                let stores = self.hide_credentials || self.sandbox.is_some();
                let mut hide = stores || reads.reach.kept();
                if shell && self.sandbox.is_none() && !tools::HIDES_COMMANDS {
                    if self.parent.reads.reach.kept() {
                        not_kept(ui);
                    }
                    if hide {
                        not_hidden(ui);
                        hide = false;
                    }
                }
                let root = self.parent.root;
                let reads = reads.opening(
                    (std::iter::once(root.to_owned()).chain(self.parent.writable.iter().cloned()))
                        .chain(self.parent.given_to_read()),
                );
                let hidden = hide.then(|| match (self.sandbox, stores) {
                    (Some(_), _) => sandbox::Hidden::current(named, &reads).grantable(),
                    (None, true) => sandbox::Hidden::current(named, &reads),
                    // The reach alone leaves the credentials as hideCredentials says.
                    (None, false) => sandbox::Hidden::settings(&reads),
                });
                // Off the network, commands run so even with nothing else hidden from them.
                let offline = shell && self.offline && tools::HIDES_COMMANDS;
                let hidden = match hidden {
                    None if offline => Some(sandbox::Hidden::nothing()),
                    hidden => hidden,
                };
                let hidden = hidden.map(|hidden| hidden.offline(offline).scratch(self.scratch));
                let progress = &mut |output: &str| ui.tool_output(output);
                let output = match (self.sandbox, &hidden) {
                    (Some(sandbox), Some(hidden)) => {
                        call.run_in_sandbox(root, sandbox, hidden, cancel, progress)
                    }
                    _ => call.run(root, hidden.as_ref(), cancel, progress),
                };
                let mut output = output.unwrap_or_else(failure);
                // A refused write explains the failure, so the stores' note would only mislead.
                let refused = (self.sandbox.filter(|_| self.asks_for_writes))
                    .filter(|_| shell && shows_refused_write(&output.text, output.failed));
                if refused.is_none() && stores && hidden.is_some() && output.failed && shell {
                    let command = call.arguments["command"].as_str().unwrap_or_default();
                    if needs_a_store(command) {
                        output.text += &stores_hidden(self.sandbox.is_some());
                    }
                }
                if let Some(sandbox) = refused {
                    output.text += &write_refused(sandbox);
                }
                if let (Some(sandbox), Some(hidden)) = (self.sandbox, &hidden)
                    && shell
                    && output.failed
                {
                    let mut bound = sandbox.writable_roots(root);
                    bound.push(root.to_owned());
                    let command = call.arguments["command"].as_str().unwrap_or_default();
                    let unseen = hidden.unseen_in_tmp(command, &bound);
                    if !unseen.is_empty() {
                        let way_out = |it: &str| {
                            format!(
                                "ask the user with `{}` for the directory holding {it}, which \
                                 commands then see; else go on without {it}.",
                                permissions::NAME
                            )
                        };
                        output.text += &sandbox::unseen_in_tmp(&unseen, way_out);
                    }
                }
                (output, Usage::default())
            }
        };
        (output, usage)
    }
}

/// Programs whose logins or keys live in the stores that hidden credentials leave out.
const STORE_USERS: [&str; 14] = [
    "git", "gh", "glab", "ssh", "scp", "sftp", "rsync", "gpg", "aws", "gcloud", "az", "kubectl",
    "docker", "vault",
];

/// Whether `command` runs one of `STORE_USERS`, so that its failure may come from their hiding.
fn needs_a_store(command: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || "_-./".contains(c);
    (command.split(|c: char| !word(c)))
        .map(|word| word.rsplit('/').next().unwrap_or(word))
        .any(|word| STORE_USERS.contains(&word))
}

/// What a failed command that may have needed a store is told after its output: why it failed,
/// so that the model raises a need for that access with the user, or, where the task did not
/// need it, takes the failure as a sign that it went out of scope and goes on without it.
fn stores_hidden(sandbox: bool) -> String {
    // Hiding alone shares /tmp and /run, so the ssh-agent's socket stays within reach.
    let (agent, why) = match sandbox {
        true => (", the ssh-agent", " in the sandbox (--sandbox)"),
        false => ("", ", as the hideCredentials setting asks for this turn"),
    };
    let way_out = match sandbox {
        true => "run it themselves, or start without --sandbox",
        false => {
            "run it themselves, or set hideCredentials to \"never\" (/settings, Credential stores)"
        }
    };
    format!(
        "\n\nScramjet: this turn's commands run with the credential stores hidden (~/.ssh, \
         ~/.config/gh, ~/.git-credentials, ~/.aws{agent} and others){why}. If the \
         command failed for want of a login or key (such as \"Host key verification failed\", \
         \"Permission denied (publickey)\" or \"not logged in\"), that is why: it is not a fault \
         to work around, and the login itself is likely fine. If the task needs this access, \
         stop and tell the user, who can {way_out}. If it does not, the command was out of the \
         task's scope: go on without it."
    )
}

/// What a write the sandbox refuses makes a command print: bubblewrap mounts what it keeps
/// read-only, and Seatbelt denies the write.
const REFUSED_WRITE: &str = match cfg!(target_os = "macos") {
    true => "Operation not permitted",
    false => "Read-only file system",
};

/// Whether a command's output shows a write the sandbox refused: anywhere in a failed command's,
/// and in one that ended well (a failure piped through `tail`, say) only as an error message
/// gives it (`touch: x: …`, Python's `[Errno 30] …`), so that text merely naming it is not taken.
fn shows_refused_write(text: &str, failed: bool) -> bool {
    match failed {
        true => text.contains(REFUSED_WRITE),
        false => [": ", "] "]
            .iter()
            .any(|before| text.contains(&format!("{before}{REFUSED_WRITE}"))),
    }
}

/// What a command whose output shows a refused write is told after it, as Codex flags a
/// likely sandbox denial: a model meeting a tool's read-only cache otherwise works around it
/// rather than asking (a practice run of 2026-11-25).
fn write_refused(sandbox: &Sandbox) -> String {
    format!(
        "\n\nScramjet: \"{REFUSED_WRITE}\" here likely means the sandbox ({}) refused a write \
         outside the directories it lets commands change. If the task needs that write (a \
         tool's cache or settings, say), ask the user with `{}`, naming the directory and why; \
         do not work around the sandbox. If it does not, go on without it.",
        sandbox.mode.name(),
        permissions::NAME
    )
}

/// Says, once a process, that commands run with nothing hidden where scramjet-rs cannot hide it.
fn not_hidden(ui: &mut dyn AgentUi) {
    static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
        ui.notice(
            "Commands run with the credential stores not hidden: Scramjet has no sandbox \
             on Windows yet (setting hideCredentials)",
        );
    }
}

/// Says once that commands are not kept to the project-only reach, which only the file tools
/// keep to where no sandbox can hide reads from commands.
fn not_kept(ui: &mut dyn AgentUi) {
    static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
        ui.notice(
            "Commands can read outside the project: Scramjet has no sandbox on Windows yet, \
             so only read, grep and find keep to it (setting blockReadsOutsideWorkingDirectories)",
        );
    }
}

/// Whether the call `item`, answered with the session's `output`, ended the turn as it ran: a
/// question cancelled or left to the prompt, or a report.
pub(super) fn ended(item: &Value, output: &Value) -> bool {
    match item["name"].as_str() {
        Some(question::NAME) => {
            let answer: Value = (output["output"].as_str())
                .and_then(|text| serde_json::from_str(text).ok())
                .unwrap_or_default();
            answer["cancelled"] == true || answer.get("parked").is_some()
        }
        // Scramjet 1's suggestion tool left the turn going.
        Some(name) => status::is_handoff(name) && name != status::OLD_NAMES[1],
        _ => false,
    }
}

/// Asks the user the question of a `get_scramjet_user_input` call, as Scramjet's tool does. An
/// answer is the user's input to the active command; a freetext question or a dismissed one
/// leaves it waiting for their reply.
fn ask(
    arguments: &Value,
    lifecycle: &mut status::Lifecycle,
    ui: &mut dyn AgentUi,
) -> (Output, bool) {
    let question = match question::Question::parse(arguments) {
        Ok(question) if question.kind != question::Kind::Freetext && !ui.offers_choices() => {
            question.into_freetext()
        }
        Ok(question) => question,
        Err(error) => {
            ui.tool_result(question::NAME, &error, None, true);
            let output = Output {
                text: error,
                detail: None,
                failed: true,
                images: Vec::new(),
            };
            return (output, false);
        }
    };
    ui.question(&question.message);
    let reply = match question.kind {
        question::Kind::Freetext => None,
        question::Kind::Confirm => ui.reply("Confirm", &question.options, None, true),
        question::Kind::Select => ui.reply(
            "Choose an option",
            &question.options,
            question.recommended,
            false,
        ),
    };
    let parked = match (&question.kind, &reply) {
        (question::Kind::Freetext, _) => lifecycle.wait(),
        (_, None) => {
            lifecycle.wait();
            false
        }
        (_, Some(_)) => {
            lifecycle.answered();
            false
        }
    };
    let (text, ends) = question.answer(reply.as_ref(), parked);
    let detail = question::shown(arguments, &text).map(|(_, shown)| ToolDetail::Answer(shown));
    ui.tool_result(question::NAME, &text, detail.as_ref(), false);
    let output = Output {
        text,
        detail,
        failed: false,
        images: Vec::new(),
    };
    (output, ends)
}

#[cfg(test)]
mod tests;
