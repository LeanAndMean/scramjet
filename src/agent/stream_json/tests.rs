use super::*;

#[test]
fn replies_and_results_print_as_claude_codes_messages() {
    let text = json!({"type":"message","role":"assistant","id":"m1",PRODUCER:"p/m",
        "content":[{"type":"output_text","text":"Hi."}]});
    let line = message(&text, "s").unwrap();
    assert_eq!(line["type"], "assistant");
    assert_eq!(line["session_id"], "s");
    assert_eq!(
        (&line["message"]["id"], &line["message"]["model"]),
        (&json!("m1"), &json!("p/m"))
    );
    assert_eq!(
        line["message"]["content"][0],
        json!({"type":"text","text":"Hi."})
    );
    let call = json!({"type":"function_call","call_id":"c1","name":"bash",
        "arguments":"{\"command\":\"ls\"}"});
    let line = message(&call, "s").unwrap();
    assert!(line["message"].get("id").is_none(), "{line}");
    let block = &line["message"]["content"][0];
    assert_eq!(
        *block,
        json!({"type":"tool_use","id":"c1","name":"bash","input":{"command":"ls"}})
    );
    let failed = json!({"type":"function_call_output","call_id":"c1","output":"no",FAILED:true});
    let line = message(&failed, "s").unwrap();
    assert_eq!(line["type"], "user");
    assert_eq!(
        line["message"]["content"][0],
        json!({"type":"tool_result","tool_use_id":"c1","content":"no","is_error":true})
    );
    let parts = json!({"type":"function_call_output","call_id":"c2",
        "output":[{"type":"input_text","text":"a"},{"type":"input_image","image_url":"data:"}]});
    let block = &message(&parts, "s").unwrap()["message"]["content"][0];
    assert_eq!(
        (&block["content"], &block["is_error"]),
        (&json!("a"), &json!(false))
    );
    let thought = json!({"type":"reasoning","summary":[{"type":"summary_text","text":"Hm."}]});
    let block = &message(&thought, "s").unwrap()["message"]["content"][0];
    assert_eq!(*block, json!({"type":"thinking","thinking":"Hm."}));
    // Prompts, probes and empty reasoning are not printed.
    for item in [
        json!({"role":"user","content":"hi"}),
        json!({"role":"user","content":"note",PROBE:true}),
        json!({"type":"reasoning","summary":[],"encrypted_content":"x"}),
    ] {
        assert_eq!(message(&item, "s"), None, "{item}");
    }
}
