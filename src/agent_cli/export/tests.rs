use super::*;
use serde_json::json;

fn branch(entries: Vec<Value>) -> Branch {
    Branch {
        header: json!({"type":"session","version":1,"root":"/work/app","created":0}),
        entries,
        name: None,
    }
}

fn call_item(id: &str, name: &str, arguments: Value) -> Value {
    json!({"type":"function_call","call_id":id,"name":name,"arguments":arguments.to_string()})
}

fn output_item(id: &str, output: &str) -> Value {
    json!({"type":"function_call_output","call_id":id,"output":output})
}

#[test]
fn a_page_shows_the_branch_as_the_terminal_replays_it() {
    let reply = json!({"type":"message","role":"assistant","_scramjet_model":"gpt-6-luna",
        "_scramjet_usage":{"input":1200,"output":30,"cache_write":100,"cost":0.0123},
        "content":[{"type":"output_text","text":"Found **two** files:\n\n- `a.rs`\n- b.rs"}]});
    let bash_output = (1..=8).map(|n| format!("line {n}")).collect::<Vec<_>>();
    let page = page(
        &branch(vec![
            json!({"type":"model_change","model":"gpt-6-luna"}),
            json!({"role":"user","content":"list <files>"}),
            json!({"type":"reasoning","summary":[{"type":"summary_text","text":"Look first."}]}),
            call_item("c1", "bash", json!({"command":"ls"})),
            output_item("c1", &bash_output.join("\n")),
            call_item("c2", "edit", json!({"path":"a.rs","edits":[]})),
            json!({"type":"function_call_output","call_id":"c2","output":"Edited",
                "_scramjet_diff":"-1 old\n+1 new"}),
            reply,
            json!({"type":"compaction","summary":"Listed the files.","first_kept":0}),
            json!({"role":"user","content":"Ran `false`\n(no output)\n\nCommand exited with code 1",
                "_scramjet_typed":"!false","_scramjet_failed":true}),
            json!({"type":"turn_stopped"}),
        ]),
        "1700000000000-1",
        None,
    );
    let at = |text: &str| {
        page.find(text)
            .unwrap_or_else(|| panic!("{text:?} not in the page:\n{page}"))
    };
    assert!(
        at("<title>Session 1700000000000-1</title>") < at("<dt>Project</dt><dd>/work/app</dd>")
    );
    at("<dt>Models</dt><dd>gpt-6-luna</dd>");
    at("<dt>Messages</dt><dd>1 user, 3 assistant</dd><dt>Tool calls</dt><dd>2</dd>");
    at(
        "<dt>Tokens</dt><dd>1,200 input, 30 output, 100 cache write</dd><dt>Cost</dt><dd>$0.0123</dd>",
    );
    let order = [
        at("<div class=\"note\">Model: gpt-6-luna</div>"),
        at("<div class=\"text\">list &lt;files&gt;</div>"),
        at("<summary>Thinking</summary><div class=\"markdown\"><p>Look first.</p>"),
        at("<div class=\"call\"><b>bash</b> ls</div>"),
        at(
            "<summary><span class=\"lines\">line 1\nline 2\nline 3\nline 4\nline 5</span>\
<span class=\"hint\">… (3 more lines)</span></summary><div class=\"lines\">line 6\nline 7\nline 8</div>",
        ),
        at("<span class=\"removed\">-1 old</span>\n<span class=\"added\">+1 new</span>"),
        at("<p>Found <strong>two</strong> files:</p>"),
        at("<li><code>a.rs</code></li>"),
        at("<summary>[compaction] The earlier conversation is summarized</summary>"),
        at("<div class=\"call\">$ false</div><div class=\"failed\">(exit 1)</div>"),
        at("<div class=\"note\">(cancelled)</div>"),
    ];
    assert!(order.is_sorted(), "{order:?}\n{page}");
    // Every block that opened closed.
    assert_eq!(page.matches("<div").count(), page.matches("</div>").count());
}

#[test]
fn a_command_or_skill_shows_under_its_label_without_its_tags() {
    let skill = "<skill name=\"pdf\" location=\"/s/pdf/SKILL.md\">\nReferences are relative \
            to /s/pdf.\n\nFill forms.\n</skill>\n\nform.pdf";
    let command = "<scramjet-command name=\"rs:loop\">\n# Build\n\nOne step.\n</scramjet-command>";
    let page = page(
        &branch(vec![
            json!({"role":"user","content":skill,"_scramjet_typed":"/skill:pdf form.pdf"}),
            json!({"role":"user","content":command,"_scramjet_typed":"/rs:loop"}),
            json!({"role":"user","content":"a.txt:\nhello","_scramjet_typed":"@a.txt"}),
        ]),
        "1700000000000-1",
        None,
    );
    let at = |text: &str| {
        page.find(text)
            .unwrap_or_else(|| panic!("{text:?} not in the page:\n{page}"))
    };
    let order = [
        at("<div class=\"text\">/skill:pdf form.pdf</div>"),
        at("<summary>[skill] pdf, sent as 3 lines</summary>"),
        at("<p>Fill forms.</p>"),
        at("<summary>[command] rs:loop, sent as 3 lines</summary>"),
        at("<p>One step.</p>"),
        at("<summary>Sent as 2 lines</summary>"),
    ];
    assert!(order.is_sorted(), "{order:?}\n{page}");
    assert!(!page.contains("skill name=") && !page.contains("scramjet-command"));
}

#[test]
fn what_the_model_or_a_tool_wrote_is_shown_never_run_or_loaded() {
    let shown = markdown(
        "<script>alert(1)</script>\n\nSee [it](javascript:alert(1)), [docs](https://x.dev/a?b=1&c=2), \
[mail](mailto:a@b.c), [here](#top) and ![logo](https://x.dev/logo.png) <img src=x onerror=alert(1)>",
    );
    assert!(!shown.contains("<script"), "{shown}");
    assert!(!shown.contains("<img"), "{shown}");
    assert!(!shown.contains("javascript:"), "{shown}");
    assert!(
        shown.contains("&lt;script&gt;alert(1)&lt;/script&gt;"),
        "{shown}"
    );
    assert!(shown.contains("See it, "), "{shown}");
    assert!(
        shown.contains("<a href=\"https://x.dev/a?b=1&amp;c=2\">docs</a>"),
        "{shown}"
    );
    assert!(
        shown.contains("<a href=\"mailto:a@b.c\">mail</a>"),
        "{shown}"
    );
    assert!(shown.contains("<a href=\"#top\">here</a>"), "{shown}");
    assert!(
        shown.contains("<a href=\"https://x.dev/logo.png\">logo</a>"),
        "{shown}"
    );
    assert!(
        shown.contains("&lt;img src=x onerror=alert(1)&gt;"),
        "{shown}"
    );
    // An image within a link is its text.
    let nested = markdown("[![badge](https://x.dev/b.svg)](https://x.dev)");
    assert_eq!(nested.matches("<a ").count(), 1, "{nested}");
    let page = page(
        &branch(vec![
            json!({"role":"user","content":"</div><script>x()</script>"}),
            call_item("c1", "bash", json!({"command":"echo '<b>'"})),
            output_item("c1", "\x1b[31m<b>red</b>\x1b[0m\u{202e}txt"),
        ]),
        "id",
        Some(Setup {
            instructions: "Be <brief>.",
            tools: &json!([{"name":"read","description":"Read <files>"}]),
        }),
    );
    assert!(!page.contains("<script>"), "{page}");
    assert!(
        page.contains("&lt;/div&gt;&lt;script&gt;x()&lt;/script&gt;"),
        "{page}"
    );
    assert!(
        page.contains("<b>bash</b> echo &#39;&lt;b&gt;&#39;"),
        "{page}"
    );
    assert!(
        page.contains("&lt;b&gt;red&lt;/b&gt;\\u{202e}txt"),
        "{page}"
    );
    assert!(
        page.contains("<div class=\"text\">Be &lt;brief&gt;.</div>"),
        "{page}"
    );
    assert!(
        page.contains("<dt>read</dt><dd>Read &lt;files&gt;</dd>"),
        "{page}"
    );
    assert!(page.contains("default-src 'none'"), "{page}");
}

#[test]
fn the_images_of_prompts_and_results_are_shown_in_their_blocks() {
    let image = |url: &str| json!({"type":"input_image","detail":"auto","image_url":url});
    let png = "data:image/png;base64,iVBORw0K+/8=";
    let page = page(
        &branch(vec![
            json!({"role":"user","_scramjet_typed":"@shot.png what is it?","content":[
                {"type":"input_text","text":"<file name=\"shot.png\"></file>\nwhat is it?"},
                image(png)]}),
            call_item("c1", "read", json!({"path":"b.jpg"})),
            json!({"type":"function_call_output","call_id":"c1","output":[
                {"type":"input_text","text":"Read image file [image/jpeg]"},
                image("data:image/jpeg;base64,/9j/4A=="),
                image("data:image/svg+xml;base64,PHN2Zz4="),
                image("data:image/png;base64,AA\" onerror=\"x()"),
                image("https://x.dev/track.png")]}),
            json!({"role":"user","content":"thanks"}),
        ]),
        "id",
        None,
    );
    let at = |text: &str| {
        page.find(text)
            .unwrap_or_else(|| panic!("{text:?} not in the page:\n{page}"))
    };
    let order = [
        at(&format!(
            "<div class=\"prompt\"><div class=\"images\"><img src=\"{png}\" alt=\"\"></div>\
<div class=\"text\">@shot.png what is it?</div>"
        )),
        at("<b>read</b> b.jpg"),
        at("Read image file [image/jpeg]</div><div class=\"images\">\
<img src=\"data:image/jpeg;base64,/9j/4A==\" alt=\"\"></div></div>"),
        at("<div class=\"prompt\"><div class=\"text\">thanks</div>"),
    ];
    assert!(order.is_sorted(), "{order:?}\n{page}");
    assert_eq!(page.matches("<img ").count(), 2, "{page}");
    assert!(!page.contains("svg") && !page.contains("onerror"), "{page}");
    assert!(!page.contains("x.dev"), "{page}");
    assert!(page.contains("img-src data:;"), "{page}");
    assert_eq!(page.matches("<div").count(), page.matches("</div>").count());
}

#[test]
fn a_question_its_answer_and_children_show_in_their_calls_block() {
    let children = json!({"mode":"single","runs":[{"agent":"scout","source":"user",
        "model":"gpt-6-luna","effort":"low","task":"Find <it>","state":"done",
        "items":[{"call":{"name":"bash","summary":"rg it"}},{"text":"Found **it**."}],
        "usage":{"turns":2,"input_tokens":1500,"cached_input_tokens":0,"output_tokens":40},
        "warnings":[]}]});
    let page = page(
        &branch(vec![
            call_item(
                "q1",
                "get_scramjet_user_input",
                json!({"type":"confirm","message":"Go **on**?"}),
            ),
            output_item("q1", r#"{"confirmed":true}"#),
            call_item(
                "s1",
                "subagent",
                json!({"agent":"scout","task":"Find <it>"}),
            ),
            json!({"type":"function_call_output","call_id":"s1","output":"Found it.",
                "_scramjet_subagents":children}),
        ]),
        "id",
        None,
    );
    let at = |text: &str| {
        page.find(text)
            .unwrap_or_else(|| panic!("{text:?} not in the page:\n{page}"))
    };
    let order = [
        at("<b>get_scramjet_user_input</b>"),
        at("<div class=\"question markdown\"><p>Go <strong>on</strong>?</p>"),
        at("<div class=\"result\"><div class=\"text\">Answer: Yes</div>"),
        at("<b>subagent</b>"),
        at(
            "<summary>✓ <b>scout</b> (user) gpt-6-luna [Effort:low] · 2 turns · 1.5k in · 40 out</summary>",
        ),
        at("<div class=\"text\">Find &lt;it&gt;</div>"),
        at("<div class=\"lines\">→ $ rg it</div>"),
        at("<p>Found <strong>it</strong>.</p>"),
    ];
    assert!(order.is_sorted(), "{order:?}\n{page}");
    assert_eq!(page.matches("<div").count(), page.matches("</div>").count());
}
