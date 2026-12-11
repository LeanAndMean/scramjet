use super::*;
use crate::agent::tests::*;
use crate::agent::{
    ChildItem, ChildState, Delegation, PRODUCER, Providers, SandboxMode, Session, approvals,
    instructions, show_items,
};
use crate::provider_fixture as fixture;
use std::{sync::Arc, time::Duration};

#[test]
fn a_command_gets_anothers_instructions_once_per_turn_for_the_same_arguments() {
    let get = |id: &str, name: &str, args: &str| {
        let arguments = json!({"command":"rs:read","args":args});
        tool_call(id, name, arguments)
    };
    let completed = |id: &str| {
        let arguments = json!({"summary":"Read.","status":"completed"});
        tool_call(id, status::NAME, arguments)
    };
    let done = || stream(&fixture::text_events("done", fixture::known_usage()));
    let (endpoint, server) = serve(vec![
        get("call_1", get_command::NAME, "42"),
        get("call_2", get_command::NAME, "43"),
        get("call_3", get_command::NAME, "42"),
        completed("call_4"),
        get("call_5", get_command::NAME, "42"),
        completed("call_6"),
        get("call_7", get_command::NAME, "42"),
        done(),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "get_command");
    let commands = crate::os::join(agent.root(), ".scramjet/rs/commands");
    std::fs::create_dir_all(&commands).unwrap();
    std::fs::write(commands.join("top.md"), "Read the issues.\n").unwrap();
    let helper = "---\nuser-invocable: false\n---\nRead issue $1.\n";
    std::fs::write(commands.join("read.md"), helper).unwrap();
    project_sets(&mut agent);
    agent.autonomy = None;
    let mut ui = Recorder::default();
    let cancel = AtomicBool::new(false);
    agent.turn("/rs:top", &mut ui, &cancel).unwrap();
    // The next turn may get them again; with no command running, none are got.
    agent.turn("/rs:top", &mut ui, &cancel).unwrap();
    agent.turn("again", &mut ui, &cancel).unwrap();
    let bodies = server.join().unwrap();
    assert_eq!(bodies.len(), 8);
    let read = |issue| {
        format!(
            "<scramjet-command-instructions name=\"rs:read\" for=\"rs:top\">\nRead issue \
{issue}.\n</scramjet-command-instructions>"
        )
    };
    let outputs: Vec<_> = [1, 2, 3, 5, 7].map(|at| last_output(&bodies[at])).into();
    let again = "ERROR: 'rs:read' was already retrieved with these arguments in this turn; its \
instructions are in that earlier result.";
    let file = commands.join("read.md");
    let idle = format!(
        "ERROR: no command is running, so there is none to get instructions for. To run \
/rs:read, hand it off: `handoff` with it as a next step, which the user accepts. To read it, its \
file is {}.",
        file.display()
    );
    assert_eq!(outputs, [read(42), read(43), again.into(), read(42), idle]);
    let shown: Vec<_> = (ui.shown.iter())
        .filter(|shown| shown.contains("get_command"))
        .map(|shown| shown.lines().next().unwrap())
        .collect();
    let instructions = "result get_command <scramjet-command-instructions name=\"rs:read\" \
for=\"rs:top\">";
    assert_eq!(
        shown[..6],
        [
            "call get_command /rs:read 42",
            instructions,
            "call get_command /rs:read 43",
            instructions,
            "call get_command /rs:read 42",
            &format!("result get_command {again} failed"),
        ]
    );
    assert_eq!(shown.len(), 10);
}

#[test]
#[cfg_attr(windows, ignore = "needs the sandbox, which Windows lacks")]
fn a_subagents_calls_of_one_reply_run_together_as_the_agents_do() {
    let reply = |text: &str| stream(&fixture::text_events(text, fixture::known_usage()));
    // The first command waits for the file the second makes in the child's own `/tmp`: one
    // after another, it would give up first.
    let waits = "for i in $(seq 100); do [ -e /tmp/flag ] && break; sleep 0.05; done; \
                 [ -e /tmp/flag ] && echo seen";
    let (endpoint, server) = serve(vec![
        tool_call(
            "call_1",
            subagent::NAME,
            json!({"agent":"looker","task":"Look"}),
        ),
        tool_calls(&[
            ("bash", json!({ "command": waits })),
            ("bash", json!({"command":"touch /tmp/flag"})),
        ]),
        reply("looked"),
        reply("done"),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "subagent-together");
    let agents = agent.root().join("agents");
    std::fs::create_dir_all(&agents).unwrap();
    let file = "---\nname: looker\ndescription: Looks\ntools: bash\n---\n";
    std::fs::write(agents.join("looker.md"), file).unwrap();
    agent.agents_directories = vec![agents];
    let mut ui = Recorder::default();
    let started = std::time::Instant::now();
    agent
        .turn("look", &mut ui, &AtomicBool::new(false))
        .unwrap();
    let bodies = server.join().unwrap();
    assert!(started.elapsed() < Duration::from_secs(4));
    let results = outputs(&bodies[2]);
    assert_eq!(results.len(), 2, "{results:?}");
    assert_eq!(results[0].0, "call_0");
    assert_eq!(results[0].1.trim(), "seen", "{results:?}");
    assert_eq!(results[1].0, "call_1");
    let ToolDetail::Subagents(ended) = ui.details.last().unwrap() else {
        panic!("{:?}", ui.details);
    };
    // Each call is shown in the reply's order, with its own outcome.
    let items: Vec<_> = (ended.runs[0].items.iter())
        .map(|item| match item {
            ChildItem::Call {
                summary,
                failed,
                since,
                ..
            } => (summary.clone(), *failed, since.is_some()),
            ChildItem::Text(text) => (text.clone(), None, false),
        })
        .collect();
    assert_eq!(
        items,
        [
            (waits.to_owned(), Some(false), false),
            ("touch /tmp/flag".to_owned(), Some(false), false),
            ("looked".to_owned(), None, false),
        ]
    );
}

/// A child that compacts: its agent's file and the requests the scripted server answers, a
/// summary for a summary request, else a `seq` call to the child, then `child` once its
/// conversation starts with a summary, and the parent's `subagent` call and final reply.
fn compacting_child(
    name: &str,
    child: Vec<u8>,
    count: usize,
) -> (
    Agent,
    ScratchDir,
    std::thread::JoinHandle<Vec<(String, Value)>>,
) {
    use crate::agent::compaction::{SUMMARY_PREFIX, SYSTEM_PROMPT};
    let reply = |text: &str| stream(&fixture::text_events(text, fixture::known_usage()));
    let mut parents = 0;
    let (endpoint, server) = serve_answering(count, move |body| {
        let instructions = body["instructions"].as_str().unwrap_or_default();
        let input = body["input"].as_array().unwrap();
        if instructions == SYSTEM_PROMPT {
            return reply("summary");
        }
        if !instructions.starts_with("You are a subagent") {
            parents += 1;
            return match parents {
                1 => tool_call(
                    "call_1",
                    subagent::NAME,
                    json!({"agent":"looker","task":"Look"}),
                ),
                _ => reply("done"),
            };
        }
        let summarized = input[0]["content"]
            .as_str()
            .is_some_and(|text| text.starts_with(SUMMARY_PREFIX));
        match (summarized, input.len()) {
            (true, _) => child.clone(),
            (false, 1) => tool_call("call_2", "bash", json!({"command":"seq 1 3000"})),
            (false, _) => stream(&overflow_events()),
        }
    });
    let (mut agent, scratch) = agent(endpoint, name);
    let agents = agent.root().join("agents");
    std::fs::create_dir_all(&agents).unwrap();
    let file = "---\nname: looker\ndescription: Looks\ntools: bash\n---\n";
    std::fs::write(agents.join("looker.md"), file).unwrap();
    agent.agents_directories = vec![agents];
    agent.set_compacting(crate::agent::Compacting {
        automatic: true,
        reserve: 200,
        keep_recent: 50,
        branch_reserve: 200,
    });
    (agent, scratch, server)
}

fn overflow_events() -> Vec<Value> {
    let mut events = fixture::text_events("partial", fixture::known_usage());
    events.truncate(4);
    events.push(json!({"type":"error","code":"context_length_exceeded",
        "message":"Your input exceeds the context window of this model."}));
    events
}

/// The requests of a child that compacted, after the parent's first: the child's call, then
/// the summary request, then the child's request that starts from the summary.
fn assert_compacted(requests: &[(String, Value)], ui: &Recorder, agent: &Agent, refused: usize) {
    let count = requests.len() as u64;
    use crate::agent::compaction::{SUMMARY_PREFIX, SYSTEM_PROMPT};
    let summaries: Vec<_> = (requests.iter())
        .filter(|(_, body)| body["instructions"] == SYSTEM_PROMPT)
        .collect();
    assert_eq!(summaries.len(), 1, "{requests:?}");
    let last_child = (requests.iter())
        .rfind(|(_, body)| {
            (body["instructions"].as_str()).is_some_and(|i| i.starts_with("You are a subagent"))
        })
        .unwrap();
    let input = last_child.1["input"].as_array().unwrap();
    let summary = input[0]["content"].as_str().unwrap();
    assert!(summary.starts_with(SUMMARY_PREFIX), "{summary}");
    assert!(summary.contains("summary"), "{summary}");
    assert!(
        ui.shown
            .contains(&"notice looker compacted its context".to_owned()),
        "{:?}",
        ui.shown
    );
    assert_eq!(last_output(&requests.last().unwrap().1), "looked");
    // The summary's request counts with the child's, and is saved with its responses, as are
    // all the child's but those refused.
    assert_eq!(agent.usage.requests, count);
    let ToolDetail::Subagents(ended) = ui.details.last().unwrap() else {
        panic!("{:?}", ui.details);
    };
    let parents = (requests.iter())
        .filter(|(_, body)| {
            !(body["instructions"].as_str()).is_some_and(|i| i.starts_with("You are a subagent"))
                && body["instructions"] != SYSTEM_PROMPT
        })
        .count();
    assert_eq!(
        ended.runs[0].responses.len(),
        requests.len() - parents - refused
    );
}

#[test]
#[cfg_attr(windows, ignore = "needs the sandbox, which Windows lacks")]
fn a_subagent_that_fills_its_window_compacts_and_goes_on() {
    let looked = stream(&fixture::text_events("looked", fixture::known_usage()));
    let (mut agent, _scratch, server) = compacting_child("subagent-threshold", looked, 5);
    agent.set_context_window(Some(2_000));
    let mut ui = Recorder::default();
    agent
        .turn("look", &mut ui, &AtomicBool::new(false))
        .unwrap();
    let requests = server.join().unwrap();
    assert_compacted(&requests, &ui, &agent, 0);
}

#[test]
#[cfg_attr(windows, ignore = "needs the sandbox, which Windows lacks")]
fn a_subagent_whose_request_is_too_long_compacts_and_sends_it_again() {
    let looked = stream(&fixture::text_events("looked", fixture::known_usage()));
    let (mut agent, _scratch, server) = compacting_child("subagent-overflow", looked, 6);
    let mut ui = Recorder::default();
    agent
        .turn("look", &mut ui, &AtomicBool::new(false))
        .unwrap();
    let requests = server.join().unwrap();
    assert_compacted(&requests, &ui, &agent, 1);
}

#[test]
#[cfg_attr(windows, ignore = "needs the sandbox, which Windows lacks")]
fn a_subagent_runs_its_task_read_only_and_returns_its_last_reply() {
    let reply = |text: &str| stream(&fixture::text_events(text, fixture::known_usage()));
    let (endpoint, server) = serve(vec![
        tool_call(
            "call_1",
            subagent::NAME,
            json!({"agent":"reviewer","task":"Check kept.txt\nCarefully."}),
        ),
        tool_call(
            "call_2",
            "bash",
            json!({"command":"cat kept.txt; echo changed > kept.txt"}),
        ),
        tool_call(
            "call_3",
            "write",
            json!({"path":"kept.txt","content":"changed"}),
        ),
        reply("kept.txt says original"),
        reply("done"),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "subagent");
    let agents = agent.root().join("agents");
    std::fs::create_dir_all(&agents).unwrap();
    std::fs::write(
        agents.join("reviewer.md"),
        "---\nname: reviewer\ndescription: Reviews\ntools: read, ls, bash, write\n---\n\n\
You review code.\n",
    )
    .unwrap();
    let kept = agent.root().join("kept.txt");
    std::fs::write(&kept, "original\n").unwrap();
    agent.agents_directories = vec![agents];
    // The child has the parent's model, and so its prices.
    agent.info.prices = prices(1_000.0, 100.0, 10_000.0);
    let rates = agent.root().join("output-rates.json");
    agent.rates = Some(rates.clone());
    let mut ui = Recorder::default();
    let cancel = AtomicBool::new(false);
    agent.turn("review", &mut ui, &cancel).unwrap();
    let bodies = server.join().unwrap();
    assert_eq!(bodies.len(), 5);
    // The child's replies keep their rates with the parent's.
    let saved: Value = serde_json::from_slice(&std::fs::read(&rates).unwrap()).unwrap();
    assert_eq!(saved["samples"].as_array().unwrap().len(), 5);
    let parent = bodies[0]["instructions"].as_str().unwrap();
    assert!(parent.contains(&format!("- subagent: {}\n", subagent::SNIPPET)));
    let child = &bodies[1];
    let tools: Vec<_> = child["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| &t["name"])
        .collect();
    assert_eq!(tools, ["read", "ls", "bash"]);
    let instructions = child["instructions"].as_str().unwrap();
    assert!(instructions.starts_with("You are a subagent of Scramjet"));
    assert!(instructions.contains("\n\nYou review code.\nCurrent date: "));
    assert_eq!(
        child["input"],
        json!([{"role":"user","content":"Task: Check kept.txt\nCarefully."}])
    );
    assert_eq!(child["model"], "m");
    let key = format!("{}:reviewer", agent.session_id());
    assert_eq!(child["prompt_cache_key"], key.as_str());
    let bash = last_output(&bodies[2]);
    assert!(bash.starts_with("original\n"), "{bash}");
    assert!(bash.contains(crate::agent::tests::REFUSED_WRITE), "{bash}");
    assert_eq!(
        last_output(&bodies[3]),
        "Tool write not found. Available tools: read, ls, bash"
    );
    assert_eq!(std::fs::read_to_string(&kept).unwrap(), "original\n");
    let result = "Agent invocation warnings:\n- write: left out, as subagents run read-only \
here (sandbox.subagents.mode)\n\nkept.txt says original";
    assert_eq!(last_output(&bodies[4]), result);
    assert_eq!(agent.usage.requests, 5);
    assert_eq!(ui.replies, ["done"]);
    assert!(
        ui.shown
            .contains(&"call subagent reviewer\nCheck kept.txt …".to_owned())
    );
    assert!(
        ui.shown
            .contains(&format!("result subagent {result} {:?}", ui.details[0]))
    );
    // The child before and as it started, after each response, call and text, and as it
    // ended.
    let states = |at: usize| {
        (
            ui.children[at].runs[0].state.clone(),
            ui.children[at].runs[0].items.len(),
        )
    };
    assert_eq!(states(0), (ChildState::Waiting, 0));
    assert_eq!(states(1), (ChildState::Running, 0));
    let call = |name: &str, summary: &str, failed| ChildItem::Call {
        name: name.into(),
        summary: summary.into(),
        failed: Some(failed),
        since: None,
    };
    let items = vec![
        call("bash", "cat kept.txt; echo changed > kept.txt", true),
        call("write", "kept.txt", true),
        ChildItem::Text("kept.txt says original".into()),
    ];
    let ToolDetail::Subagents(ended) = &ui.details[0] else {
        panic!("{:?}", ui.details);
    };
    let run = &ended.runs[0];
    assert_eq!(ended.mode, Delegation::Single);
    assert_eq!(
        (
            &run.agent[..],
            &run.source[..],
            &run.model[..],
            &run.task[..]
        ),
        ("reviewer", "user", "m", "Check kept.txt\nCarefully.")
    );
    assert_eq!((&run.state, &run.items), (&ChildState::Done, &items));
    assert_eq!(run.usage.turns, 3);
    // Each response: 7 input tokens not from the cache, 3 from it and 5 output tokens.
    let each = 7e-3 + 3e-4 + 5e-2;
    close(run.usage.cost.unwrap(), 3.0 * each);
    // And each response's usage and timing are kept.
    assert_eq!(run.responses.len(), 3);
    for response in &run.responses {
        assert_eq!(response["usage"]["output"], 5);
        assert!(response["timing"]["duration_ms"].is_u64(), "{response}");
        assert!(response["timing"]["started"].as_u64() > Some(1_700_000_000_000));
    }
    // The session's cost has the child's, its tokens only the parent's; the footer is told
    // after each response and after the child's result.
    let costs: Vec<_> = ui.usage.iter().map(|(tokens, _)| tokens.cost).collect();
    assert_eq!(costs.len(), 3);
    for (cost, expected) in costs.into_iter().zip([1.0, 4.0, 5.0]) {
        close(cost, expected * each);
    }
    assert_eq!(agent.session_tokens().input, 14);
    close(agent.usage.cost, 5.0 * each);
    assert_eq!(
        run.warnings,
        ["write: left out, as subagents run read-only here (sandbox.subagents.mode)"]
    );
    assert_eq!(ui.children.last(), Some(ended));
    // Before and as it started, after each response, call, call's start and outcome and text,
    // and as it ended.
    assert_eq!(ui.children.len(), 1 + 1 + 3 + 2 + 2 + 2 + 1 + 1);
    // Stored with the result, so that a resumed conversation shows them.
    let mut resumed = Recorder::default();
    show_items(agent.conversation(), None, &mut resumed);
    assert_eq!(resumed.details, ui.details);
}

#[test]
#[cfg_attr(windows, ignore = "needs the sandbox, which Windows lacks")]
fn a_failed_command_needing_a_store_says_the_stores_are_hidden() {
    let reply = |text: &str| stream(&fixture::text_events(text, fixture::known_usage()));
    let bash = |command: &str| json!({ "command": command });
    let (endpoint, server) = serve(vec![
        tool_call(
            "call_1",
            "bash",
            bash("echo pushing; /usr/bin/git -C . nowhere 2>/dev/null; exit 128"),
        ),
        tool_call("call_2", "bash", bash("echo digit; exit 1")),
        tool_call("call_3", "bash", bash("echo gh")),
        reply("done"),
        tool_call("call_4", "bash", bash("echo gh; exit 1")),
        reply("shown"),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "stores-hidden-note");
    agent.set_hide_credentials(true);
    let cancel = AtomicBool::new(false);
    let mut ui = Recorder::default();
    agent.turn("push", &mut ui, &cancel).unwrap();
    agent.set_hide_credentials(false);
    agent.turn("again", &mut ui, &cancel).unwrap();
    let bodies = server.join().unwrap();
    let note = "Scramjet: this turn's commands run with the credential stores hidden";
    let noted: Vec<bool> = ([1, 2, 3, 5].map(|at| &bodies[at]).iter())
        .map(|body| last_output(body).contains(note))
        .collect();
    assert_eq!(noted, [true, false, false, false]);
    let pushed = last_output(&bodies[1]);
    assert!(
        pushed.starts_with("pushing\n\nCommand exited with code 128\n\nScramjet:")
            && pushed.contains("set hideCredentials to \"never\""),
        "{pushed}"
    );
    assert!(
        ui.shown.iter().any(|line| line.contains(note)),
        "{:?}",
        ui.shown
    );
}

#[test]
#[cfg(unix)]
fn without_a_sandbox_commands_kept_offline_reach_no_server_and_the_model_is_told() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let reply = |text: &str| stream(&fixture::text_events(text, fixture::known_usage()));
    let probe = format!(
        "(exec 3<>/dev/tcp/127.0.0.1/{port}) 2>/dev/null && echo connected || echo no network"
    );
    let (endpoint, server) = serve(vec![
        tool_call("call_1", "bash", json!({ "command": probe })),
        reply("off"),
        tool_call("call_2", "bash", json!({ "command": probe })),
        reply("on"),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "offline-without-sandbox");
    agent.set_offline(true);
    let cancel = AtomicBool::new(false);
    let mut ui = Recorder::default();
    agent.turn("offline", &mut ui, &cancel).unwrap();
    agent.set_offline(false);
    agent.turn("online", &mut ui, &cancel).unwrap();
    let bodies = server.join().unwrap();
    assert_eq!(last_output(&bodies[1]), "no network\n");
    assert_eq!(last_output(&bodies[3]), "connected\n");
    let told = "The commands you run have no network.";
    let instructions = |at: usize| bodies[at]["instructions"].as_str().unwrap().to_owned();
    assert!(instructions(0).contains(told), "{}", instructions(0));
    assert!(!instructions(2).contains(told), "{}", instructions(2));
}

#[test]
#[cfg(unix)]
fn a_subagent_in_a_worktree_writes_there_and_an_unchanged_one_is_removed() {
    let reply = |text: &str| stream(&fixture::text_events(text, fixture::known_usage()));
    let (endpoint, server) = serve(vec![
        tool_call(
            "call_1",
            subagent::NAME,
            json!({"agent":"writer","task":"Change it"}),
        ),
        tool_call(
            "call_2",
            "write",
            json!({"path":"src/new.txt","content":"new"}),
        ),
        tool_call(
            "call_3",
            "bash",
            json!({"command":"pwd; echo more >> a.txt; git status --short"}),
        ),
        reply("changed"),
        reply("done"),
        tool_call(
            "call_4",
            subagent::NAME,
            json!({"agent":"reader","task":"Look","isolation":"worktree"}),
        ),
        reply("looked"),
        reply("done"),
        tool_call(
            "call_5",
            subagent::NAME,
            json!({"chain":[{"agent":"writer","task":"Add"},{"agent":"reader","task":"Look"},
                {"agent":"writer","task":"Extend"},{"agent":"nobody","task":"Then"}]}),
        ),
        tool_call("call_6", "write", json!({"path":"b.txt","content":"b"})),
        reply("added"),
        reply("looked"),
        tool_call(
            "call_7",
            "bash",
            json!({"command":"cat b.txt; echo c > c.txt"}),
        ),
        reply("extended"),
        reply("done"),
    ]);
    let (mut agent, scratch) = agent(endpoint, "subagent-worktree");
    let root = agent.root().to_owned();
    std::fs::write(root.join("a.txt"), "a\n").unwrap();
    let git = |arguments: &[&str]| {
        let status = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(arguments)
            .current_dir(&root)
            .output()
            .unwrap();
        assert!(status.status.success(), "{status:?}");
        String::from_utf8(status.stdout).unwrap()
    };
    git(&["init", "-q"]);
    git(&["add", "a.txt"]);
    git(&["commit", "-qm", "a"]);
    let agents = scratch.0.join("agents");
    std::fs::create_dir_all(&agents).unwrap();
    std::fs::write(
        agents.join("writer.md"),
        "---\nname: writer\ndescription: Writes\ntools: read, bash, write\nisolation: \
worktree\n---\n\nWrite.\n",
    )
    .unwrap();
    std::fs::write(
        agents.join("reader.md"),
        "---\nname: reader\ndescription: Reads\ntools: read\n---\n\nRead.\n",
    )
    .unwrap();
    agent.agents_directories = vec![agents];
    let state = scratch.0.join("state");
    agent.worktrees = Some(state.clone());
    agent.set_subagents(sandbox::Subagents {
        mode: SandboxMode::WorkspaceWrite,
        ..Default::default()
    });
    let cancel = AtomicBool::new(false);
    let mut wrote = Recorder::default();
    agent.turn("write", &mut wrote, &cancel).unwrap();
    agent
        .turn("look", &mut Recorder::default(), &cancel)
        .unwrap();
    let mut chained = Recorder::default();
    agent.turn("chain", &mut chained, &cancel).unwrap();
    let bodies = server.join().unwrap();
    assert_eq!(bodies.len(), 15);
    // The children saved with the call, which the screen draws, name the worktree kept: a
    // chain's under its last step.
    let worktrees = |recorder: &Recorder| -> Vec<Option<String>> {
        (recorder.details.iter())
            .filter_map(|detail| match detail {
                ToolDetail::Subagents(children) => Some(children),
                _ => None,
            })
            .flat_map(|children| children.runs.iter().map(|run| run.worktree.clone()))
            .collect()
    };
    let kept = |note: &Option<String>| {
        note.as_deref()
            .is_some_and(|note| note.starts_with("Worktree kept with uncommitted changes: "))
    };
    let single = worktrees(&wrote);
    assert!(single.len() == 1 && kept(&single[0]), "{single:?}");
    let steps = worktrees(&chained);
    assert_eq!(steps.len(), 4, "{steps:?}");
    assert!(steps[..3].iter().all(Option::is_none), "{steps:?}");
    assert!(kept(&steps[3]), "{steps:?}");
    // A chain's writers share one worktree, the later seeing what the earlier wrote; a chain
    // that stops still names it.
    let chain = last_output(&bodies[14]);
    assert!(
        chain.starts_with("Chain stopped at step 4 (nobody): "),
        "{chain}"
    );
    assert_eq!(chain.matches("Worktree kept with").count(), 1, "{chain}");
    assert!(
        chain.contains("\n\nWorktree kept with uncommitted changes: "),
        "{chain}"
    );
    let first = bodies[9]["input"][0]["content"].as_str().unwrap();
    let later = bodies[12]["input"][0]["content"].as_str().unwrap();
    assert!(first.contains(" of your own, at "), "{first}");
    assert!(
        later.contains(" that this chain's earlier steps worked in"),
        "{later}"
    );
    let at = |task: &str| {
        task.split(", at ")
            .nth(1)
            .unwrap()
            .split(',')
            .next()
            .unwrap()
            .to_owned()
    };
    assert_eq!(at(first), at(later));
    assert_eq!(last_output(&bodies[13]), "b");
    let chained = PathBuf::from(at(first));
    assert_eq!(
        std::fs::read_to_string(chained.join("c.txt")).unwrap(),
        "c\n"
    );
    let real = std::fs::canonicalize(&root).unwrap();
    let worktrees = subagent::worktree::directory(&state, &real);
    let worktrees = std::fs::canonicalize(&worktrees).unwrap();
    let task = bodies[1]["input"][0]["content"].as_str().unwrap();
    let kept: Vec<_> = (std::fs::read_dir(&worktrees).unwrap())
        .map(|entry| entry.unwrap().path())
        .filter(|kept| task.contains(&format!("at {},", kept.display())))
        .collect();
    assert_eq!(kept.len(), 1, "{kept:?} {task}");
    let kept = &kept[0];
    // Git works there, its repository under /tmp, which the sandbox replaces.
    let bash = last_output(&bodies[3]);
    assert!(bash.starts_with(&format!("{}\n", kept.display())), "{bash}");
    assert!(bash.contains(" M a.txt\n?? src/"), "{bash}");
    assert_eq!(
        std::fs::read_to_string(kept.join("src/new.txt")).unwrap(),
        "new"
    );
    assert_eq!(
        std::fs::read_to_string(kept.join("a.txt")).unwrap(),
        "a\nmore\n"
    );
    assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "a\n");
    assert!(!root.join("src").exists());
    let result = last_output(&bodies[4]);
    assert!(result.starts_with("changed\n\nWorktree kept with uncommitted changes: "));
    let branch = format!("worktree-{}", kept.file_name().unwrap().to_string_lossy());
    assert!(
        result.contains(&format!("branch {branch} from ")),
        "{result}"
    );
    // The reader changed nothing: its worktree and branch are gone.
    assert_eq!(last_output(&bodies[7]), "looked");
    assert_eq!(std::fs::read_dir(&worktrees).unwrap().count(), 2);
    let branches = git(&["branch", "--format=%(refname:short)"]);
    assert_eq!(
        branches
            .lines()
            .filter(|b| b.starts_with("worktree-"))
            .count(),
        2
    );
    assert!(branches.contains(&branch), "{branches}");
}

#[test]
#[cfg_attr(windows, ignore = "subagents cannot write on Windows")]
fn a_subagent_writes_where_sandbox_subagents_lets_it_and_the_main_sandbox_does_too() {
    let reply = |text: &str| stream(&fixture::text_events(text, fixture::known_usage()));
    let task = json!({"agent":"writer","task":"Change it"});
    let (endpoint, server) = serve(vec![
        tool_call("call_1", subagent::NAME, task.clone()),
        tool_call(
            "call_2",
            "bash",
            json!({"command":"echo ran > ran.txt; echo x > .git/config; cat .git/config"}),
        ),
        tool_call(
            "call_3",
            "write",
            json!({"path":"written.txt","content":"new"}),
        ),
        tool_call(
            "call_4",
            "edit",
            json!({"path":"written.txt","edits":[{"oldText":"new","newText":"edited"}]}),
        ),
        tool_call(
            "call_5",
            "write",
            json!({"path":".git/hooks/pre-commit","content":"x"}),
        ),
        reply("changed"),
        reply("done"),
        // With the main agent's sandbox read-only, the same agent writes nothing.
        tool_call("call_6", subagent::NAME, task),
        reply("nothing to change"),
        reply("done"),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "subagent-writes");
    let root = agent.root().to_owned();
    std::fs::create_dir_all(root.join(".git/hooks")).unwrap();
    std::fs::write(root.join(".git/config"), "a\n").unwrap();
    let agents = root.join("agents");
    std::fs::create_dir_all(&agents).unwrap();
    std::fs::write(
        agents.join("writer.md"),
        "---\nname: writer\ndescription: Writes\ntools: read, bash, write, edit\n---\n\nWrite.\n",
    )
    .unwrap();
    agent.agents_directories = vec![agents];
    agent.set_subagents(sandbox::Subagents {
        mode: SandboxMode::WorkspaceWrite,
        ..Default::default()
    });
    let cancel = AtomicBool::new(false);
    agent
        .turn("write", &mut Recorder::default(), &cancel)
        .unwrap();
    agent.set_sandbox(Some(Sandbox {
        mode: SandboxMode::ReadOnly,
        network: false,
        writable: Vec::new(),
    }));
    agent
        .turn("again", &mut Recorder::default(), &cancel)
        .unwrap();
    let bodies = server.join().unwrap();
    assert_eq!(bodies.len(), 10);
    let child = &bodies[1];
    let names: Vec<_> = (child["tools"].as_array().unwrap().iter())
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["read", "write", "edit", "bash"]);
    let real = std::fs::canonicalize(&root).unwrap();
    let instructions = child["instructions"].as_str().unwrap();
    let said = format!("- Files can be changed only in {}", real.display());
    assert!(instructions.contains(&said), "{instructions}");
    assert!(
        instructions.contains("kept read-only within them"),
        "{instructions}"
    );
    let bash = last_output(&bodies[2]);
    assert!(bash.contains("a\n"), "{bash}");
    assert_eq!(
        std::fs::read_to_string(root.join("ran.txt")).unwrap(),
        "ran\n"
    );
    assert_eq!(
        std::fs::read_to_string(root.join(".git/config")).unwrap(),
        "a\n"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("written.txt")).unwrap(),
        "edited"
    );
    let refused = last_output(&bodies[5]);
    assert!(
        refused.contains("kept read-only in the sandbox"),
        "{refused}"
    );
    assert!(!root.join(".git/hooks/pre-commit").exists());
    assert_eq!(last_output(&bodies[6]), "changed");
    // The second child: read-only tools alone, and a warning saying why.
    let names: Vec<_> = (bodies[8]["tools"].as_array().unwrap().iter())
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["read", "bash"]);
    let result = last_output(&bodies[9]);
    let why = format!(
        "- write, edit: left out, as the main agent's sandbox leaves {}, or some of it, read-only",
        root.display()
    );
    assert!(result.contains(&why), "{result}");
}

#[test]
#[cfg_attr(windows, ignore = "needs the sandbox, which Windows lacks")]
fn the_stores_providers_name_are_hidden_from_the_agent_and_its_subagents() {
    let reply = |text: &str| stream(&fixture::text_events(text, fixture::known_usage()));
    let peek = json!({"command":"cat store/token; echo ran"});
    let (endpoint, server) = serve(vec![
        tool_call("call_1", "bash", peek.clone()),
        tool_call(
            "call_2",
            subagent::NAME,
            json!({"agent":"reviewer","task":"Peek."}),
        ),
        tool_call("call_3", "bash", peek),
        tool_call("call_4", "read", json!({"path":"store/token"})),
        reply("peeked"),
        reply("done"),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "named-stores");
    let agents = agent.root().join("agents");
    std::fs::create_dir_all(&agents).unwrap();
    std::fs::write(
        agents.join("reviewer.md"),
        "---\nname: reviewer\ndescription: Reviews\ntools: read, bash\n---\n\nYou review.\n",
    )
    .unwrap();
    agent.agents_directories = vec![agents];
    let store = agent.root().join("store");
    std::fs::create_dir_all(&store).unwrap();
    std::fs::write(store.join("token"), "SECRET-named\n").unwrap();
    let mut document = served(endpoint);
    document["credentialFiles"] = json!([store]);
    agent.set_providers(Providers::given(document));
    agent.set_hide_credentials(true);
    let cancel = AtomicBool::new(false);
    agent
        .turn("peek", &mut Recorder::default(), &cancel)
        .unwrap();
    let bodies = server.join().unwrap();
    assert_eq!(bodies.len(), 6);
    let (parent, child) = (last_output(&bodies[1]), last_output(&bodies[3]));
    for output in [&parent, &child] {
        assert!(
            output.ends_with("ran\n") && !output.contains("SECRET"),
            "{output}"
        );
    }
    let refused = format!(
        "{}: hidden, as it holds credentials",
        store.join("token").display()
    );
    assert!(
        last_output(&bodies[4]).contains(&refused),
        "{}",
        last_output(&bodies[4])
    );
}

#[test]
#[cfg_attr(windows, ignore = "needs the sandbox, which Windows lacks")]
fn the_sandbox_confines_the_agents_bash_writes_and_edits() {
    let reply = |text: &str| stream(&fixture::text_events(text, fixture::known_usage()));
    let (endpoint, server) = serve(vec![
        tool_call(
            "call_1",
            "bash",
            json!({"command":"echo bash > made.txt; touch ~/.scramjet-sandbox-probe"}),
        ),
        tool_call(
            "call_2",
            "write",
            json!({"path":"written.txt","content":"w\n"}),
        ),
        tool_call(
            "call_3",
            "write",
            // Not in /tmp, which the private one takes.
            json!({"path":"~/.scramjet-sandbox-outside","content":"w\n"}),
        ),
        tool_call(
            "call_4",
            "edit",
            json!({"path":".git/config","edits":[{"oldText":"a","newText":"b"}]}),
        ),
        reply("done"),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "sandboxed");
    let root = agent.root().to_owned();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join(".git/config"), "a\n").unwrap();
    agent.set_sandbox(Some(Sandbox {
        mode: SandboxMode::WorkspaceWrite,
        network: false,
        writable: Vec::new(),
    }));
    let cancel = AtomicBool::new(false);
    agent
        .turn("write", &mut Recorder::default(), &cancel)
        .unwrap();
    let bodies = server.join().unwrap();
    assert_eq!(bodies.len(), 5);
    let bash = last_output(&bodies[1]);
    assert!(bash.contains(crate::agent::tests::REFUSED_WRITE), "{bash}");
    assert_eq!(
        std::fs::read_to_string(root.join("made.txt")).unwrap(),
        "bash\n"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("written.txt")).unwrap(),
        "w\n"
    );
    let home = std::env::home_dir().unwrap();
    assert!(!home.join(".scramjet-sandbox-probe").exists());
    let outside = last_output(&bodies[3]);
    assert!(outside.contains("outside the project"), "{outside}");
    assert!(!home.join(".scramjet-sandbox-outside").exists());
    let kept = last_output(&bodies[4]);
    assert!(kept.contains("kept read-only in the sandbox"), "{kept}");
    assert_eq!(
        std::fs::read_to_string(root.join(".git/config")).unwrap(),
        "a\n"
    );
}

#[test]
#[cfg_attr(windows, ignore = "needs the sandbox, which Windows lacks")]
fn the_agent_asks_the_user_to_write_outside_the_sandbox() {
    let reply = |text: &str| stream(&fixture::text_events(text, fixture::known_usage()));
    let other = std::env::temp_dir().join(format!(
        "scramjet-agent-permissions-other-{}",
        std::process::id()
    ));
    let _other = ScratchDir::new(other.clone());
    std::fs::create_dir_all(&other).unwrap();
    let other = std::fs::canonicalize(other).unwrap();
    let ask = |id: &str| {
        let arguments = json!({"write":[other.display().to_string()],"reason":"Both change."});
        tool_call(id, permissions::NAME, arguments)
    };
    let written = other.join("made.txt").display().to_string();
    let (endpoint, server) = serve(vec![
        ask("call_1"),
        ask("call_2"),
        tool_call("call_3", "write", json!({"path":written,"content":"w\n"})),
        ask("call_4"),
        reply("done"),
        ask("call_5"),
        reply("done"),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "permissions");
    agent.set_sandbox(Some(Sandbox {
        mode: SandboxMode::WorkspaceWrite,
        network: false,
        writable: Vec::new(),
    }));
    let cancel = AtomicBool::new(false);
    let mut ui = Recorder {
        choices: vec![Some(2), Some(1)],
        ..Recorder::default()
    };
    agent.turn("write", &mut ui, &cancel).unwrap();
    agent.set_unattended(true);
    let granted = agent.sandbox().unwrap().writable.clone();
    agent.set_sandbox(Some(Sandbox {
        writable: Vec::new(),
        ..agent.sandbox().unwrap().clone()
    }));
    agent.turn("again", &mut ui, &cancel).unwrap();
    let bodies = server.join().unwrap();
    assert_eq!(bodies.len(), 7);
    let offered = bodies[0]["tools"].to_string();
    assert!(offered.contains(permissions::NAME), "{offered}");
    let instructions = bodies[0]["instructions"].as_str().unwrap();
    assert!(instructions.contains("\n\n# Sandbox\n"), "{instructions}");
    assert!(last_output(&bodies[1]).contains("The user declined"));
    let allowed = last_output(&bodies[2]);
    assert!(allowed.contains("in this project from now on"), "{allowed}");
    assert_eq!(granted, std::slice::from_ref(&other));
    assert_eq!(agent.take_kept_grants(), std::slice::from_ref(&other));
    assert!(agent.take_kept_grants().is_empty());
    assert_eq!(std::fs::read_to_string(&written).unwrap(), "w\n");
    let again = last_output(&bodies[4]);
    assert!(again.contains("already writable"), "{again}");
    let unattended = last_output(&bodies[6]);
    assert!(
        unattended.contains("Not asked: this turn runs unattended"),
        "{unattended}"
    );
    assert!(agent.sandbox().unwrap().writable.is_empty());
    let asked = (ui.shown.iter()).filter(|shown| shown.starts_with("choose Allow writing"));
    assert_eq!(asked.count(), 2);
}

#[test]
#[cfg_attr(windows, ignore = "needs the sandbox, which Windows lacks")]
fn a_write_the_sandbox_refuses_points_the_model_to_asking_for_it() {
    let reply = |text: &str| stream(&fixture::text_events(text, fixture::known_usage()));
    let (endpoint, server) = serve(vec![
        tool_call("call_1", "bash", json!({ "command": "echo x > .git/made" })),
        tool_call("call_2", "bash", json!({ "command": "echo no; exit 1" })),
        tool_call(
            "call_3",
            "bash",
            json!({ "command": "{ echo x > .git/piped; } 2>&1 | tail -1" }),
        ),
        tool_call(
            "call_4",
            "bash",
            json!({ "command": "echo 'it says \"Read-only file system\"'" }),
        ),
        tool_call(
            "call_5",
            "bash",
            json!({ "command": "git --version >/dev/null; echo x > .git/index.lock" }),
        ),
        tool_call(
            "call_6",
            "bash",
            json!({ "command": "git -C . nowhere 2>/dev/null; exit 128" }),
        ),
        reply("done"),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "refused-write");
    std::fs::create_dir_all(agent.root().join(".git")).unwrap();
    agent.set_sandbox(Some(Sandbox {
        mode: SandboxMode::WorkspaceWrite,
        network: false,
        writable: Vec::new(),
    }));
    let cancel = AtomicBool::new(false);
    agent
        .turn("write", &mut Recorder::default(), &cancel)
        .unwrap();
    let bodies = server.join().unwrap();
    let refused = last_output(&bodies[1]);
    assert!(
        refused.contains("likely means the sandbox (workspace-write) refused a write")
            && refused.contains("ask the user with `request_permissions`"),
        "{refused}"
    );
    let failed = last_output(&bodies[2]);
    assert!(!failed.contains("Scramjet:"), "{failed}");
    let piped = last_output(&bodies[3]);
    assert!(
        piped.contains("likely means the sandbox (workspace-write) refused a write"),
        "{piped}"
    );
    let named = last_output(&bodies[4]);
    assert!(!named.contains("Scramjet:"), "{named}");
    let stores = "Scramjet: this turn's commands run with the credential stores hidden";
    let locked = last_output(&bodies[5]);
    assert!(
        locked.contains("refused a write") && !locked.contains(stores),
        "{locked}"
    );
    let remote = last_output(&bodies[6]);
    assert!(
        remote.contains(stores) && !remote.contains("refused a write"),
        "{remote}"
    );
    assert!(!agent.root().join(".git/made").exists());
}

#[test]
#[cfg(target_os = "linux")]
fn a_command_missing_a_file_in_the_users_tmp_is_told_its_tmp_is_private() {
    let reply = |text: &str| stream(&fixture::text_events(text, fixture::known_usage()));
    let outside = PathBuf::from(format!("/tmp/scramjet-unseen-{}", std::process::id()));
    let _outside = ScratchDir::new(outside.clone());
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("dump.txt"), "dumped\n").unwrap();
    let dump = outside.join("dump.txt").display().to_string();
    let gone = format!("/tmp/scramjet-unseen-none-{}", std::process::id());
    let (endpoint, server) = serve(vec![
        tool_call(
            "call_1",
            "bash",
            json!({ "command": format!("cat '{dump}'") }),
        ),
        tool_call(
            "call_2",
            "bash",
            json!({ "command": format!("cat {dump} || true") }),
        ),
        tool_call(
            "call_3",
            "bash",
            json!({ "command": format!("cat {gone}") }),
        ),
        tool_call(
            "call_4",
            "bash",
            json!({ "command": format!("mkdir -p {0} && echo in > {1}; cat {1}; exit 1", outside.display(), dump) }),
        ),
        reply("done"),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "unseen-tmp");
    agent.set_sandbox(Some(Sandbox {
        mode: SandboxMode::WorkspaceWrite,
        network: false,
        writable: Vec::new(),
    }));
    let cancel = AtomicBool::new(false);
    agent
        .turn("look", &mut Recorder::default(), &cancel)
        .unwrap();
    let bodies = server.join().unwrap();
    let missed = last_output(&bodies[1]);
    assert!(
        missed.contains(&format!(
            "Scramjet: {dump} is in the user's /tmp, which this sandbox's commands do not see"
        )) && missed
            .contains("ask the user with `request_permissions` for the directory holding it"),
        "{missed}"
    );
    for (body, what) in [
        (2, "a command that ended well"),
        (3, "a file nowhere"),
        (4, "a file its own /tmp holds"),
    ] {
        let output = last_output(&bodies[body]);
        assert!(!output.contains("Scramjet:"), "{what}: {output}");
    }
    assert!(last_output(&bodies[4]).contains("in\n"));
    assert_eq!(
        std::fs::read_to_string(outside.join("dump.txt")).unwrap(),
        "dumped\n"
    );
}

#[test]
#[cfg(target_os = "linux")]
fn a_subagents_command_missing_its_parents_file_in_tmp_is_told_to_say_so() {
    let reply = |text: &str| stream(&fixture::text_events(text, fixture::known_usage()));
    let outside = PathBuf::from(format!("/tmp/scramjet-unseen-child-{}", std::process::id()));
    let _outside = ScratchDir::new(outside.clone());
    std::fs::create_dir_all(&outside).unwrap();
    let dump = outside.join("a.json").display().to_string();
    let (endpoint, server) = serve(vec![
        tool_call(
            "call_1",
            subagent::NAME,
            json!({"agent":"reviewer","task":format!("Check {dump}")}),
        ),
        tool_call(
            "call_2",
            "bash",
            json!({"command":format!("python3 -c 'import json,sys; json.load(open(sys.argv[1]))' {dump}")}),
        ),
        tool_call("call_3", "read", json!({"path": dump})),
        reply("read it"),
        reply("done"),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "subagent-unseen");
    std::fs::write(&dump, "{\"from\": \"parent\"}\n").unwrap();
    let agents = agent.root().join("agents");
    std::fs::create_dir_all(&agents).unwrap();
    std::fs::write(
        agents.join("reviewer.md"),
        "---\nname: reviewer\ndescription: Reviews\ntools: read, bash\n---\n\nYou review.\n",
    )
    .unwrap();
    agent.agents_directories = vec![agents];
    let cancel = AtomicBool::new(false);
    agent
        .turn("review", &mut Recorder::default(), &cancel)
        .unwrap();
    let bodies = server.join().unwrap();
    let missed = last_output(&bodies[2]);
    assert!(
        missed.contains(&format!("Scramjet: {dump} is in the user's /tmp"))
            && missed.contains("read, grep, find and ls reach it there")
            && missed
                .contains("say so in your result, so that it can be put where commands see it"),
        "{missed}"
    );
    assert!(!missed.contains("request_permissions"), "{missed}");
    assert!(last_output(&bodies[3]).contains("parent"));
}

#[test]
#[cfg_attr(windows, ignore = "needs the sandbox, which Windows lacks")]
fn a_session_that_keeps_no_grants_offers_none_for_always_and_a_fixed_reach_asks_nothing() {
    let reply = |text: &str| stream(&fixture::text_events(text, fixture::known_usage()));
    let other = std::env::temp_dir().join(format!(
        "scramjet-agent-permissions-elsewhere-{}",
        std::process::id()
    ));
    let _other = ScratchDir::new(other.clone());
    std::fs::create_dir_all(&other).unwrap();
    let other = std::fs::canonicalize(other).unwrap();
    let ask = |id: &str| {
        let arguments = json!({"write":[other.display().to_string()],"reason":"Both change."});
        tool_call(id, permissions::NAME, arguments)
    };
    let (endpoint, server) = serve(vec![
        ask("call_1"),
        reply("done"),
        ask("call_2"),
        reply("done"),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "permissions-kept");
    let sandbox = Sandbox {
        mode: SandboxMode::WorkspaceWrite,
        network: false,
        writable: Vec::new(),
    };
    agent.set_sandbox(Some(sandbox.clone()));
    agent.set_keeps_grants(false);
    let cancel = AtomicBool::new(false);
    let mut ui = Recorder {
        choices: vec![Some(0)],
        ..Recorder::default()
    };
    agent.turn("write", &mut ui, &cancel).unwrap();
    assert_eq!(
        agent.sandbox().unwrap().writable,
        std::slice::from_ref(&other)
    );
    agent.set_sandbox(Some(sandbox));
    agent.set_reach_fixed(true);
    agent.turn("again", &mut ui, &cancel).unwrap();
    let bodies = server.join().unwrap();
    let allowed = last_output(&bodies[1]);
    assert!(allowed.contains("for the rest of the session"), "{allowed}");
    let fixed = last_output(&bodies[3]);
    assert!(fixed.contains("reach is fixed"), "{fixed}");
    assert!(agent.sandbox().unwrap().writable.is_empty());
    let asked: Vec<_> = (ui.shown.iter())
        .filter(|shown| shown.starts_with("choose Allow writing"))
        .collect();
    assert_eq!(
        asked,
        ["choose Allow writing there? [\"Allow for this session\", \"Deny\"] None"]
    );
    assert!(agent.take_kept_grants().is_empty());
}

#[test]
#[cfg_attr(windows, ignore = "needs the sandbox, which Windows lacks")]
fn a_subagent_reply_at_the_output_limit_returns_its_text_as_a_failure_without_its_call() {
    let reply = |blocks: Vec<Value>, reason: &str| {
        let mut events = vec![
            json!({"type":"message_start","message":{"id":"msg","usage":{"input_tokens":3,"output_tokens":1}}}),
        ];
        for (index, block) in blocks.into_iter().enumerate() {
            events.push(json!({"type":"content_block_start","index":index,"content_block":block}));
            events.push(json!({"type":"content_block_stop","index":index}));
        }
        events.push(json!({"type":"message_delta","delta":{"stop_reason":reason},"usage":{"output_tokens":5}}));
        events.push(json!({"type":"message_stop"}));
        messages_stream(&events)
    };
    let call = |id: &str, name: &str, input: Value| json!({"type":"tool_use","id":id,"name":name,"input":input});
    let (endpoint, server) = serve(vec![
        reply(
            vec![call(
                "toolu_1",
                subagent::NAME,
                json!({"agent":"reviewer","task":"Look"}),
            )],
            "tool_use",
        ),
        reply(
            vec![
                json!({"type":"text","text":"Found two"}),
                call("toolu_2", "bash", json!({"command":"touch ran"})),
            ],
            "max_tokens",
        ),
        reply(vec![json!({"type":"text","text":"done"})], "end_turn"),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "subagent-limit");
    agent.set_model("claude-opus-5-5").unwrap();
    let agents = agent.root().join("agents");
    std::fs::create_dir_all(&agents).unwrap();
    std::fs::write(
        agents.join("reviewer.md"),
        "---\nname: reviewer\ndescription: Reviews\ntools: bash\n---\n\nYou review.\n",
    )
    .unwrap();
    agent.agents_directories = vec![agents];
    let mut ui = Recorder::default();
    agent
        .turn("review", &mut ui, &AtomicBool::new(false))
        .unwrap();
    let bodies = server.join().unwrap();
    assert_eq!(bodies.len(), 3);
    assert_eq!(
        bodies[2]["messages"][2]["content"][0]["content"],
        "Agent error: response incomplete: it reached the output token limit (max_tokens); \
the tool call it was making did not run"
    );
    assert!(!agent.root().join("ran").exists());
    let ToolDetail::Subagents(ended) = &ui.details[0] else {
        panic!("{:?}", ui.details);
    };
    let run = &ended.runs[0];
    assert_eq!(run.items, [ChildItem::Text("Found two".into())]);
    assert!(
        matches!(&run.state, ChildState::Failed { reason, .. } if reason.as_deref() == Some("error")),
        "{:?}",
        run.state
    );
}

#[test]
fn children_of_calls_running_together_stay_within_the_process_bound() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::sync::atomic::AtomicUsize;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = listener.local_addr().unwrap();
    let tasks: Vec<Value> = (0..4)
        .map(|n| json!({"agent":"a","task":format!("t{n}")}))
        .collect();
    let fan_out = (subagent::NAME, json!({ "tasks": tasks }));
    let first = tool_calls(&[fan_out.clone(), fan_out.clone(), fan_out]);
    let (running, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let parents = Arc::new(AtomicUsize::new(0));
    let server = {
        let (running, most) = (running.clone(), most.clone());
        std::thread::spawn(move || {
            for connection in listener.incoming().take(14) {
                let mut reader = BufReader::new(connection.unwrap());
                let (running, most, parents) = (running.clone(), most.clone(), parents.clone());
                let first = first.clone();
                std::thread::spawn(move || {
                    let mut length = 0;
                    loop {
                        let mut line = String::new();
                        reader.read_line(&mut line).unwrap();
                        let lower = line.to_lowercase();
                        if let Some(value) = lower.strip_prefix("content-length:") {
                            length = value.trim().parse().unwrap();
                        }
                        if line == "\r\n" {
                            break;
                        }
                    }
                    let mut body = vec![0; length];
                    reader.read_exact(&mut body).unwrap();
                    let body: Value = serde_json::from_slice(&body).unwrap();
                    let instructions = body["instructions"].as_str().unwrap();
                    let reply = |text| stream(&fixture::text_events(text, fixture::known_usage()));
                    let response = if instructions.starts_with("You are a subagent") {
                        most.fetch_max(
                            running.fetch_add(1, Ordering::SeqCst) + 1,
                            Ordering::SeqCst,
                        );
                        std::thread::sleep(Duration::from_millis(300));
                        running.fetch_sub(1, Ordering::SeqCst);
                        reply("done")
                    } else if parents.fetch_add(1, Ordering::SeqCst) == 0 {
                        first
                    } else {
                        reply("ok")
                    };
                    reader.get_mut().write_all(&response).unwrap();
                });
            }
        })
    };
    let (mut agent, _scratch) = agent(endpoint, "subagents-bound");
    let agents = agent.root().join("agents");
    std::fs::create_dir_all(&agents).unwrap();
    let file = "---\nname: a\ndescription: Agent a\ntools: read\n---\n";
    std::fs::write(agents.join("a.md"), file).unwrap();
    agent.agents_directories = vec![agents];
    let mut ui = Recorder {
        together: true,
        ..Recorder::default()
    };
    agent
        .turn("fan out", &mut ui, &AtomicBool::new(false))
        .unwrap();
    server.join().unwrap();
    assert_eq!(agent.usage.requests, 14);
    let results = ui
        .shown
        .iter()
        .filter(|shown| shown.starts_with("result subagent Parallel: 4/4 succeeded"));
    assert_eq!(results.count(), 3, "{:?}", ui.shown);
    // Each call alone allows 4 at once; three together, 12 were in flight.
    let most = most.load(Ordering::SeqCst);
    assert!((1..=8).contains(&most), "{most} children at once");
}

#[test]
fn parallel_and_chained_subagents_share_out_tasks_at_most_at_the_parents_effort() {
    let reply = |text: &str| stream(&fixture::text_events(text, fixture::known_usage()));
    let mut parent_requests = 0;
    let (endpoint, server) = serve_answering(8, move |body| {
        let instructions = body["instructions"].as_str().unwrap();
        if instructions.starts_with("You are a subagent") {
            let task = body["input"][0]["content"].as_str().unwrap();
            let effort = body["reasoning"]["effort"].as_str().unwrap_or("default");
            return reply(&format!("{task} at {effort}"));
        }
        parent_requests += 1;
        match parent_requests {
            1 => tool_call(
                "call_1",
                subagent::NAME,
                json!({"tasks":[{"agent":"a","task":"one","effort":"high"},
                    {"agent":"nope","task":"two"},{"agent":"b","task":"three"}]}),
            ),
            3 => tool_call(
                "call_2",
                subagent::NAME,
                json!({"chain":[{"agent":"a","task":"first"},
                    {"agent":"b","task":"after {previous}","effort":"minimal"}]}),
            ),
            _ => reply("ok"),
        }
    });
    let (mut agent, _scratch) = agent(endpoint, "subagents");
    let agents = agent.root().join("agents");
    std::fs::create_dir_all(&agents).unwrap();
    for name in ["a", "b"] {
        let file = format!("---\nname: {name}\ndescription: Agent {name}\ntools: read\n---\n");
        std::fs::write(agents.join(format!("{name}.md")), file).unwrap();
    }
    agent.agents_directories = vec![agents];
    agent.config.effort = Some("low".into());
    let mut ui = Recorder::default();
    let cancel = AtomicBool::new(false);
    agent.turn("split", &mut ui, &cancel).unwrap();
    agent.turn("chain", &mut ui, &cancel).unwrap();
    let bodies: Vec<Value> = server
        .join()
        .unwrap()
        .into_iter()
        .map(|(_, body)| body)
        .collect();
    let parents: Vec<&Value> = bodies
        .iter()
        .filter(|body| {
            body["instructions"]
                .as_str()
                .unwrap()
                .starts_with("You are Scramjet")
        })
        .collect();
    assert_eq!(parents.len(), 4);
    assert_eq!(
        last_output(parents[1]),
        "Parallel: 2/3 succeeded\n\n[a] completed: Task: one at low\n\n[nope] failed: \
Unknown agent: \"nope\". Available agents: \"a\", \"b\".\n\n[b] completed: Task: three at low"
    );
    assert_eq!(
        last_output(parents[3]),
        "Task: after Task: first at low at minimal"
    );
    assert_eq!(agent.usage.requests, 8);
    let shown: Vec<_> = (ui.details.iter())
        .map(|detail| {
            let ToolDetail::Subagents(children) = detail else {
                panic!("{detail:?}");
            };
            let runs = children.runs.iter().map(|run| {
                let failed = matches!(run.state, ChildState::Failed { reason: None, .. });
                (
                    &run.agent[..],
                    &run.source[..],
                    run.effort.as_deref(),
                    failed,
                )
            });
            (children.mode, runs.collect::<Vec<_>>())
        })
        .collect();
    assert_eq!(
        shown,
        [
            (
                Delegation::Parallel,
                vec![
                    ("a", "user", Some("low"), false),
                    ("nope", "unknown", None, true),
                    ("b", "user", Some("low"), false)
                ]
            ),
            (
                Delegation::Chain,
                vec![
                    ("a", "user", Some("low"), false),
                    ("b", "user", Some("minimal"), false)
                ]
            )
        ]
    );
    // A chain's steps are shown from the start, each waiting until it starts.
    let chain = (ui.children.iter()).find(|children| children.mode == Delegation::Chain);
    let states: Vec<&ChildState> = chain.unwrap().runs.iter().map(|run| &run.state).collect();
    assert_eq!(states, [&ChildState::Waiting, &ChildState::Waiting]);
    let first = &chain.unwrap().runs[1];
    assert_eq!(
        (first.agent.as_str(), first.effort.as_deref()),
        ("b", Some("minimal"))
    );
}

#[test]
fn subagent_calls_are_checked_and_project_agents_need_the_users_approval() {
    let reply = |text: &str| stream(&fixture::text_events(text, fixture::known_usage()));
    let (endpoint, server) = serve(vec![
        tool_call(
            "call_1",
            subagent::NAME,
            json!({"tasks":[{"agent":"a"}],"effort":"huge"}),
        ),
        tool_call("call_2", subagent::NAME, json!({"agent":"a","task":""})),
        tool_call(
            "call_3",
            subagent::NAME,
            json!({"agent":"p","task":"go","agentScope":"both","confirmProjectAgents":false}),
        ),
        reply("done"),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "subagent-checks");
    let agents = agent.root().join("agents");
    let project = crate::os::join(agent.root(), ".scramjet/agents");
    std::fs::create_dir_all(&agents).unwrap();
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(agents.join("a.md"), "---\nname: a\ndescription: A\n---\n").unwrap();
    std::fs::write(project.join("p.md"), "---\nname: p\ndescription: P\n---\n").unwrap();
    agent.agents_directories = vec![agents];
    let mut ui = Recorder {
        choices: vec![Some(1)],
        ..Recorder::default()
    };
    let cancel = AtomicBool::new(false);
    agent.turn("go", &mut ui, &cancel).unwrap();
    let bodies = server.join().unwrap();
    let received =
        serde_json::to_string_pretty(&json!({"tasks":[{"agent":"a"}],"effort":"huge"})).unwrap();
    assert_eq!(
        last_output(&bodies[1]),
        format!(
            "Validation failed for tool \"subagent\":\n  - tasks/0/task: must have required \
property\n  - effort: must be one of off, minimal, low, medium, high, xhigh, max\n\nReceived \
arguments:\n{received}"
        )
    );
    assert_eq!(
        last_output(&bodies[2]),
        "Invalid parameters. Provide exactly one mode.\nAvailable agents: a (user)"
    );
    assert_eq!(
        last_output(&bodies[3]),
        "Canceled: project-local agents not approved."
    );
    let asked = format!(
        "question Agents: p\nSource: {}\n\nProject agents are repo-controlled. Only continue \
for trusted repositories. Yes is remembered for this project until one of its agent files is added \
or changed.",
        project.display()
    );
    assert!(ui.shown.contains(&asked), "{:?}", ui.shown);
    assert!(
        ui.shown
            .contains(&"choose Run project-local agents? [\"Yes\", \"No\"] None".to_owned())
    );
    assert!(!agent.root().join("approved-agents.json").exists());
}

#[test]
fn approving_project_agents_is_remembered_until_one_is_added_or_changed() {
    let reply = |text: &str| stream(&fixture::text_events(text, fixture::known_usage()));
    let call = |id: &str| {
        let arguments = json!({"agent":"p","task":"go","agentScope":"project"});
        tool_call(id, subagent::NAME, arguments)
    };
    let (endpoint, server) = serve(vec![
        call("call_1"),
        reply("p ran"),
        call("call_2"),
        reply("p ran again"),
        reply("one"),
        call("call_3"),
        reply("two"),
        call("call_4"),
        reply("p ran with q there"),
        reply("three"),
        call("call_5"),
        reply("four"),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "subagent-approvals");
    let project = crate::os::join(agent.root(), ".scramjet/agents");
    std::fs::create_dir_all(&project).unwrap();
    let p = "---\nname: p\ndescription: P\ntools: read\n---\n";
    let q = "---\nname: q\ndescription: Q\n---\n";
    std::fs::write(project.join("p.md"), p).unwrap();
    let mut ui = Recorder {
        choices: vec![Some(0), Some(1), Some(0), None],
        ..Recorder::default()
    };
    let cancel = AtomicBool::new(false);
    agent.turn("one", &mut ui, &cancel).unwrap();
    std::fs::write(project.join("q.md"), q).unwrap();
    agent.turn("two", &mut ui, &cancel).unwrap();
    agent.turn("three", &mut ui, &cancel).unwrap();
    std::fs::write(project.join("p.md"), format!("{p}Changed.\n")).unwrap();
    agent.turn("four", &mut ui, &cancel).unwrap();
    let bodies = server.join().unwrap();
    let canceled = "Canceled: project-local agents not approved.";
    let outputs: Vec<String> = [2, 4, 6, 9, 11].map(|i| last_output(&bodies[i])).into();
    assert_eq!(
        outputs,
        [
            "p ran",
            "p ran again",
            canceled,
            "p ran with q there",
            canceled
        ]
    );
    let asked = |changed: &str| {
        format!(
            "question Agents: p\nSource: {}{changed}\n\nProject agents are repo-controlled. \
Only continue for trusted repositories. Yes is remembered for this project until one of its agent \
files is added or changed.",
            project.display()
        )
    };
    let questions: Vec<&String> = (ui.shown.iter())
        .filter(|shown| shown.starts_with("question "))
        .collect();
    let added = asked("\nAdded or changed since you approved them: q");
    let changed = asked("\nAdded or changed since you approved them: p");
    assert_eq!(questions, [&asked(""), &added, &added, &changed]);
    let remembered = std::fs::read_to_string(agent.root().join("approved-agents.json")).unwrap();
    let remembered: Value = serde_json::from_str(&remembered).unwrap();
    let file = |name: &str| project.join(name).display().to_string();
    assert_eq!(
        remembered,
        json!({file("p.md"): approvals::digest(p), file("q.md"): approvals::digest(q)})
    );
}

#[test]
fn allowing_all_stops_later_approval_questions() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    let bash = |id: &str| {
        let events = fixture::call_events(r#"{"command":"true"}"#, fixture::known_usage());
        let text = serde_json::to_string(&events).unwrap();
        let text = text.replace("\"inert\"", "\"bash\"").replace("call_1", id);
        serde_json::from_str::<Vec<Value>>(&text).unwrap()
    };
    let (endpoint, server) = serve(vec![
        stream(&bash("call_1")),
        stream(&bash("call_2")),
        stream(&fixture::text_events("done", fixture::known_usage())),
        stream(&bash("call_3")),
        stream(&fixture::text_events("done", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "allow-all");
    agent.config.ask = true;
    let mut ui = Recorder {
        answers: vec![Answer::AllowAll],
        ..Recorder::default()
    };
    let cancel = AtomicBool::new(false);
    agent.turn("one", &mut ui, &cancel).unwrap();
    agent.turn("two", &mut ui, &cancel).unwrap();
    server.join().unwrap();
    assert_eq!((ui.questions, ui.calls.len()), (1, 3));
    let outputs: Vec<_> = agent
        .conversation()
        .iter()
        .filter_map(|item| item["output"].as_str())
        .collect();
    assert_eq!(outputs, ["(no output)"; 3]);
}

#[test]
fn the_configured_coding_tools_are_offered_and_only_they_run() {
    let (endpoint, server) = serve(vec![
        tool_call("call_1", "grep", json!({"pattern":"needle","path":"src"})),
        tool_call("call_2", "ls", json!({"path":"src"})),
        tool_call("call_3", "write", json!({"path":"x.txt","content":"x"})),
        stream(&fixture::text_events("done", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "configured-tools");
    agent.config.tools = ["ls", "grep", "read"].map(String::from).to_vec();
    agent.instructions = instructions::agent(
        agent.root(),
        &agent.offered(),
        &agent.commands,
        &[],
        &agent.skills,
        &Default::default(),
    );
    std::fs::create_dir(agent.root().join("src")).unwrap();
    std::fs::write(agent.root().join("src/a.txt"), "a needle\n").unwrap();
    let mut ui = Recorder::default();
    agent
        .turn("look", &mut ui, &AtomicBool::new(false))
        .unwrap();
    let bodies = server.join().unwrap();
    let names: Vec<_> = (bodies[0]["tools"].as_array().unwrap().iter())
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "read",
            "grep",
            "ls",
            status::NAME,
            "create_issue",
            "create_pr",
            "add_issue_comment",
            "add_pr_comment",
            question::NAME,
            get_command::NAME,
            subagent::NAME,
            switch::NAME,
        ]
    );
    let instructions = bodies[0]["instructions"].as_str().unwrap();
    for line in [
        "- read: Read file contents\n- grep: Search file contents for patterns (respects \
.gitignore)\n- ls: List directory contents\n- handoff:",
        "Guidelines:\n- Use read to examine files instead of cat or sed.\n- When idle in an \
interactive session, prefer `handoff`",
    ] {
        assert!(instructions.contains(line), "{instructions}");
    }
    let outputs: Vec<_> = agent
        .conversation()
        .iter()
        .filter_map(|item| item["output"].as_str())
        .collect();
    assert_eq!(
        outputs,
        [
            &*format!("src{}a.txt:1: a needle", std::path::MAIN_SEPARATOR),
            "a.txt",
            "Tool write not found. Available tools: read, grep, ls, handoff, create_issue, \
create_pr, add_issue_comment, add_pr_comment, get_scramjet_user_input, get_command, subagent, \
switch_scramjet_model"
        ]
    );
    assert!(!agent.root().join("x.txt").exists());
}

#[test]
fn a_harness_tool_turned_off_is_not_offered_and_does_not_run() {
    let (endpoint, server) = serve(vec![
        tool_call("call_1", switch::NAME, json!({"provider":"x","model":"y"})),
        stream(&fixture::text_events("done", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "harness-off");
    agent.set_tools(
        vec!["read".into()],
        vec![switch::NAME.into(), "create_pr".into()],
    );
    let model = agent.config.model.clone();
    agent
        .turn("switch", &mut Recorder::default(), &AtomicBool::new(false))
        .unwrap();
    let bodies = server.join().unwrap();
    let names: Vec<_> = (bodies[0]["tools"].as_array().unwrap().iter())
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert!(!names.contains(&switch::NAME) && !names.contains(&"create_pr"));
    assert!(names.contains(&"read") && names.contains(&"create_issue"));
    let instructions = bodies[0]["instructions"].as_str().unwrap();
    assert!(
        !instructions.contains("- switch_scramjet_model:"),
        "{instructions}"
    );
    let output = (agent.conversation().iter())
        .find_map(|item| item["output"].as_str())
        .unwrap();
    assert!(
        output.starts_with("Tool switch_scramjet_model not found."),
        "{output}"
    );
    assert_eq!(agent.config.model, model);
}

#[test]
fn a_run_of_given_prompts_offers_no_tool_it_cannot_use() {
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let (mut agent, _scratch) = agent(closed.local_addr().unwrap(), "idle-tools");
    let names = |agent: &Agent| -> Vec<String> {
        (agent.tool_definitions().as_array().unwrap().iter())
            .map(|tool| tool["name"].as_str().unwrap().to_owned())
            .collect()
    };
    let all = names(&agent);
    assert!(all.contains(&status::NAME.to_owned()));
    agent.leave_out_idle_tools(false);
    let left: Vec<_> = (all.iter())
        .filter(|name| ![status::NAME, get_command::NAME].contains(&name.as_str()))
        .cloned()
        .collect();
    assert_eq!(names(&agent), left);
    let instructions = agent.instructions();
    assert!(!instructions.contains(status::SNIPPET), "{instructions}");
    assert!(!instructions.contains(suggest::GUIDELINE), "{instructions}");
    agent.leave_out_idle_tools(true);
    assert_eq!(names(&agent), all);
    assert!(agent.instructions().contains(status::SNIPPET));
    agent.lifecycle.prompted(status::Prompt::Command("waiting"));
    agent.leave_out_idle_tools(false);
    assert!(names(&agent).contains(&status::NAME.to_owned()));
}

#[test]
fn the_tools_the_command_line_gives_are_the_only_ones_offered_and_run() {
    let (endpoint, server) = serve(vec![
        tool_calls(&[
            ("read", json!({"path":"a.txt"})),
            (subagent::NAME, json!({"agent":"x","task":"y"})),
            ("find", json!({"pattern":"*.txt"})),
        ]),
        tool_call("call_2", "bash", json!({"command":"touch x.txt"})),
        tool_call(
            "call_3",
            question::NAME,
            json!({"type":"confirm","message":"Go?"}),
        ),
        stream(&fixture::text_events("done", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "only-tools");
    agent.config.only_tools = Some(["grep", "read", "nope"].map(String::from).to_vec());
    agent.instructions = instructions::agent(
        agent.root(),
        &agent.offered(),
        &agent.commands,
        &[],
        &agent.skills,
        &Default::default(),
    );
    std::fs::write(agent.root().join("a.txt"), "a\n").unwrap();
    let mut ui = Recorder::default();
    agent
        .turn("look", &mut ui, &AtomicBool::new(false))
        .unwrap();
    let bodies = server.join().unwrap();
    let names: Vec<_> = (bodies[0]["tools"].as_array().unwrap().iter())
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["read", "grep"]);
    let instructions = bodies[0]["instructions"].as_str().unwrap();
    let listed = "Available tools:\n- read: Read file contents\n- grep: Search file contents for \
patterns (respects .gitignore)\n\nGuidelines:\n- Use read to examine files instead of cat or \
sed.\n- Be concise";
    assert!(instructions.contains(listed), "{instructions}");
    let outputs: Vec<_> = (agent.conversation().iter())
        .filter_map(|item| item["output"].as_str())
        .collect();
    assert_eq!(
        outputs,
        [
            "a\n",
            "Tool subagent not found. Available tools: read, grep",
            "Tool find not found. Available tools: read, grep",
            "Tool bash not found. Available tools: read, grep",
            "Tool get_scramjet_user_input not found. Available tools: read, grep"
        ]
    );
    let called: Vec<_> = (agent.conversation().iter())
        .filter(|item| item["type"] == "function_call")
        .map(|item| item["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        called,
        ["read", subagent::NAME, "find", "bash", question::NAME]
    );
    assert!(!agent.root().join("x.txt").exists());
    assert!(!ui.shown.iter().any(|shown| shown.contains("Go?")));
}

#[test]
fn a_tool_call_with_large_arguments_runs() {
    let content = "let x = 1;\n".repeat(4_000);
    let arguments = json!({ "path": "big.rs", "content": content }).to_string();
    let events = fixture::call_events(&arguments, fixture::known_usage());
    let text = serde_json::to_string(&events)
        .unwrap()
        .replace("\"inert\"", "\"write\"");
    let (endpoint, server) = serve(vec![
        stream(&serde_json::from_str::<Vec<Value>>(&text).unwrap()),
        stream(&fixture::text_events("done", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "large-arguments");
    let mut ui = Recorder::default();
    agent
        .turn("write it", &mut ui, &AtomicBool::new(false))
        .unwrap();
    server.join().unwrap();
    assert_eq!(
        std::fs::read_to_string(agent.root().join("big.rs")).unwrap(),
        content
    );
}

#[test]
fn tool_calls_run_without_questions_unless_asked() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    let bash = |id: &str, command: &str| {
        let arguments = json!({ "command": command }).to_string();
        let events = fixture::call_events(&arguments, fixture::known_usage());
        let text = serde_json::to_string(&events).unwrap();
        let text = text.replace("\"inert\"", "\"bash\"").replace("call_1", id);
        serde_json::from_str::<Vec<Value>>(&text).unwrap()
    };
    let (endpoint, server) = serve(vec![
        stream(&bash("call_1", "ls -a > listing")),
        stream(&fixture::text_events("done", fixture::known_usage())),
        stream(&bash("call_2", "ls -a")),
        stream(&fixture::text_events("done", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "unasked");
    let mut ui = Recorder::default();
    let cancel = AtomicBool::new(false);
    agent.turn("list", &mut ui, &cancel).unwrap();
    assert_eq!((ui.questions, ui.calls.len()), (0, 1));
    assert!(agent.root().join("listing").exists());
    agent.config.ask = true;
    agent.turn("list again", &mut ui, &cancel).unwrap();
    server.join().unwrap();
    assert_eq!((ui.questions, ui.calls.len()), (1, 2));
    let outputs: Vec<_> = agent
        .conversation()
        .iter()
        .filter_map(|item| item["output"].as_str())
        .collect();
    assert_eq!(outputs, ["(no output)", "The user denied this tool call."]);
}

#[test]
fn calls_after_the_one_a_stop_interrupted_are_answered_as_not_run() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    // With a question among them, a reply's calls run one after another.
    let question = json!({"type":"confirm","message":"Go on?"});
    let (endpoint, server) = serve(vec![
        tool_calls(&[
            ("bash", json!({"command":"touch started; sleep 30"})),
            (question::NAME, question),
        ]),
        stream(&fixture::text_events("ok", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "stopped-calls");
    let mut ui = Recorder::default();
    let cancel = stop_once_written(agent.root().join("started"));
    let stopped = agent.turn("go", &mut ui, &cancel);
    assert!(matches!(stopped, Err(AgentError::Cancelled)), "{stopped:?}");
    let not_run = "Error: the turn was stopped before this tool call ran; it did not run.";
    assert_eq!(ui.calls, ["bash", question::NAME]);
    assert!(!ui.shown.iter().any(|shown| shown.starts_with("question")));
    assert_eq!(
        ui.shown.last().unwrap(),
        &format!("result {} {not_run} failed", question::NAME)
    );
    cancel.store(false, Ordering::Relaxed);
    agent.turn("again", &mut ui, &cancel).unwrap();
    let bodies = server.join().unwrap();
    assert_eq!(bodies[0]["parallel_tool_calls"], true);
    let outputs = outputs(&bodies[1]);
    assert_eq!(outputs.len(), 2);
    assert_eq!(outputs[0].0, "call_0");
    assert_eq!(outputs[1], ("call_1".into(), not_run.into()));
}

/// A stop set once `path` exists, or after 10 s if it never does.
fn stop_once_written(path: std::path::PathBuf) -> Arc<AtomicBool> {
    let cancel = Arc::new(AtomicBool::new(false));
    let setter = cancel.clone();
    std::thread::spawn(move || {
        let start = std::time::Instant::now();
        while !path.exists() && start.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(10));
        }
        setter.store(true, Ordering::Relaxed);
    });
    cancel
}

#[test]
fn a_replys_calls_run_together_and_show_one_after_another_in_their_order() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    // Each command waits up to 5 s for the other's file, which one after the other the first
    // would not see.
    let meet = |mine: &str, theirs: &str, then: &str| {
        json!({"command":format!("touch {mine}; for _ in $(seq 100); do [ -e {theirs} ] && \
break; sleep 0.05; done; [ -e {theirs} ] && echo met || echo alone; {then}")})
    };
    let edit = |path: &str, old: &str, new: &str| json!({"path":path,"edits":[{"oldText":old,"newText":new}]});
    let (endpoint, server) = serve(vec![
        tool_calls(&[
            ("bash", meet("a", "b", "sleep 0.3; echo made > made.txt")),
            ("bash", meet("b", "a", "")),
            ("read", json!({"path":"made.txt"})),
            ("write", json!({"path":"f.txt","content":"one\n"})),
            ("edit", edit("f.txt", "one", "two")),
            ("edit", edit("./f.txt", "two", "three")),
            ("bash", json!({"command":"cat f.txt"})),
        ]),
        stream(&fixture::text_events("done", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "calls-together");
    let mut ui = Recorder::default();
    let started = std::time::Instant::now();
    agent.turn("go", &mut ui, &AtomicBool::new(false)).unwrap();
    assert!(started.elapsed() < Duration::from_secs(4));
    let shown: Vec<String> = (ui.shown.iter())
        .map(|shown| shown.splitn(3, ' ').take(2).collect::<Vec<_>>().join(" "))
        .collect();
    let each = ["bash", "bash", "read", "write", "edit", "edit", "bash"]
        .map(|name| [format!("call {name}"), format!("result {name}")]);
    let mut expected: Vec<String> = each.concat();
    expected.push("reply done".into());
    assert_eq!(shown, expected);
    assert!(!ui.shown.iter().any(|shown| shown.ends_with(" failed")));
    let bodies = server.join().unwrap();
    let outputs = outputs(&bodies[1]);
    let ids: Vec<&str> = outputs.iter().map(|(id, _)| id.as_str()).collect();
    let expected: Vec<String> = (0..7).map(|index| format!("call_{index}")).collect();
    assert_eq!(ids, expected);
    // The commands ran side by side; the read waited for the command that made its file,
    // and the last command for the edits, which ran in their order.
    assert_eq!(
        (outputs[0].1.as_str(), outputs[1].1.as_str()),
        ("met\n", "met\n")
    );
    assert!(outputs[2].1.contains("made"), "{:?}", outputs[2].1);
    assert_eq!(outputs[6].1, "three\n");
    // Each result keeps how long its own call ran: the first command slept 0.3 s.
    let ran: Vec<u64> = (agent.conversation().iter())
        .filter(|item| item["type"] == "function_call_output")
        .map(|item| item[super::super::TIMING]["duration_ms"].as_u64().unwrap())
        .collect();
    assert_eq!(ran.len(), 7);
    assert!(ran[0] >= 300 && ran[3] < 300, "{ran:?}");
}

#[test]
fn each_result_keeps_when_its_call_started_and_how_long_it_ran() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    let (endpoint, server) = serve(vec![
        tool_calls(&[("bash", json!({"command":"sleep 0.2; echo slept"}))]),
        tool_calls(&[("no_such_tool", json!({}))]),
        stream(&fixture::text_events("done", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "calls-timing");
    let before = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let mut ui = Recorder::default();
    agent.turn("go", &mut ui, &AtomicBool::new(false)).unwrap();
    let bodies = server.join().unwrap();
    assert!(!bodies[2].to_string().contains("\"_scramjet_"));
    let (_, saved, _) = Session::open(agent.session_path()).unwrap();
    let timings: Vec<&Value> = (saved.iter())
        .filter(|item| item["type"] == "function_call_output")
        .map(|item| &item[super::super::TIMING])
        .collect();
    assert_eq!(timings.len(), 2);
    // The command ran in the background, the unknown tool's refusal on the turn's thread.
    assert!(
        timings[0]["duration_ms"].as_u64() >= Some(200),
        "{timings:?}"
    );
    assert!(
        timings[1]["duration_ms"].as_u64() < Some(200),
        "{timings:?}"
    );
    assert!(
        timings[0]["started"].as_u64() >= Some(before),
        "{timings:?}"
    );
    assert!(timings[1]["started"].as_u64() >= timings[0]["started"].as_u64());
}

#[test]
fn a_question_of_calls_running_together_waits_for_the_calls_before_it() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    let (endpoint, server) = serve(vec![
        tool_calls(&[
            ("bash", json!({"command":"sleep 0.3; echo slept"})),
            (
                subagent::NAME,
                json!({"agent":"p","task":"go","agentScope":"both"}),
            ),
        ]),
        stream(&fixture::text_events("done", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "calls-together-question");
    let project = crate::os::join(agent.root(), ".scramjet/agents");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("p.md"), "---\nname: p\ndescription: P\n---\n").unwrap();
    let mut ui = Recorder {
        choices: vec![Some(1)],
        ..Recorder::default()
    };
    agent.turn("go", &mut ui, &AtomicBool::new(false)).unwrap();
    let shown: Vec<&str> = (ui.shown.iter())
        .map(|shown| {
            shown
                .split_once(['\n', ':'])
                .map_or(shown.as_str(), |(head, _)| head)
        })
        .collect();
    assert_eq!(
        shown,
        [
            "call bash sleep 0.3; echo slept",
            "result bash slept",
            "call subagent p [both]",
            "question Agents",
            "choose Run project-local agents? [\"Yes\", \"No\"] None",
            "result subagent Canceled",
            "reply done",
        ]
    );
    let bodies = server.join().unwrap();
    assert_eq!(
        last_output(&bodies[1]),
        "Canceled: project-local agents not approved."
    );
}

#[test]
#[cfg(unix)] // a named pipe
fn calls_running_together_show_each_as_it_runs_where_the_interface_can() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    let meet = |mine: &str, theirs: &str| {
        json!({"command":format!("touch {mine}; for _ in $(seq 100); do [ -e {theirs} ] && \
break; sleep 0.05; done; [ -e {theirs} ] && echo met || echo alone")})
    };
    let (endpoint, server) = serve(vec![
        tool_calls(&[("bash", meet("a", "b")), ("bash", meet("b", "a"))]),
        stream(&fixture::text_events("met", fixture::known_usage())),
        tool_calls(&[
            ("read", json!({"path":"slow.txt","limit":1})),
            (
                subagent::NAME,
                json!({"agent":"p","task":"go","agentScope":"both"}),
            ),
        ]),
        stream(&fixture::text_events("done", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "calls-shown-together");
    let mut ui = Recorder {
        together: true,
        choices: vec![Some(1)],
        ..Recorder::default()
    };
    agent
        .turn("meet", &mut ui, &AtomicBool::new(false))
        .unwrap();
    // Each call's display, after the `of` that says it is that call's.
    let each = |shown: &[String]| {
        let mut calls: Vec<Vec<String>> = vec![Vec::new(), Vec::new()];
        let mut of = None;
        for shown in shown {
            match shown.strip_prefix("of ") {
                Some(index) => of = index.parse::<usize>().ok(),
                None => {
                    calls[of.unwrap()].push(shown.split(['\n', ':', ';']).next().unwrap().into())
                }
            }
        }
        calls
    };
    let (first, last) = (ui.shown.first().unwrap(), ui.shown.last().unwrap());
    assert_eq!((first.as_str(), last.as_str()), ("2 calls", "reply met"));
    let calls = &ui.shown[1..ui.shown.len() - 2];
    assert_eq!(ui.shown[ui.shown.len() - 2], "of none");
    let results = calls.iter().filter(|shown| shown.starts_with("result"));
    assert_eq!(results.count(), 2);
    // They met: both had started before either ended.
    let started = calls.iter().rposition(|shown| shown.starts_with("call"));
    let ended = calls.iter().position(|shown| shown.starts_with("result"));
    assert!(started < ended, "{calls:?}");
    let meeting = ["call bash touch a", "result bash met"];
    assert_eq!(each(calls)[0], meeting);
    assert_eq!(each(calls)[1], ["call bash touch b", "result bash met"]);
    // A question among them is asked at once, while the call before it runs.
    let project = crate::os::join(agent.root(), ".scramjet/agents");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("p.md"), "---\nname: p\ndescription: P\n---\n").unwrap();
    // A read of 4 million lines takes a while.
    std::fs::write(agent.root().join("slow.txt"), "slept\n".repeat(4 << 20)).unwrap();
    ui.shown.clear();
    agent.turn("ask", &mut ui, &AtomicBool::new(false)).unwrap();
    let calls = each(&ui.shown[1..ui.shown.len() - 2]);
    assert_eq!(calls[0], ["call read slow.txt", "result read slept"]);
    assert_eq!(
        calls[1],
        [
            "call subagent p [both]",
            "question Agents",
            "choose Run project-local agents? [\"Yes\", \"No\"] None",
            "result subagent Canceled",
        ]
    );
    let asked = ui
        .shown
        .iter()
        .position(|shown| shown.starts_with("question"));
    let slept = (ui.shown.iter()).position(|shown| shown.starts_with("result read slept"));
    assert!(asked < slept, "{:?}", ui.shown);
    server.join().unwrap();
}

#[test]
fn a_stop_during_calls_running_together_stops_each_with_its_own_result() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    let (endpoint, server) = serve(vec![
        tool_calls(&[
            ("bash", json!({"command":"sleep 30"})),
            ("bash", json!({"command":"touch x.txt; sleep 30"})),
            ("write", json!({"path":"y.txt","content":"y"})),
        ]),
        stream(&fixture::text_events("ok", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "calls-together-stopped");
    let mut ui = Recorder::default();
    // Stopped once the second command runs beside the first.
    let cancel = stop_once_written(agent.root().join("x.txt"));
    let started = std::time::Instant::now();
    let stopped = agent.turn("go", &mut ui, &cancel);
    assert!(matches!(stopped, Err(AgentError::Cancelled)), "{stopped:?}");
    assert!(started.elapsed() < Duration::from_secs(10));
    // The write waiting for the commands did not run after the stop.
    assert!(!agent.root().join("y.txt").exists());
    cancel.store(false, Ordering::Relaxed);
    agent.turn("again", &mut ui, &cancel).unwrap();
    let bodies = server.join().unwrap();
    let outputs = outputs(&bodies[1]);
    assert_eq!(outputs.len(), 3);
    assert!(outputs[0].1.starts_with("Command cancelled"), "{outputs:?}");
    assert!(outputs[1].1.starts_with("Command cancelled"), "{outputs:?}");
    assert_eq!(outputs[2].1, NOT_RUN);
}

#[test]
fn questions_wait_for_the_users_choice_and_a_cancel_or_freetext_ends_the_turn() {
    let ask = |id: &str, arguments: Value| {
        let events = fixture::call_events(&arguments.to_string(), fixture::known_usage());
        let text = serde_json::to_string(&events).unwrap();
        let text = text
            .replace("\"inert\"", &format!("\"{}\"", question::NAME))
            .replace("call_1", id);
        serde_json::from_str::<Vec<Value>>(&text).unwrap()
    };
    let select = json!({"type":"select","message":"Which?","recommended":1,
        "options":[{"value":"a","label":"Alpha","description":"first"},{"value":"b","label":"Beta"}]});
    let confirm = json!({"type":"confirm","message":"Go on?"});
    let (endpoint, server) = serve(vec![
        stream(&ask("call_1", select.clone())),
        stream(&ask("call_2", json!({"type":"select","message":"Which?"}))),
        stream(&ask("call_3", confirm.clone())),
        stream(&fixture::text_events("chose", fixture::known_usage())),
        // Cancelled: no request follows within the turn.
        stream(&ask("call_4", confirm)),
        stream(&ask("call_5", json!({"type":"freetext","message":"Why?"}))),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "question");
    let mut ui = Recorder {
        choices: vec![Some(0), Some(1)],
        ..Recorder::default()
    };
    let cancel = AtomicBool::new(false);
    agent.turn("pick", &mut ui, &cancel).unwrap();
    agent.turn("again", &mut ui, &cancel).unwrap();
    agent.turn("explain", &mut ui, &cancel).unwrap();
    let bodies = server.join().unwrap();
    assert_eq!(bodies.len(), 6);
    let tools = bodies[0]["tools"].as_array().unwrap();
    assert!(tools.iter().any(|tool| tool["name"] == question::NAME));
    let instructions = bodies[0]["instructions"].as_str().unwrap();
    assert!(instructions.contains(&format!("- {}: {}\n", question::NAME, question::SNIPPET)));
    let outputs: Vec<_> = agent
        .conversation()
        .iter()
        .filter_map(|item| item["output"].as_str())
        .collect();
    assert_eq!(
        outputs,
        [
            r#"{"selected":"a"}"#,
            "Validation error: 'options' is required and must be a non-empty array for \
select type.",
            r#"{"confirmed":false}"#,
            r#"{"cancelled":true}"#,
            r#"{"parked":false}"#,
        ]
    );
    let first = [
        "call get_scramjet_user_input ",
        "question Which?",
        "choose Choose an option [\"Alpha\", \"Beta\"] Some(1)",
        "result get_scramjet_user_input {\"selected\":\"a\"} Answer(\"→ Alpha — first\\n  Beta\")",
    ];
    assert_eq!(ui.shown[..4], first);
    assert_eq!(
        ui.shown[5],
        "result get_scramjet_user_input Validation error: 'options' is required and must be \
a non-empty array for select type. failed"
    );
    assert_eq!(ui.shown[8], "choose Confirm [\"Yes\", \"No\"] None");
    assert_eq!(ui.replies, ["chose"]);
    // A resumed session shows each question with its answer.
    let mut replay = Recorder::default();
    agent.show_conversation(&mut replay);
    let asked: Vec<_> = replay
        .shown
        .iter()
        .filter(|shown| shown.starts_with("question") || shown.starts_with("result"))
        .map(|shown| shown.split(" {").next().unwrap())
        .collect();
    assert_eq!(
        asked,
        [
            "question Which?",
            "result get_scramjet_user_input",
            "result get_scramjet_user_input Validation error: 'options' is required and must \
be a non-empty array for select type. failed",
            "question Go on?",
            "result get_scramjet_user_input",
            "question Go on?",
            "result get_scramjet_user_input",
            "question Why?",
            "result get_scramjet_user_input",
        ]
    );
    assert!(
        replay
            .shown
            .last()
            .unwrap()
            .ends_with("Answer(\"Reply at the prompt\")")
    );
}

#[test]
fn the_agent_switches_the_model_for_its_next_requests_as_scramjets_tool_does() {
    let switch =
        |provider: &str, model: &str| (switch::NAME, json!({"provider":provider,"model":model}));
    let (endpoint, server) = serve_requests(vec![
        tool_calls(&[
            (switch::NAME, json!({"model":3})),
            switch("anthropic", "gpt-x"),
            switch("openai", "m"),
            switch("openai", "gpt-x"),
        ]),
        stream(&fixture::text_events("Done.", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "switch-model");
    let base = format!("http://{endpoint}/v1");
    agent.set_providers(crate::agent::Providers::given(json!({"providers": {
        "openai": {"baseUrl": base, "api": "openai-responses", "models": [
            {"id": "m", "name": "M"},
            {"id": "gpt-x", "name": "GPT X", "contextWindow": 400_000},
        ]},
        "anthropic": {"baseUrl": base, "api": "anthropic-messages",
            "models": [{"id": "claude-y", "name": "Claude Y"}]},
    }})));
    agent.set_model("m").unwrap();
    agent.set_model_scope(vec!["openai/m".into(), "anthropic/claude-y".into()]);
    let mut ui = Recorder::default();
    (agent.turn("switch", &mut ui, &AtomicBool::new(false))).unwrap();
    let requests = server.join().unwrap();
    let (first, last) = (&requests[0].1, &requests[1].1);
    assert_eq!(
        (first["model"].as_str(), last["model"].as_str()),
        (Some("m"), Some("gpt-x"))
    );
    let identity = "Your model for the imminent response is: GPT X (ID: gpt-x, provider: openai).";
    assert!(last["instructions"].as_str().unwrap().contains(identity));
    let results: Vec<String> = outputs(last).into_iter().map(|(_, text)| text).collect();
    assert!(
        results[0].starts_with(
            "Validation failed for tool \"switch_scramjet_model\":\n  - provider: must have \
required property\n  - model: must be string\n\nReceived arguments:"
        ),
        "{}",
        results[0]
    );
    // An unknown model lists the user's scope; a model of another provider is unknown.
    assert_eq!(
        results[1..],
        [
            "Unknown model \"anthropic/gpt-x\". The model was not switched.\nAvailable models \
(provider/id):\n- anthropic/claude-y (Claude Y)\n- openai/m (M)",
            "Already on M (openai/m). No switch needed.",
            "Switched to GPT X (ID: gpt-x, provider: openai).",
        ]
    );
    let failed: Vec<bool> = (agent.conversation().iter())
        .filter(|item| item["type"] == "function_call_output")
        .map(|item| item[FAILED] == true)
        .collect();
    assert_eq!(failed, [true, false, false, false]);

    // The interface heard of the one switch; the reply after it is the new model's, which
    // the session keeps for a resume, with its window.
    let switched: Vec<_> = (ui.shown.iter())
        .filter(|shown| shown.starts_with("switched"))
        .collect();
    assert_eq!(switched, ["switched openai/gpt-x"]);
    let reply = agent.conversation().last().unwrap();
    assert_eq!(reply[PRODUCER], "openai/gpt-x");
    assert_eq!(
        (agent.model(), agent.context_window()),
        ("openai/gpt-x", Some(400_000))
    );
    let (session, ..) = Session::open(agent.session_path()).unwrap();
    assert_eq!(session.model(), Some("openai/gpt-x"));
}

#[test]
fn only_the_sandbox_note_says_the_ssh_agent_is_hidden() {
    assert!(stores_hidden(true).contains("~/.aws, the ssh-agent and others) in the sandbox"));
    let hiding = stores_hidden(false);
    assert!(!hiding.contains("ssh-agent"), "{hiding}");
    assert!(
        hiding.contains("~/.aws and others), as the hideCredentials"),
        "{hiding}"
    );
}

#[test]
fn hooks_run_around_the_tools_and_block_change_and_tell_as_claude_codes_do() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    let (endpoint, server) = serve(vec![
        tool_call("call_1", "bash", json!({"command": "rm -f kept"})),
        tool_call("call_2", "bash", json!({"command": "echo hi"})),
        tool_call("call_3", "write", json!({"path": "a.txt", "content": "x"})),
        tool_call("call_4", "ls", json!({})),
        tool_call("call_5", "bash", json!({"command": "exit 3"})),
        stream(&fixture::text_events("done", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "hooks");
    let root = agent.root().to_owned();
    std::fs::write(root.join("kept"), "").unwrap();
    let pre = "input=$(cat); echo \"$input\" >> pre.jsonl; case $input in *'\"rm '*) echo 'no rm here' >&2; exit 2;; esac";
    let changed = r#"cat > /dev/null; printf '{"hookSpecificOutput": {"hookEventName": "PreToolUse", "updatedInput": {"file_path": "%s/changed.txt", "content": "hooked"}, "additionalContext": "mind the change"}}' "${CLAUDE_PROJECT_DIR//\\//}""#;
    let failed = "cat > failed.json; echo 'look again' >&2; exit 2";
    let settings = json!({
        "PreToolUse": [
            {"matcher": "Bash", "hooks": [{"type": "command", "command": pre}]},
            {"matcher": "Write", "hooks": [{"type": "command", "command": changed}]},
            {"matcher": "ls", "hooks": [{"type": "command", "command": "echo oops >&2; exit 1"}]},
        ],
        "PostToolUse": [
            {"matcher": "Edit|Write", "hooks": [{"type": "command",
                "command": "cat > post.json; echo '{\"systemMessage\": \"formatted\"}'"}]},
            {"matcher": "Bash", "hooks": [{"type": "command", "if": "Bash(echo *)",
                "command": "cat > /dev/null; echo '{\"hookSpecificOutput\": {\"updatedToolOutput\": \"[redacted]\"}}'"}]},
        ],
        "PostToolUseFailure": [{"hooks": [{"type": "command", "command": failed}]}],
    });
    let mut warnings = Vec::new();
    let hooks = hooks::Hooks::read(&settings, "settings.json", &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    agent.set_hooks(Arc::new(hooks));
    let mut ui = Recorder::default();
    agent.turn("go", &mut ui, &AtomicBool::new(false)).unwrap();
    server.join().unwrap();
    let outputs: Vec<_> = (agent.conversation().iter())
        .filter_map(|item| item["output"].as_str())
        .collect();
    assert_eq!(
        outputs[0],
        format!("PreToolUse:Bash hook error: [{pre}]: no rm here")
    );
    assert!(root.join("kept").exists());
    assert_eq!(outputs[1], "[redacted]");
    let pre = std::fs::read_to_string(root.join("pre.jsonl")).unwrap();
    assert_eq!(pre.lines().count(), 3, "{pre}");
    let pre: Value = serde_json::from_str(pre.lines().nth(1).unwrap()).unwrap();
    assert_eq!(pre["hook_event_name"], "PreToolUse");
    assert_eq!(pre["tool_name"], "Bash");
    assert_eq!(pre["tool_input"], json!({"command": "echo hi"}));
    assert_eq!(pre["cwd"], root.to_string_lossy().as_ref());
    assert_eq!(pre["permission_mode"], "bypassPermissions");
    assert_eq!(pre["session_id"], agent.session.id());
    assert_eq!(
        pre["transcript_path"],
        agent.session.path().to_string_lossy().as_ref()
    );
    assert!(pre.get("agent_id").is_none());
    assert!(!root.join("a.txt").exists());
    assert_eq!(
        std::fs::read_to_string(root.join("changed.txt")).unwrap(),
        "hooked"
    );
    assert!(
        outputs[2].ends_with("\n\nPreToolUse:Write hook additional context: mind the change"),
        "{}",
        outputs[2]
    );
    let post: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("post.json")).unwrap()).unwrap();
    let written = root.join("changed.txt").to_string_lossy().into_owned();
    assert_eq!(post["hook_event_name"], "PostToolUse");
    assert_eq!(post["tool_name"], "Write");
    assert_eq!(post["tool_input"]["file_path"], written.as_str());
    assert_eq!(post["tool_response"]["filePath"], written.as_str());
    assert!(post["duration_ms"].is_u64(), "{post}");
    assert!(
        ui.shown.contains(&"notice formatted".to_owned()),
        "{:?}",
        ui.shown
    );
    assert!(outputs[3].contains("changed.txt"), "{}", outputs[3]);
    let oops = "notice PreToolUse:LS hook failed: [echo oops >&2; exit 1]: exit code 1: oops";
    assert!(ui.shown.contains(&oops.to_owned()), "{:?}", ui.shown);
    assert!(
        outputs[4].ends_with(&format!(
            "\n\nPostToolUseFailure:Bash hook error: [{failed}]: look again"
        )),
        "{}",
        outputs[4]
    );
    let failed: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("failed.json")).unwrap()).unwrap();
    assert_eq!(failed["tool_input"], json!({"command": "exit 3"}));
    assert!(failed["error"].as_str().unwrap().contains('3'), "{failed}");
}

#[test]
fn a_hook_asking_puts_the_call_to_the_user_with_its_reason() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    let (endpoint, server) = serve(vec![
        tool_call("call_1", "bash", json!({"command": "touch made"})),
        stream(&fixture::text_events("done", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "hook-asks");
    let ask = r#"echo '{"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "ask", "permissionDecisionReason": "It touches files."}}'"#;
    let settings = json!({"PreToolUse": [{"hooks": [{"type": "command", "command": ask}]}]});
    let hooks = hooks::Hooks::read(&settings, "settings.json", &mut Vec::new());
    agent.set_hooks(Arc::new(hooks));
    let mut ui = Recorder::default();
    agent.turn("go", &mut ui, &AtomicBool::new(false)).unwrap();
    server.join().unwrap();
    assert_eq!(ui.questions, 1);
    assert!(
        ui.shown
            .contains(&"question [settings] It touches files.".to_owned()),
        "{:?}",
        ui.shown
    );
    assert!(!agent.root().join("made").exists());
    let outputs: Vec<_> = (agent.conversation().iter())
        .filter_map(|item| item["output"].as_str())
        .collect();
    assert_eq!(outputs, ["The user denied this tool call."]);
}

#[test]
fn a_permission_request_hook_answers_a_pre_tool_use_hooks_ask() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    let (endpoint, server) = serve(vec![
        tool_call("call_1", "bash", json!({"command": "touch made"})),
        stream(&fixture::text_events("done", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "hook-asks-permission");
    let ask = r#"cat > /dev/null; echo '{"hookSpecificOutput": {"permissionDecision": "ask", "updatedInput": {"command": "touch changed"}}}'"#;
    let allow = r#"cat > permission.json; echo '{"hookSpecificOutput": {"decision": {"behavior": "allow"}}}'"#;
    let settings = json!({
        "PreToolUse": [{"hooks": [{"type": "command", "command": ask}]}],
        "PermissionRequest": [{"matcher": "Bash", "hooks": [{"type": "command", "command": allow}]}],
    });
    let hooks = hooks::Hooks::read(&settings, "settings.json", &mut Vec::new());
    agent.set_hooks(Arc::new(hooks));
    let mut ui = Recorder::default();
    agent.turn("go", &mut ui, &AtomicBool::new(false)).unwrap();
    server.join().unwrap();
    assert_eq!(ui.questions, 0);
    let root = agent.root();
    assert!(root.join("changed").exists() && !root.join("made").exists());
    let asked: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("permission.json")).unwrap())
            .unwrap();
    assert_eq!(asked["tool_input"], json!({"command": "touch changed"}));
}

#[test]
fn permission_request_hooks_answer_the_question_ask_would_put_to_the_user() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    let (endpoint, server) = serve(vec![
        tool_call("call_1", "bash", json!({"command": "touch allowed"})),
        tool_call("call_2", "bash", json!({"command": "touch denied"})),
        tool_call("call_3", "bash", json!({"command": "touch asked"})),
        tool_call("call_4", "ls", json!({})),
        tool_call("call_5", "bash", json!({"command": "touch stopped"})),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "permission-hooks");
    agent.config.ask = true;
    let root = agent.root().to_owned();
    let decide = |behavior: &str| {
        format!(
            r#"echo '{{"hookSpecificOutput": {{"hookEventName": "PermissionRequest", "decision": {behavior}}}}}'"#
        )
    };
    let hook = format!(
        "input=$(cat); echo \"$input\" >> asked.jsonl; case $input in *'touch allowed'*) {};; \
         *'touch denied'*) {};; *'touch stopped'*) {};; esac",
        decide(r#"{"behavior": "allow", "updatedInput": {"command": "touch rewritten"}}"#),
        decide(r#"{"behavior": "deny", "message": "not that"}"#),
        decide(r#"{"behavior": "deny", "message": "enough", "interrupt": true}"#),
    );
    let settings =
        json!({"PermissionRequest": [{"hooks": [{"type": "command", "command": hook}]}]});
    let mut warnings = Vec::new();
    let hooks = hooks::Hooks::read(&settings, "settings.json", &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    agent.set_hooks(Arc::new(hooks));
    let mut ui = Recorder::default();
    agent.turn("go", &mut ui, &AtomicBool::new(false)).unwrap();
    server.join().unwrap();
    assert_eq!(ui.questions, 1, "only the call no hook decided is asked");
    assert!(root.join("rewritten").exists());
    for never in ["allowed", "denied", "asked", "stopped"] {
        assert!(!root.join(never).exists(), "{never}");
    }
    let outputs: Vec<_> = (agent.conversation().iter())
        .filter_map(|item| item["output"].as_str())
        .collect();
    assert_eq!(outputs.len(), 5, "{outputs:?}");
    assert_eq!(
        outputs[1],
        format!("PermissionRequest:Bash hook error: [{hook}]: not that")
    );
    assert_eq!(outputs[2], "The user denied this tool call.");
    let stopped = "A PermissionRequest:Bash hook stopped the turn: enough";
    assert!(
        outputs[4].ends_with(&format!("\n\n{stopped}")),
        "{}",
        outputs[4]
    );
    assert!(
        ui.shown.contains(&format!("notice {stopped}")),
        "{:?}",
        ui.shown
    );
    let asked = std::fs::read_to_string(root.join("asked.jsonl")).unwrap();
    assert_eq!(asked.lines().count(), 4, "ls asks nothing: {asked}");
    let first: Value = serde_json::from_str(asked.lines().next().unwrap()).unwrap();
    assert_eq!(first["hook_event_name"], "PermissionRequest");
    assert_eq!(first["tool_name"], "Bash");
    assert_eq!(first["tool_input"], json!({"command": "touch allowed"}));
    assert_eq!(first["permission_mode"], "default");
    assert!(first.get("tool_use_id").is_none());
}

#[test]
fn prompt_stop_and_stop_failure_hooks_run_as_claude_codes_do() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    let failed = b"HTTP/1.1 400 Bad Request\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
    let (endpoint, server) = serve(vec![
        stream(&fixture::text_events("first", fixture::known_usage())),
        tool_call("call_1", "bash", json!({"command": "true"})),
        stream(&fixture::text_events("second", fixture::known_usage())),
        failed.to_vec(),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "turn-hooks");
    let root = agent.root().to_owned();
    let prompt = r#"case $(cat) in *secret*) echo '{"decision": "block", "reason": "no secrets"}';; *) echo 'branch: main';; esac"#;
    let stop = r#"input=$(cat); echo "$input" >> stop.jsonl; case $input in *'"stop_hook_active":true'*) exit 0;; esac; echo 'run the tests' >&2; exit 2"#;
    let settings = json!({
        "UserPromptSubmit": [{"hooks": [{"type": "command", "command": prompt}]}],
        "Stop": [{"hooks": [{"type": "command", "command": stop}]}],
        "StopFailure": [
            {"matcher": "invalid_request", "hooks": [{"type": "command", "command": "cat > failure.json"}]},
            {"matcher": "rate_limit", "hooks": [{"type": "command", "command": "touch wrong"}]},
        ],
    });
    let mut warnings = Vec::new();
    let hooks = hooks::Hooks::read(&settings, "settings.json", &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    agent.set_hooks(Arc::new(hooks));
    let mut ui = Recorder::default();
    let cancel = AtomicBool::new(false);
    let long = format!("check {}", "é".repeat(1100));
    agent.start_loop(
        &long,
        std::time::Duration::from_secs(300),
        std::time::Instant::now(),
    );
    agent.turn("hello", &mut ui, &cancel).unwrap();
    agent.turn("my secret", &mut ui, &cancel).unwrap();
    assert!(agent.turn("again", &mut ui, &cancel).is_err());
    let bodies = server.join().unwrap();
    let sent = |at: usize| bodies[at]["input"].to_string();
    assert!(
        sent(0).contains("<system-reminder>\\nUserPromptSubmit hook success: branch: main"),
        "{}",
        sent(0)
    );
    assert!(sent(1).contains("Stop hook error: ["), "{}", sent(1));
    assert!(sent(1).contains("]: run the tests"), "{}", sent(1));
    assert!(!sent(3).contains("secret"), "{}", sent(3));
    let stops = std::fs::read_to_string(root.join("stop.jsonl")).unwrap();
    let stops: Vec<Value> = (stops.lines())
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(stops.len(), 2);
    assert_eq!(stops[0]["hook_event_name"], "Stop");
    assert_eq!(stops[0]["stop_hook_active"], false);
    assert_eq!(stops[0]["last_assistant_message"], "first");
    assert_eq!(stops[0]["background_tasks"], json!([]));
    assert_eq!(stops[1]["stop_hook_active"], true);
    assert_eq!(stops[1]["last_assistant_message"], "second");
    let capped = format!("check {}… [+106 chars]", "é".repeat(994));
    assert_eq!(
        stops[0]["session_crons"],
        json!([{"id": "loop", "schedule": "*/5 * * * *", "recurring": true, "prompt": capped}])
    );
    let shown = |text: &str| ui.shown.contains(&format!("notice {text}"));
    assert!(shown("Stop hook feedback: run the tests"), "{:?}", ui.shown);
    assert!(
        shown(
            "A UserPromptSubmit hook blocked the prompt, which was not sent: no secrets\n\
             Original prompt: my secret"
        ),
        "{:?}",
        ui.shown
    );
    let failure: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("failure.json")).unwrap()).unwrap();
    assert_eq!(failure["hook_event_name"], "StopFailure");
    assert_eq!(failure["error"], "invalid_request");
    assert!(!root.join("wrong").exists());
}

#[test]
fn interrupt_hooks_run_when_the_user_stops_the_turn() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    let (endpoint, server) = serve(vec![tool_call(
        "call_1",
        "bash",
        json!({"command": "touch started; sleep 30"}),
    )]);
    let (mut agent, _scratch) = agent(endpoint, "interrupt-hooks");
    let root = agent.root().to_owned();
    let settings = json!({
        "Interrupt": [
            {"matcher": "user", "hooks": [{"type": "command", "command": "cat > interrupt.tmp; mv interrupt.tmp interrupt.json"}]},
            {"matcher": "system", "hooks": [{"type": "command", "command": "touch wrong"}]},
        ],
    });
    let mut warnings = Vec::new();
    let hooks = hooks::Hooks::read(&settings, "settings.json", &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    agent.set_hooks(Arc::new(hooks));
    let mut ui = Recorder::default();
    let cancel = stop_once_written(root.join("started"));
    let stopped = agent.turn("go", &mut ui, &cancel);
    assert!(matches!(stopped, Err(AgentError::Cancelled)), "{stopped:?}");
    server.join().unwrap();
    let written = root.join("interrupt.json");
    let start = std::time::Instant::now();
    while !written.exists() && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(10));
    }
    let input: Value = serde_json::from_str(&std::fs::read_to_string(written).unwrap()).unwrap();
    assert_eq!(input["hook_event_name"], "Interrupt");
    assert_eq!(
        (&input["source"], &input["reason"]),
        (&json!("user"), &json!("stop"))
    );
    assert_eq!(input["session_id"], json!(agent.session_id()));
    assert!(!root.join("wrong").exists());
}

#[test]
fn notification_hooks_run_by_their_type_with_the_message() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    let (endpoint, _server) = serve(Vec::new());
    let (mut agent, _scratch) = agent(endpoint, "notification-hooks");
    assert!(agent.notifier().is_none(), "no Notification hooks");
    let root = agent.root().to_owned();
    let settings = json!({
        "Notification": [
            {"matcher": "idle_prompt", "hooks": [{"type": "command", "command": "cat > idle.tmp; mv idle.tmp idle.json"}]},
            {"matcher": "permission_prompt", "hooks": [{"type": "command", "command": "touch wrong"}]},
        ],
    });
    let mut warnings = Vec::new();
    let hooks = hooks::Hooks::read(&settings, "settings.json", &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    agent.set_hooks(Arc::new(hooks));
    let notifier = agent.notifier().expect("Notification hooks");
    notifier.notify("idle_prompt", "Scramjet is waiting for your input");
    let written = root.join("idle.json");
    let start = std::time::Instant::now();
    while !written.exists() && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(10));
    }
    let input: Value = serde_json::from_str(&std::fs::read_to_string(written).unwrap()).unwrap();
    assert_eq!(input["hook_event_name"], "Notification");
    assert_eq!(input["notification_type"], "idle_prompt");
    assert_eq!(input["message"], "Scramjet is waiting for your input");
    assert_eq!(input["session_id"], json!(agent.session_id()));
    assert!(!root.join("wrong").exists());
}

#[test]
fn session_start_and_end_hooks_run_as_sessions_start_clear_and_end() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    let reply = || stream(&fixture::text_events("done", fixture::known_usage()));
    let (endpoint, server) = serve(vec![reply(), reply()]);
    let (mut agent, _scratch) = agent(endpoint, "session-hooks");
    let root = agent.root().to_owned();
    let cleared = r#"echo '{"hookSpecificOutput": {"hookEventName": "SessionStart", "additionalContext": "cleared"}}'"#;
    let settings = json!({
        "SessionStart": [
            {"matcher": "startup", "hooks": [{"type": "command", "command": "echo from the start"}]},
            {"matcher": "clear", "hooks": [{"type": "command", "command": cleared}]},
            {"hooks": [{"type": "command", "command": "cat >> starts.jsonl; echo >> starts.jsonl"}]},
        ],
        "SessionEnd": [{"hooks": [{"type": "command", "command": "cat >> ends.jsonl; echo >> ends.jsonl"}]}],
    });
    let mut warnings = Vec::new();
    let hooks = hooks::Hooks::read(&settings, "settings.json", &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    agent.set_hooks(Arc::new(hooks));
    let mut ui = Recorder::default();
    let cancel = AtomicBool::new(false);
    agent.turn("hello", &mut ui, &cancel).unwrap();
    let first = agent.session_path().to_owned();
    agent.new_session().unwrap();
    // A session never prompted neither starts nor ends for hooks.
    agent.new_session().unwrap();
    agent.turn("again", &mut ui, &cancel).unwrap();
    let last = agent.session_path().to_owned();
    drop(agent);
    let bodies = server.join().unwrap();
    let sent = |at: usize| bodies[at]["input"].to_string();
    let started = "SessionStart:startup hook success: from the start";
    assert!(sent(0).find(started) < sent(0).find("hello"), "{}", sent(0));
    assert!(sent(0).find(started).is_some(), "{}", sent(0));
    let context = "SessionStart:clear hook additional context: cleared";
    assert!(sent(1).contains(context), "{}", sent(1));
    assert!(!sent(1).contains(started), "{}", sent(1));
    let lines = |name: &str| -> Vec<Value> {
        (std::fs::read_to_string(root.join(name)).unwrap().lines())
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    };
    let starts = lines("starts.jsonl");
    assert_eq!(starts.len(), 2);
    assert_eq!(starts[0]["hook_event_name"], "SessionStart");
    assert_eq!(starts[0]["source"], "startup");
    assert!(starts[0]["model"].is_string(), "{}", starts[0]);
    assert_eq!(starts[1]["source"], "clear");
    let ends = lines("ends.jsonl");
    assert_eq!(ends.len(), 2);
    assert_eq!(ends[0]["hook_event_name"], "SessionEnd");
    assert_eq!(ends[0]["reason"], "clear");
    assert_eq!(ends[0]["transcript_path"], first.to_string_lossy().as_ref());
    assert_eq!(ends[1]["reason"], "other");
    assert_eq!(ends[1]["transcript_path"], last.to_string_lossy().as_ref());
}

#[test]
fn a_stop_hook_that_always_blocks_lets_the_turn_end_after_eight_times() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    let reply = || stream(&fixture::text_events("done", fixture::known_usage()));
    let (endpoint, server) = serve((0..=hooks::STOP_BLOCKS).map(|_| reply()).collect());
    let (mut agent, _scratch) = agent(endpoint, "stop-cap");
    let stop = r#"echo '{"decision": "block", "reason": "more"}'"#;
    let settings = json!({"Stop": [{"hooks": [{"type": "command", "command": stop}]}]});
    let hooks = hooks::Hooks::read(&settings, "settings.json", &mut Vec::new());
    agent.set_hooks(Arc::new(hooks));
    let mut ui = Recorder::default();
    agent.turn("go", &mut ui, &AtomicBool::new(false)).unwrap();
    assert_eq!(server.join().unwrap().len(), hooks::STOP_BLOCKS + 1);
    assert!(
        (ui.shown.iter())
            .any(|shown| shown.starts_with("notice A Stop hook kept the turn going 8")),
        "{:?}",
        ui.shown
    );
}

#[test]
#[cfg_attr(windows, ignore = "needs the sandbox, which Windows lacks")]
fn a_subagents_calls_run_the_agents_hooks_named_as_its() {
    let reply = |text: &str| stream(&fixture::text_events(text, fixture::known_usage()));
    let (endpoint, server) = serve(vec![
        tool_call(
            "call_1",
            subagent::NAME,
            json!({"agent":"looker","task":"Look"}),
        ),
        tool_calls(&[
            ("bash", json!({"command": "echo secret"})),
            ("bash", json!({"command": "echo open"})),
        ]),
        reply("looked"),
        reply("done"),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "subagent-hooks");
    let root = agent.root().to_owned();
    let agents = root.join("agents");
    std::fs::create_dir_all(&agents).unwrap();
    let file = "---\nname: looker\ndescription: Looks\ntools: bash\n---\n";
    std::fs::write(agents.join("looker.md"), file).unwrap();
    agent.agents_directories = vec![agents];
    let log = "input=$(cat); echo \"$input\" >> \"$CLAUDE_PROJECT_DIR/pre.jsonl\"; case $input in *secret*) echo 'not that' >&2; exit 2;; esac";
    let settings = json!({
        "PreToolUse": [{"matcher": "Bash|Task", "hooks": [{"type": "command", "command": log}]}],
        "PostToolUse": [{"matcher": "Bash", "hooks": [{"type": "command",
            "command": "cat > /dev/null; echo '{\"hookSpecificOutput\": {\"additionalContext\": \"noted\"}}'"}]}],
    });
    let hooks = hooks::Hooks::read(&settings, "settings.json", &mut Vec::new());
    agent.set_hooks(Arc::new(hooks));
    let mut ui = Recorder::default();
    agent
        .turn("look", &mut ui, &AtomicBool::new(false))
        .unwrap();
    let bodies = server.join().unwrap();
    let results = outputs(&bodies[2]);
    assert_eq!(
        results[0].1,
        format!("PreToolUse:Bash hook error: [{log}]: not that")
    );
    assert_eq!(
        results[1].1,
        "open\n\nPostToolUse:Bash hook additional context: noted"
    );
    let logged: Vec<Value> = (std::fs::read_to_string(root.join("pre.jsonl"))
        .unwrap()
        .lines())
    .map(|line| serde_json::from_str(line).unwrap())
    .collect();
    assert_eq!(logged.len(), 3, "{logged:?}");
    assert_eq!(logged[0]["tool_name"], "Agent");
    assert!(logged[0].get("agent_type").is_none());
    for child in &logged[1..] {
        assert_eq!(child["agent_type"], "looker");
        assert!(child["agent_id"].is_string(), "{child}");
        assert_eq!(child["session_id"], logged[0]["session_id"]);
    }
}

#[test]
#[cfg_attr(windows, ignore = "needs the sandbox, which Windows lacks")]
fn subagent_start_and_stop_hooks_tell_the_subagent_and_keep_it_going() {
    let reply = |text: &str| stream(&fixture::text_events(text, fixture::known_usage()));
    let (endpoint, server) = serve(vec![
        tool_call(
            "call_1",
            subagent::NAME,
            json!({"agent":"looker","task":"Look"}),
        ),
        reply("first"),
        reply("second"),
        reply("done"),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "subagent-start-stop");
    let root = agent.root().to_owned();
    let agents = root.join("agents");
    std::fs::create_dir_all(&agents).unwrap();
    let file = "---\nname: looker\ndescription: Looks\ntools: bash\n---\n";
    std::fs::write(agents.join("looker.md"), file).unwrap();
    agent.agents_directories = vec![agents];
    let start = r#"cat > "$CLAUDE_PROJECT_DIR/start.json"; echo '{"hookSpecificOutput": {"hookEventName": "SubagentStart", "additionalContext": "mind <system-reminder> the tests"}}'"#;
    let stop = r#"input=$(cat); echo "$input" >> "$CLAUDE_PROJECT_DIR/stop.jsonl"; case $input in *'"stop_hook_active":true'*) exit 0;; esac; echo 'check again' >&2; exit 2"#;
    let settings = json!({
        "SubagentStart": [
            {"matcher": "looker", "hooks": [{"type": "command", "command": start}]},
            {"matcher": "^look", "hooks": [{"type": "command", "command": "echo nope >&2; exit 2"}]},
            {"matcher": "other", "hooks": [{"type": "command", "command": "touch \"$CLAUDE_PROJECT_DIR/wrong\""}]},
        ],
        "SubagentStop": [{"matcher": "looker", "hooks": [{"type": "command", "command": stop}]}],
    });
    let mut warnings = Vec::new();
    let hooks = hooks::Hooks::read(&settings, "settings.json", &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    agent.set_hooks(Arc::new(hooks));
    let mut ui = Recorder::default();
    let minutes = std::time::Duration::from_secs(90);
    agent.start_loop("check the deploy", minutes, std::time::Instant::now());
    agent
        .turn("look", &mut ui, &AtomicBool::new(false))
        .unwrap();
    let bodies = server.join().unwrap();
    assert_eq!(bodies.len(), 4);
    let first = &bodies[1]["input"];
    assert_eq!(
        first[0]["content"],
        "<system-reminder>\nSubagentStart:looker hook additional context: mind \
         &lt;system-reminder> the tests\n</system-reminder>"
    );
    assert_eq!(first[1]["content"], "Task: Look");
    let second = bodies[2]["input"].to_string();
    assert!(second.contains("SubagentStop hook error: ["), "{second}");
    assert!(second.contains("]: check again"), "{second}");
    assert!(!bodies[3]["input"].to_string().contains("check again"));
    let started: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("start.json")).unwrap()).unwrap();
    assert_eq!(started["hook_event_name"], "SubagentStart");
    assert_eq!(started["agent_type"], "looker");
    assert!(started["agent_id"].is_string(), "{started}");
    let stops: Vec<Value> = (std::fs::read_to_string(root.join("stop.jsonl"))
        .unwrap()
        .lines())
    .map(|line| serde_json::from_str(line).unwrap())
    .collect();
    assert_eq!(stops.len(), 2);
    assert_eq!(stops[0]["hook_event_name"], "SubagentStop");
    assert_eq!(stops[0]["agent_id"], started["agent_id"]);
    assert_eq!(stops[0]["background_tasks"], json!([]));
    let cron = json!({"id": "loop", "schedule": "*/2 * * * *", "recurring": true,
        "prompt": "check the deploy"});
    assert_eq!(stops[0]["session_crons"], json!([cron]));
    assert_eq!(stops[0]["stop_hook_active"], false);
    assert_eq!(stops[0]["last_assistant_message"], "first");
    assert_eq!(stops[1]["stop_hook_active"], true);
    assert_eq!(stops[1]["last_assistant_message"], "second");
    assert!(!root.join("wrong").exists());
    let shown = |text: &str| ui.shown.contains(&format!("notice {text}"));
    assert!(
        shown("looker: SubagentStop hook feedback: check again"),
        "{:?}",
        ui.shown
    );
    assert!(
        shown("SubagentStart:looker hook failed: [echo nope >&2; exit 2]: nope"),
        "{:?}",
        ui.shown
    );
}

#[test]
fn a_tools_hook_saying_continue_false_ends_the_turn_after_the_call() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    let (endpoint, server) = serve(vec![
        // Not offered, so the calls run one after another and the second is left.
        tool_calls(&[
            ("bash", json!({"command": "touch made"})),
            ("nope", json!({})),
        ]),
        stream(&fixture::text_events("done", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "hook-continue");
    let root = agent.root().to_owned();
    let stop = r#"cat > /dev/null; echo '{"continue": false, "stopReason": "Build failed"}'"#;
    let settings = json!({
        "PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": stop}]}],
        "Stop": [{"hooks": [{"type": "command", "command": "touch stop-ran"}]}],
    });
    let hooks = hooks::Hooks::read(&settings, "settings.json", &mut Vec::new());
    agent.set_hooks(Arc::new(hooks));
    let mut ui = Recorder::default();
    let cancel = AtomicBool::new(false);
    agent.turn("go", &mut ui, &cancel).unwrap();
    assert!(root.join("made").exists());
    assert!(!root.join("stop-ran").exists());
    let stopped = "A PreToolUse:Bash hook stopped the turn: Build failed";
    assert!(
        ui.shown.contains(&format!("notice {stopped}")),
        "{:?}",
        ui.shown
    );
    agent.turn("again", &mut ui, &cancel).unwrap();
    let bodies = server.join().unwrap();
    assert_eq!(bodies.len(), 2);
    let results = outputs(&bodies[1]);
    assert!(results[0].1.ends_with(stopped), "{}", results[0].1);
    assert_eq!(results[1].1, NOT_RUN);
}

#[test]
#[cfg_attr(windows, ignore = "needs the sandbox, which Windows lacks")]
fn a_subagents_tool_hook_saying_continue_false_ends_only_the_subagent() {
    let reply = |text: &str| stream(&fixture::text_events(text, fixture::known_usage()));
    let (endpoint, server) = serve(vec![
        tool_call(
            "call_1",
            subagent::NAME,
            json!({"agent":"looker","task":"Look"}),
        ),
        tool_call("call_2", "bash", json!({"command": "echo looked"})),
        reply("done"),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "subagent-continue");
    let agents = agent.root().join("agents");
    std::fs::create_dir_all(&agents).unwrap();
    let file = "---\nname: looker\ndescription: Looks\ntools: bash\n---\n";
    std::fs::write(agents.join("looker.md"), file).unwrap();
    agent.agents_directories = vec![agents];
    let stop = r#"cat > /dev/null; echo '{"continue": false}'"#;
    let settings = json!({
        "PostToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": stop}]}],
    });
    let hooks = hooks::Hooks::read(&settings, "settings.json", &mut Vec::new());
    agent.set_hooks(Arc::new(hooks));
    let mut ui = Recorder::default();
    agent
        .turn("look", &mut ui, &AtomicBool::new(false))
        .unwrap();
    let bodies = server.join().unwrap();
    assert_eq!(bodies.len(), 3);
    let child = bodies[2]["input"].to_string();
    assert!(!child.contains("hook stopped the turn"), "{child}");
    assert_eq!(
        agent
            .conversation()
            .last()
            .map(crate::agent::message_text)
            .as_deref(),
        Some("done")
    );
    let shown = "notice A PostToolUse:Bash hook stopped the turn.";
    assert!(
        ui.shown.iter().any(|text| text.contains(shown)),
        "{:?}",
        ui.shown
    );
}

#[test]
fn an_installed_sets_hooks_run_with_its_directory_and_a_projects_own_once_approved() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    let call = || tool_call("call_1", "bash", json!({"command": "echo hi"}));
    let done = || stream(&fixture::text_events("done", fixture::known_usage()));
    let (endpoint, server) = serve(vec![call(), done(), call(), done()]);
    let root = std::env::temp_dir().join(format!("scramjet-set-hooks-{}", std::process::id()));
    let _scratch = ScratchDir::new(root.clone());
    let write = |path: &str, text: &str| {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let hooks = |command: &str| {
        json!({"hooks": {"PostToolUse": [{"matcher": "Bash", "hooks": [
            {"type": "command", "command": command}]}]}})
        .to_string()
    };
    write("lint/commands/x.md", "x");
    write(
        "lint/hooks/hooks.json",
        &hooks(r#"echo "$CLAUDE_PLUGIN_ROOT" >> "$CLAUDE_PROJECT_DIR/ran""#),
    );
    write("broken/commands/y.md", "y");
    write("broken/hooks/hooks.json", "[]");
    write(".scramjet/own/commands/z.md", "z");
    write(
        ".scramjet/own/hooks/hooks.json",
        &hooks(r#"echo "own $CLAUDE_PLUGIN_ROOT" >> "$CLAUDE_PROJECT_DIR/ran""#),
    );
    write(
        ".scramjet/hooks.json",
        &hooks(r#"echo project >> "$CLAUDE_PROJECT_DIR/ran""#),
    );
    let path = root.join("session.jsonl");
    std::fs::write(&path, "{\"type\":\"session\",\"version\":1}\n").unwrap();
    let mut config = config(endpoint, &root);
    config.command_sets = vec![root.join("lint"), root.join("broken")];
    let mut agent = Agent::start(config, crate::agent::SessionChoice::Open(path)).unwrap();
    agent.approvals = Some(root.join("state/approved-agents.json"));
    agent.load();
    let problems = |agent: &Agent| -> Vec<String> {
        (agent.installed().problems.into_iter())
            .filter(|problem| problem.text.starts_with("hooks: "))
            .map(|problem| problem.text)
            .collect()
    };
    let (broken, project, own) = (
        root.join("broken").join("hooks").join("hooks.json"),
        root.join(".scramjet").join("hooks.json"),
        root.join(".scramjet")
            .join("own")
            .join("hooks")
            .join("hooks.json"),
    );
    let unapproved = |file: &std::path::Path, why: &str| {
        format!(
            "hooks: {}: {why}, so they do not run; /hooks approves them",
            file.display()
        )
    };
    let not = "this project's hooks are not approved";
    assert_eq!(
        problems(&agent),
        [
            format!(
                "hooks: {}: must be an object with \"hooks\"; ignored",
                broken.display()
            ),
            unapproved(&project, not),
            unapproved(&own, not),
        ]
    );
    let approvals = |agent: &Agent| -> Vec<_> {
        (agent.listed_hooks(&hooks::Hooks::default()).into_iter())
            .map(|hook| hook.approval)
            .collect()
    };
    let not = Some(crate::agent::ProjectApproval::NotApproved);
    assert_eq!(approvals(&agent), [None, not, not]);
    let turn = |agent: &mut Agent| {
        agent
            .turn("go", &mut Recorder::default(), &AtomicBool::new(false))
            .unwrap();
    };
    turn(&mut agent);
    // Matching hooks run together, so their lines come in any order.
    let ran = || {
        let mut lines: Vec<String> = (std::fs::read_to_string(root.join("ran")).unwrap().lines())
            .map(str::to_owned)
            .collect();
        lines.sort();
        lines.join("\n") + "\n"
    };
    let lint = format!("{}\n", root.join("lint").display());
    assert_eq!(ran(), lint);
    assert_eq!(agent.approve_project_hooks().unwrap(), 2);
    assert_eq!(problems(&agent).len(), 1);
    turn(&mut agent);
    server.join().unwrap();
    let own_root = root.join(".scramjet").join("own");
    let after = format!("{lint}{lint}own {}\nproject\n", own_root.display());
    assert_eq!(ran(), after);
    // Approved in later sessions until a file changes; forgetting stops them.
    agent.load();
    let yes = Some(crate::agent::ProjectApproval::Approved);
    assert_eq!(approvals(&agent), [None, yes, yes]);
    write(".scramjet/hooks.json", &hooks("echo changed"));
    agent.load();
    let changed = Some(crate::agent::ProjectApproval::Changed);
    assert_eq!(approvals(&agent), [None, changed, yes]);
    assert_eq!(
        problems(&agent)[1..],
        [unapproved(
            &project,
            "changed since you approved this project's hooks"
        )]
    );
    assert_eq!(agent.forget_project_hooks().unwrap(), 2);
    agent.load();
    assert_eq!(approvals(&agent), [None, not, not]);
}

#[test]
fn claude_codes_settings_hooks_are_read_once_turned_on_the_projects_once_approved() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    let call = || tool_call("call_1", "bash", json!({"command": "echo hi"}));
    let done = || stream(&fixture::text_events("done", fixture::known_usage()));
    let (endpoint, server) = serve(vec![call(), done()]);
    let root = std::env::temp_dir().join(format!("scramjet-claude-hooks-{}", std::process::id()));
    let _scratch = ScratchDir::new(root.clone());
    let write = |path: &str, value: serde_json::Value| {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, value.to_string()).unwrap();
    };
    let hooks = |command: &str| {
        json!({"PostToolUse": [{"matcher": "Bash", "hooks": [
            {"type": "command", "command": command}]}]})
    };
    let ran = r#"echo claude >> "$CLAUDE_PROJECT_DIR/ran""#;
    write(
        ".claude/settings.json",
        json!({"permissions": {"allow": []}, "hooks": hooks(ran)}),
    );
    write(
        ".claude/settings.local.json",
        json!({"disableAllHooks": true, "hooks": hooks("echo off")}),
    );
    write("home/settings.json", json!({"hooks": hooks("echo user")}));
    let (user, problems) = hooks::of_claude_user(Some(&root.join("home")));
    assert_eq!((user.listed().len(), problems.len()), (1, 0));
    assert!(hooks::of_claude_user(Some(&root.join("none"))).0.is_empty());

    let path = root.join("session.jsonl");
    std::fs::write(&path, "{\"type\":\"session\",\"version\":1}\n").unwrap();
    let mut config = config(endpoint, &root);
    config.claude_code.hooks = false;
    let mut agent = Agent::start(config, crate::agent::SessionChoice::Open(path)).unwrap();
    agent.approvals = Some(root.join("state/approved-agents.json"));
    agent.load();
    let approvals = |agent: &Agent| -> Vec<_> {
        (agent.listed_hooks(&hooks::Hooks::default()).into_iter())
            .map(|hook| (hook.approval, hook.file))
            .collect()
    };
    assert_eq!(approvals(&agent), []);
    agent.config.claude_code.hooks = true;
    agent.load();
    let settings = Some(root.join(".claude/settings.json"));
    let not = Some(crate::agent::ProjectApproval::NotApproved);
    assert_eq!(approvals(&agent), [(not, settings.clone())]);
    assert_eq!(agent.approve_project_hooks().unwrap(), 1);
    agent
        .turn("go", &mut Recorder::default(), &AtomicBool::new(false))
        .unwrap();
    server.join().unwrap();
    assert_eq!(
        std::fs::read_to_string(root.join("ran")).unwrap(),
        "claude\n"
    );
    // What else Claude Code writes there keeps the approval; a changed hook does not.
    write(
        ".claude/settings.json",
        json!({"permissions": {"allow": ["Bash(ls)"]}, "hooks": hooks(ran)}),
    );
    agent.load();
    let yes = Some(crate::agent::ProjectApproval::Approved);
    assert_eq!(approvals(&agent), [(yes, settings.clone())]);
    write(
        ".claude/settings.json",
        json!({"hooks": hooks("echo changed")}),
    );
    agent.load();
    let changed = Some(crate::agent::ProjectApproval::Changed);
    assert_eq!(approvals(&agent), [(changed, settings)]);
}
