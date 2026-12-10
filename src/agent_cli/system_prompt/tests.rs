use super::*;
use scramjet::agent::{Part, Section};
use serde_json::json;

#[test]
fn each_part_and_each_tool_shows_under_a_heading_naming_it() {
    let prompt = SystemPrompt {
        parts: vec![
            Part {
                section: Section::Opening,
                name: "Opening".into(),
                text: "You are a coding agent.\n".into(),
            },
            Part {
                section: Section::ContextFile,
                name: "/work/CLAUDE.md".into(),
                text: "\n\nRun the tests.\u{1b}[31m\n\n".into(),
            },
        ],
        tools: json!([{"type": "function", "name": "read", "parameters": {}}]),
        sent: true,
    };
    let shown = style::themed(&text(&prompt), false);
    assert_eq!(
        shown,
        "What the session's last request sent: its instructions, then its tools.

── Opening · 6 tokens ──
You are a coding agent.

── /work/CLAUDE.md · 6 tokens ──
Run the tests.\\u{1b}[31m

── Tool read · 16 tokens ──
{
  \"name\": \"read\",
  \"parameters\": {},
  \"type\": \"function\"
}
"
    );
    let unsent = SystemPrompt {
        parts: Vec::new(),
        tools: json!([]),
        sent: false,
    };
    let shown = text(&unsent);
    assert!(shown.starts_with("No request has been sent yet"), "{shown}");
    assert!(shown.ends_with("\nNo tools.\n"), "{shown}");
}
