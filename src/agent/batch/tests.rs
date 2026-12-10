use super::*;
use crate::agent::tests::{Recorder, Watching};
use serde_json::json;

#[test]
fn calls_that_change_files_follow_the_calls_before_them_and_lead_those_after() {
    let call = |name: &str, arguments: Value| {
        let arguments = arguments.to_string();
        json!({"type":"function_call","call_id":"c","name":name,"arguments":arguments})
    };
    let items = [
        call("read", json!({"path":"a"})),
        call("grep", json!({"pattern":"x"})),
        call("bash", json!({"command":"make"})),
        call("bash", json!({"command":"make test"})),
        call("read", json!({"path":"a"})),
        call("edit", json!({"path":"a","edits":[]})),
        call("write", json!({"path":"b","content":""})),
        call("write", json!({"path":"./a","content":""})),
        json!({"type":"function_call","call_id":"c","name":"read","arguments":"{"}),
        call("subagent", json!({"agent":"x","task":"y"})),
    ];
    let calls: Vec<_> = items.iter().map(|item| Call::parse(item).ok()).collect();
    let waits = waits(&calls, Path::new("/project"));
    let expected: [&[usize]; 10] = [
        &[],
        &[],
        // Commands wait for what came before, but not for each other.
        &[0, 1],
        &[0, 1],
        &[2, 3],
        &[0, 1, 2, 3, 4],
        // Writes and edits of other files run beside each other; of one file, in order.
        &[0, 1, 2, 3, 4],
        &[0, 1, 2, 3, 4, 5],
        &[2, 3, 5, 6, 7],
        &[2, 3, 5, 6, 7],
    ];
    assert_eq!(waits, expected.map(<[usize]>::to_vec));
}

#[test]
fn questions_wait_while_another_thread_shows_the_calls() {
    let call =
        |id: &str| json!({"type":"function_call","call_id":id,"name":"bash","arguments":"{}"});
    let run: Run = Arc::new(|_: &Call, ui: &mut dyn AgentUi, cancel: &AtomicBool| {
        ui.tool_output("before");
        let answer = ui.approve("go?", cancel);
        let text = format!("{answer:?}");
        ui.tool_output(&text);
        (
            Output {
                failed: false,
                ..Output::failure(text)
            },
            Usage::default(),
        )
    });
    for together in [true, false] {
        let mut batch = Batch::start(
            vec![call("a"), call("b")],
            Path::new("/"),
            run.clone(),
            together,
            false,
        );
        let (to, seen) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let stopper = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            stopping.store(true, Ordering::Relaxed);
        });
        batch.pump(&mut Watching(to.clone()), &stop);
        stopper.join().unwrap();
        let pumped: Vec<_> = seen.try_iter().collect();
        // Without `together`, the second call's display waits for the first's end.
        let shown = if together { 2 } else { 1 };
        assert_eq!(pumped, vec!["output before"; shown], "together: {together}");
        let Waited::Ended(ended) = batch.wait(&mut Watching(to), &AtomicBool::new(false)) else {
            panic!("paused");
        };
        let texts: Vec<_> = ended
            .iter()
            .map(|(output, ..)| output.text.as_str())
            .collect();
        assert_eq!(texts, ["Allow", "Allow"]);
        let waited: Vec<_> = seen.try_iter().collect();
        assert!(waited.contains(&"asked go?".to_owned()), "{waited:?}");
    }
}

#[test]
fn a_result_shown_after_the_calls_before_it_keeps_the_time_it_came() {
    let call = |id: &str, wait: u64| {
        let arguments = json!({"label": id, "wait": wait}).to_string();
        json!({"type":"function_call","call_id":id,"name":"bash","arguments":arguments})
    };
    let run: Run = Arc::new(|call: &Call, ui: &mut dyn AgentUi, _: &AtomicBool| {
        let wait = call.arguments["wait"].as_u64().unwrap();
        std::thread::sleep(Duration::from_millis(wait));
        ui.tool_result(
            call.arguments["label"].as_str().unwrap(),
            "done",
            None,
            false,
        );
        let output = Output {
            failed: false,
            ..Output::failure("done".into())
        };
        (output, Usage::default())
    });
    let calls = vec![call("slow", 600), call("quick", 50)];
    let mut batch = Batch::start(calls, Path::new("/"), run, false, false);
    let mut ui = Recorder::default();
    let Waited::Ended(_) = batch.wait(&mut ui, &AtomicBool::new(false)) else {
        panic!("paused");
    };
    let ended = &ui.ended;
    assert!(
        ended[0].0 == "slow" && ended[0].1 < Duration::from_millis(300),
        "{ended:?}"
    );
    assert!(
        ended[1].0 == "quick" && ended[1].1 >= Duration::from_millis(300),
        "{ended:?}"
    );
}
