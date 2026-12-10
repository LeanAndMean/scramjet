use super::*;
use crate::agent::Session;
use crate::agent::tests::*;
use crate::provider_fixture as fixture;
use serde_json::json;

#[test]
fn resumed_conversation_is_shown_as_its_turns_ran() {
    let call = |id: &str, name: &str, arguments: Value| json!({"type":"function_call","call_id":id,"name":name,"arguments":arguments.to_string()});
    let output = |id: &str, output: &str| json!({"type":"function_call_output","call_id":id,"output":output});
    let summary = |text: &str| json!({"type":"summary_text","text":text});
    let items = [
        compaction::summary_message("old work"),
        json!({"role":"user","content":"fix it"}),
        json!({"type":"reasoning","summary":[summary("look"), summary("then fix")],"encrypted_content":"x"}),
        json!({"type":"reasoning","summary":[],"encrypted_content":"y"}),
        json!({"type":"message","role":"assistant","content":[{"type":"output_text","text":"Reading."}]}),
        call("c1", "read", json!({"path":"a.rs"})),
        output("c1", "fn main() {}"),
        call("c2", "edit", json!({"path":"a.rs","edits":[]})),
        json!({"type":"function_call_output","call_id":"c2","output":"Edited","_scramjet_diff":"-1 a"}),
        call("c3", "write", json!({"path":"b.rs","content":"b\n"})),
        output("c3", "Wrote"),
        json!({"role":"user","content":"Ran `ls`\n```\na.rs\n```\n\nCommand exited with code 2",
            "_scramjet_typed":"!ls","_scramjet_failed":true}),
        json!({"type":"function_call","call_id":"c4","name":"bash","arguments":"not json"}),
        json!({"type":"function_call_output","call_id":"c4","output":"Error: invalid","_scramjet_failed":true}),
        call("c5", "write", json!({"path":"/","content":"c"})),
        json!({"type":"function_call_output","call_id":"c5","output":"Error: dir","_scramjet_failed":true}),
        // Claude calls two tools in one reply; they showed one after the other.
        call("c6", "bash", json!({"command":"one"})),
        call("c7", "bash", json!({"command":"two"})),
        output("c6", "1"),
        output("c7", "2"),
        call(
            "c9",
            "add_issue_comment",
            json!({"number":3,"body":"Me too."}),
        ),
        output("c9", "Cancelled."),
        call("c10", "add_issue_comment", json!({"number":0,"body":"No."})),
        json!({"type":"function_call_output","call_id":"c10","output":"Invalid","_scramjet_failed":true}),
        // Its turn cancelled, this call has no result here.
        call("c8", "read", json!({"path":"x"})),
        json!({"role":"user","content":"next"}),
    ];
    let mut recorder = Recorder::default();
    show_items(&items, None, &mut recorder);
    assert_eq!(
        recorder.shown,
        [
            "summary old work",
            "prompt fix it",
            "thinking look",
            "thinking \n\n",
            "thinking then fix",
            "thinking \n\n",
            "reply Reading.",
            "call read a.rs",
            "result read fn main() {} Read(\"a.rs\")",
            "call edit a.rs",
            "result edit Edited Diff(\"-1 a\")",
            "call write b.rs",
            "result write Wrote Written { path: \"b.rs\", content: \"b\\n\", created: false }",
            "!ls \"a.rs\" Exited(2)",
            "result bash Error: invalid failed",
            "call write /",
            "result write Error: dir failed",
            "call bash one",
            "result bash 1",
            "call bash two",
            "result bash 2",
            "call add_issue_comment #3",
            "result add_issue_comment Cancelled. Publication(\"## Target\\n\\n```\\n#3\\n```\\n\\n## \
Comment\\n\\n```\\nMe too.\\n```\")",
            "call add_issue_comment #0",
            "result add_issue_comment Invalid failed",
            "call read x",
            "prompt next",
        ]
    );
}

#[test]
fn reads_of_skills_and_context_files_are_compact_live_and_resumed() {
    let skill = "skills/notes/SKILL.md";
    let (endpoint, server) = serve(vec![
        tool_calls(&[
            ("read", json!({"path":"CLAUDE.md"})),
            ("read", json!({"path":skill,"limit":5})),
        ]),
        tool_call("call_2", "read", json!({"path":"AGENTS.md"})),
        stream(&fixture::text_events("done", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "compact-reads");
    std::fs::create_dir_all(agent.root().join("skills/notes")).unwrap();
    for file in ["CLAUDE.md", skill] {
        std::fs::write(agent.root().join(file), "Be brief.\n").unwrap();
    }
    let mut ui = Recorder::default();
    agent
        .turn("read them", &mut ui, &AtomicBool::new(false))
        .unwrap();
    server.join().unwrap();
    let calls = |shown: &[String]| -> Vec<String> {
        let calls = shown.iter().filter(|shown| shown.starts_with("call "));
        calls.cloned().collect()
    };
    let compact = [
        "call read CLAUDE.md Resource(\"CLAUDE.md\")",
        "call read skills/notes/SKILL.md:1-5 Skill(\"notes:1-5\")",
        "call read AGENTS.md Resource(\"AGENTS.md\")",
    ];
    assert_eq!(calls(&ui.shown), compact);
    let mut replay = Recorder::default();
    agent.show_conversation(&mut replay);
    assert_eq!(calls(&replay.shown), compact);
}

#[test]
fn a_report_without_text_shows_its_summary_as_the_answer_live_and_resumed() {
    let report = json!({"status":"completed","summary":"All three fixed."});
    let (endpoint, server) = serve(vec![
        tool_call("call_1", status::NAME, report.clone()),
        stream(&fixture::text_events("ok", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "unspoken-answer");
    let mut ui = Recorder::default();
    agent.turn("fix", &mut ui, &AtomicBool::new(false)).unwrap();
    server.join().unwrap();
    let shown = |shown: &[String]| -> Vec<String> {
        let shown = shown.iter().filter(|shown| !shown.starts_with("result "));
        shown
            .filter(|shown| *shown != "prompt fix")
            .cloned()
            .collect()
    };
    let answered = [
        "reply All three fixed.",
        "call handoff completed",
        "reply ok",
    ];
    assert_eq!(shown(&ui.shown), answered);
    let mut replay = Recorder::default();
    agent.show_conversation(&mut replay);
    assert_eq!(shown(&replay.shown), answered);

    // With text of its own, the response shows that alone.
    let items = [
        json!({"role":"user","content":"fix"}),
        json!({"type":"reasoning","summary":[],"signature":"s"}),
        json!({"type":"message","role":"assistant","content":[{"type":"output_text","text":"Fixed."}]}),
        json!({"type":"function_call","call_id":"c1","name":status::NAME,"arguments":report.to_string()}),
        json!({"type":"function_call_output","call_id":"c1","output":"Recorded."}),
    ];
    let mut replay = Recorder::default();
    show_items(&items, None, &mut replay);
    assert_eq!(
        shown(&replay.shown),
        ["reply Fixed.", "call handoff completed"]
    );
}

#[test]
fn a_users_command_is_shown_from_the_text_kept_for_it() {
    let shown = |ran: UserCommand| (ran.output, ran.ending);
    let included = |content, failed| shown(UserCommand::included("ls", content, failed));
    let ended = |words: &str| (String::new(), Ending::Failed(words.into()));
    assert_eq!(
        included("Ran `ls`\n(no output)", false),
        ("".into(), Ending::Done)
    );
    assert_eq!(
        included("Ran `ls`\n```\na\n\nb\n```", false),
        ("a\n\nb".into(), Ending::Done)
    );
    assert_eq!(
        included("Ran `ls`\n(no output)\n\n(command cancelled)", true),
        ("".into(), Ending::Cancelled)
    );
    // Killed by a signal, it has no words of its ending.
    assert_eq!(included("Ran `ls`\n(no output)", true), ended("terminated"));
    let excluded = |text, failed| shown(UserCommand::excluded("ls", text, failed));
    assert_eq!(excluded("(no output)", false), ("".into(), Ending::Done));
    assert_eq!(
        excluded("a\n\nb\n", false),
        ("a\n\nb\n".into(), Ending::Done)
    );
    assert_eq!(
        excluded("a\n\nb\n\nCommand exited with code 4", true),
        ("a\n\nb".into(), Ending::Exited(4))
    );
    assert_eq!(
        excluded("Command cancelled by the user after 2s", true),
        ("".into(), Ending::Cancelled)
    );
    assert_eq!(
        excluded("Command terminated (signal: 9 (SIGKILL))", true),
        ended("terminated")
    );
}

#[test]
fn results_keep_what_was_shown_for_a_resume_but_not_for_the_model() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    let call = |id: &str, name: &str, arguments: Value| {
        let events = fixture::call_events(&arguments.to_string(), fixture::known_usage());
        let text = serde_json::to_string(&events).unwrap();
        let text = text
            .replace("\"inert\"", &format!("\"{name}\""))
            .replace("call_1", id);
        stream(&serde_json::from_str::<Vec<Value>>(&text).unwrap())
    };
    let (endpoint, server) = serve(vec![
        call(
            "call_1",
            "edit",
            json!({"path":"a.txt","edits":[{"oldText":"one","newText":"two"}]}),
        ),
        call("call_2", "bash", json!({"command":"exit 2"})),
        stream(&fixture::text_events("done", fixture::known_usage())),
    ]);
    let (mut agent, _scratch) = agent(endpoint, "shown-results");
    std::fs::write(agent.root().join("a.txt"), "one\n").unwrap();
    let mut ui = Recorder::default();
    agent
        .turn("change it", &mut ui, &AtomicBool::new(false))
        .unwrap();
    let bodies = server.join().unwrap();
    assert!(
        !bodies[2].to_string().contains("\"_scramjet_"),
        "{}",
        bodies[2]
    );
    let (_, resumed, _) = Session::open(agent.session_path()).unwrap();
    assert_eq!(resumed, agent.conversation());
    let mut replay = Recorder::default();
    agent.show_conversation(&mut replay);
    let results: Vec<_> = replay
        .shown
        .iter()
        .filter(|shown| shown.starts_with("result "))
        .collect();
    let edited = format!(
        "result edit Applied 1 edit(s) to {} Diff(\"-1 one\\n+1 two\\n\")",
        agent.root().join("a.txt").display()
    );
    assert_eq!(
        results,
        [&edited, "result bash Command exited with code 2 failed"]
    );
}
