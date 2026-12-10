use super::*;
use crate::agent_cli::text::plain;
use scramjet::agent::AutoCompaction;

#[test]
fn the_status_line_says_what_runs_and_what_escape_does() {
    let said = |event: Event, escape| Activity::after(&event).unwrap().line(escape);
    assert_eq!(
        said(Event::Waiting(Purpose::Reply), true),
        "Waiting for reply (Esc to interrupt)"
    );
    assert_eq!(
        said(Event::Waiting(Purpose::Reply), false),
        "Waiting for reply"
    );
    // What arrives says what the model does.
    let progress = |update| said(Event::Progress(update), true);
    assert_eq!(
        [
            progress(StreamProgress::Reasoning("Let me see".into())),
            progress(StreamProgress::Text("Sure".into())),
            progress(StreamProgress::Call("bash".into())),
        ],
        [
            "Thinking (Esc to interrupt)",
            "Responding (Esc to interrupt)",
            "Preparing bash (Esc to interrupt)",
        ]
    );
    let compaction = |reason| Event::Waiting(Purpose::Compaction(reason));
    assert_eq!(
        [
            said(compaction(None), true),
            said(compaction(Some(AutoCompaction::Threshold)), true),
            said(compaction(Some(AutoCompaction::Overflow)), true),
            said(Event::Waiting(Purpose::BranchSummary), true),
        ],
        [
            "Compacting context (Esc to cancel)",
            "Auto-compacting (Esc to cancel)",
            "Context overflow, compacting (Esc to cancel)",
            "Summarizing branch (Esc to cancel)",
        ]
    );
    assert_eq!(
        said(Event::ToolRunning(Instant::now()), true),
        "Running (Esc to interrupt)"
    );
    let retry = Event::Retrying("busy".into(), 2, 3, Duration::from_secs(2));
    assert_eq!(said(retry, true), "Retrying (2/3) in 2s (Esc to cancel)");
    let cooling = Event::Cooling(Duration::from_secs(5));
    assert_eq!(
        said(cooling, true),
        "Provider asked to wait, sending in 5s (Esc to cancel)"
    );
    assert_eq!(Activity::asking().line(true), "Waiting for you");
}

#[test]
fn the_prompts_rules_take_the_thinking_levels_color_and_a_commands() {
    use crate::agent_cli::editor::Editor;
    use std::sync::{Arc, atomic::AtomicBool};
    let editor = Editor::dialog(Arc::new(AtomicBool::new(false)));
    let prompt = editor.draft("Fix the test".into());
    let levels = [
        (None, style::PROMPT_OFF),
        (Some("none"), style::PROMPT_OFF),
        (Some("off"), style::PROMPT_OFF),
        (Some("minimal"), style::PROMPT_MINIMAL),
        (Some("low"), style::PROMPT_LOW),
        (Some("medium"), style::PROMPT_MEDIUM),
        (Some("high"), style::PROMPT_HIGH),
        (Some("xhigh"), style::PROMPT_XHIGH),
        (Some("max"), style::PROMPT_XHIGH),
        (Some("ultra"), style::PROMPT_OFF),
    ];
    for (effort, border) in levels {
        assert_eq!(prompt_border(effort, &prompt), border, "{effort:?}");
    }
    for text in ["!cargo test", "  !!git status"] {
        let command = editor.draft(text.into());
        assert_eq!(prompt_border(Some("high"), &command), style::PROMPT_COMMAND);
    }
    let mentioned = editor.draft("Why did !cargo test fail?".into());
    assert_eq!(prompt_border(Some("high"), &mentioned), style::PROMPT_HIGH);
}

#[test]
fn the_prompts_rules_say_how_many_of_its_rows_are_hidden_above_and_below() {
    use crate::agent_cli::editor::Editor;
    use std::sync::{Arc, atomic::AtomicBool};
    let editor = Editor::dialog(Arc::new(AtomicBool::new(false)));
    let lines: Vec<String> = (1..=10).map(|n| format!("line {n}")).collect();
    let draft = editor.draft(lines.join("\n"));
    let (rows, _, hidden, _) = prompt_rows(&draft, (40, 10), Layout::default(), false);
    assert_eq!(hidden, (7, 0));
    assert_eq!(plain(&selection::row(&rows[0]).shown).trim(), "line 8");
    let rule = |hidden, width| plain(&prompt_rule(style::PROMPT_OFF, width, hidden).shown);
    assert_eq!(
        rule(Some(('↑', 7)), 20),
        format!("─── ↑ 7 more {}", "─".repeat(6))
    );
    assert_eq!(rule(Some(('↓', 0)), 20), "─".repeat(19));
    assert_eq!(rule(None, 20), "─".repeat(19));
    assert_eq!(rule(Some(('↓', 1234)), 12), "─── ↓ 1234…");
}

#[test]
fn a_spinner_turns_before_what_the_agent_does_but_not_while_it_waits_for_you() {
    let working = plain(&Activity::new("Working").shown(true));
    let mut chars = working.chars();
    let spinner = |c: char| ('⠀'..='⣿').contains(&c);
    let room: String = chars.by_ref().take(2).collect();
    assert!(room.chars().all(|c| c == ' ' || spinner(c)), "{working}");
    // Orbit's dot also passes through the space after the word.
    let text: String = chars.map(|c| if spinner(c) { ' ' } else { c }).collect();
    assert_eq!(text, "Working (Esc to interrupt)");
    let retry = Event::Retrying("busy".into(), 1, 3, Duration::from_secs(2));
    let retrying = Activity::after(&retry).unwrap().shown(true);
    assert!(
        retrying.contains(style::SPINNER_RETRYING.get()),
        "{retrying:?}"
    );
    assert_eq!(plain(&Activity::asking().shown(true)), "Waiting for you");
}

#[test]
fn the_status_line_puts_the_note_after_the_activity_and_the_view_at_the_right() {
    let rows = |activity: Option<&str>, note, below, width| {
        let back = " · PgDn or Esc to go back";
        let rows = status_rows(activity.map(str::to_owned), note, below, back, width);
        rows.iter().map(|row| plain(row)).collect::<Vec<_>>()
    };
    // `left`, then `right` ending in the last column but the scrollbar's.
    let apart = |left: &str, right: &str, width: usize| {
        let padding = width - 1 - columns(left) - columns(right);
        format!("{left}{}{right}", " ".repeat(padding))
    };
    let working = "⠹ Working 2s (Esc to interrupt)";
    assert_eq!(rows(Some(working), None, 0, 60), [working]);
    assert_eq!(
        rows(Some(working), Some("Copied"), 0, 60),
        ["⠹ Working 2s (Esc to interrupt) · Copied"]
    );
    assert_eq!(rows(None, Some("Copied"), 0, 60), ["Copied"]);
    assert_eq!(rows(None, None, 0, 60), [""]);
    let all = "18 more lines below · PgDn or Esc to go back";
    assert_eq!(rows(None, None, 18, 60), [apart("", all, 60)]);
    assert_eq!(
        rows(Some("⠹ Working 2s"), None, 18, 80),
        [apart("⠹ Working 2s", all, 80)]
    );
    // Narrower, the activity and the note keep their room, and the view's place is cut short,
    // then left out.
    assert_eq!(
        rows(Some(working), Some("Copied"), 18, 60),
        [apart("⠹ Working 2s (Esc to interrupt) · Copied", "↓18", 60)]
    );
    assert_eq!(
        rows(Some(working), Some("Copied"), 18, 40),
        [apart(working, "↓18", 40).as_str(), "Copied"]
    );
    assert_eq!(rows(Some(working), None, 18, 34), [working]);
    assert_eq!(rows(Some(working), None, 0, 20), ["⠹ Working 2s (Esc …"]);
    // A note that does not fit after the activity goes under it, wrapped.
    let long = "A bash command is already running. Press Esc to cancel it first.";
    assert_eq!(
        rows(Some(working), Some(long), 18, 60),
        [
            apart(working, "↓18", 60).as_str(),
            "A bash command is already running. Press Esc to cancel it",
            "first."
        ]
    );
    assert_eq!(
        rows(None, Some(long), 0, 60),
        [
            "A bash command is already running. Press Esc to cancel it",
            "first."
        ]
    );
}
