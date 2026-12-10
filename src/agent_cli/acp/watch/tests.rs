use super::settled;
use serde_json::json;

#[test]
fn calls_show_once_every_call_of_their_reply_has_its_result() {
    let call = |id: &str| json!({"type": "function_call", "call_id": id});
    let output = |id: &str| json!({"type": "function_call_output", "call_id": id});
    let message = json!({"type": "message", "role": "user"});
    let items = [message.clone(), call("a"), call("b"), output("a")];
    assert_eq!(settled(&items), 1);
    let items = [
        message.clone(),
        call("a"),
        call("b"),
        output("a"),
        output("b"),
    ];
    assert_eq!(settled(&items), 5);
    let items = [message.clone(), call("a"), output("a"), call("b")];
    assert_eq!(settled(&items), 3);
    let stopped = json!({"type": "turn_stopped"});
    let items = [message.clone(), call("a"), stopped, message];
    assert_eq!(settled(&items), 4);
}
