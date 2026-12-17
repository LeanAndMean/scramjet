use super::*;
use crate::agent_cli::design::Outcome;
use crate::agent_cli::style::{self, Band};
use scramjet::agent::Answer;
use std::time::{Duration, Instant};

/// Rendered `width` columns wide, the tool results `whole` or cut.
fn look(width: usize, whole: bool) -> Look {
    Look {
        width,
        hide_thinking: false,
        whole,
        markdown_reads: MarkdownReads::Rendered,
        theme: 0,
        design: Design::Classic,
        banner: Banner::Plain,
    }
}

fn text(part: &Part) -> Vec<&str> {
    part.events
        .iter()
        .filter_map(|event| match event {
            Event::Progress(StreamProgress::Text(text)) | Event::ToolOutput(text) => {
                Some(text.as_str())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn streamed_text_and_running_output_are_kept_whole() {
    let mut transcript = Transcript::default();
    transcript.push(Event::Progress(StreamProgress::Text("Hel".into())));
    transcript.push(Event::Progress(StreamProgress::Text("lo".into())));
    transcript.push(Event::ToolRunning(Instant::now()));
    transcript.push(Event::ToolOutput("1".into()));
    transcript.push(Event::ToolOutput("1\n2".into()));
    assert_eq!(text(&transcript.parts[0]), ["Hello", "1\n2"]);
    transcript.split();
    transcript.split();
    assert_eq!(transcript.parts.len(), 2);
}

#[test]
fn a_streaming_reply_goes_on_in_its_place_above_what_is_said_meanwhile() {
    let hide = Arc::new(AtomicBool::new(false));
    let mut transcript = Transcript::default();
    transcript.push(Event::Waiting(Purpose::Reply));
    transcript.push(Event::Progress(StreamProgress::Text("First ".into())));
    transcript.push(Event::Text("Autopilot is on".into()));
    transcript.split();
    transcript.push(Event::Progress(StreamProgress::Text(
        "line.\n\nSecond.".into(),
    )));
    transcript.push(Event::Assistant("First line.\n\nSecond.".into()));
    transcript.render(look(40, false), &hide);
    let lines = transcript.window(0, 100).into_iter();
    let shown: Vec<_> = lines
        .map(|line| plain(&line.shown).trim().to_owned())
        .collect();
    assert_eq!(
        shown,
        ["● First line.", "", "Second.", "", "Autopilot is on", ""]
    );
    assert_eq!(text(&transcript.parts[0]), ["First line.\n\nSecond."]);
    // The next reply starts under it all.
    transcript.push(Event::Waiting(Purpose::Reply));
    transcript.push(Event::Progress(StreamProgress::Text("Next.".into())));
    assert_eq!(text(&transcript.parts[1]), ["Next."]);
}

#[test]
fn the_tail_stays_under_what_is_added_until_it_is_taken() {
    let hide = Arc::new(AtomicBool::new(false));
    let mut transcript = Transcript::default();
    let shown = |transcript: &mut Transcript| -> Vec<String> {
        transcript.render(look(40, false), &hide);
        let lines = transcript.window(0, 100).into_iter();
        lines
            .map(|line| plain(&line.shown).trim().to_owned())
            .collect()
    };
    transcript.push(Event::Text("Before".into()));
    transcript.tail(vec![1], None, vec![Event::Text("Ended".into())]);
    transcript.push(Event::Text("After".into()));
    let all = ["Before", "", "After", "", "Ended", ""];
    assert_eq!(shown(&mut transcript), all);
    let place = transcript.locate(4);
    assert_eq!(transcript.line(place), 4);
    assert_eq!(transcript.tailed(), (&[1][..], None));
    // Taken into the conversation, it shows where it was.
    transcript.tail(Vec::new(), None, Vec::new());
    transcript.push(Event::Text("Ended".into()));
    assert_eq!(shown(&mut transcript), all);
}

#[test]
fn running_calls_go_on_in_their_place_under_what_is_said_meanwhile() {
    let hide = Arc::new(AtomicBool::new(false));
    let mut transcript = Transcript::default();
    transcript.push(Event::Calls(vec![Vec::new()]));
    transcript.push_call(0, Event::ToolCall("bash".into(), "make".into(), None));
    transcript.push_call(0, Event::ToolOutput("building".into()));
    transcript.push(Event::Text("Autopilot is on".into()));
    transcript.split();
    transcript.push_call(0, Event::ToolOutput("building\nbuilt".into()));
    transcript.render(look(40, false), &hide);
    let lines = transcript.window(0, 100).into_iter();
    let shown: Vec<_> = lines
        .map(|line| plain(&line.shown).trim().to_owned())
        .collect();
    assert_eq!(
        shown,
        [
            "● bash(make)",
            "⎿  building",
            "built",
            "",
            "Autopilot is on",
            ""
        ]
    );
    assert!(transcript.calls().is_some());
}

#[test]
fn a_prompt_shown_as_typed_becomes_what_it_sent_once_told() {
    let hide = Arc::new(AtomicBool::new(false));
    let mut transcript = Transcript::default();
    transcript.push(Event::UserPrompt("/brief".into()));
    transcript.push(Event::Waiting(Purpose::Reply));
    let rendered = |transcript: &mut Transcript| -> String {
        transcript.render(look(60, false), &hide);
        (transcript.parts[0].lines.iter())
            .map(|line| plain(&line.shown).trim().to_owned())
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(!rendered(&mut transcript).contains("sent as"));
    transcript.push(Event::Sent("/other".into(), "Branch: main".into()));
    transcript.push(Event::Sent("/brief".into(), "Branch: main".into()));
    assert!(matches!(
        &transcript.parts[0].events[0],
        Event::CommandPrompt(typed, sent) if typed == "/brief" && sent == "Branch: main"
    ));
    assert_eq!(transcript.parts[0].events.len(), 2);
    assert!(rendered(&mut transcript).contains("sent as 1 line"));
}

#[test]
fn calls_running_together_each_show_in_their_place_as_they_run() {
    let hide = Arc::new(AtomicBool::new(false));
    let mut transcript = Transcript::default();
    transcript.push(Event::UserPrompt("both".into()));
    transcript.push(Event::Calls(vec![Vec::new(), Vec::new(), Vec::new()]));
    let ago = |seconds| {
        Instant::now()
            .checked_sub(Duration::from_secs(seconds))
            .unwrap()
    };
    for (index, command) in ["seq 1 2", "seq 3 4"].into_iter().enumerate() {
        transcript.push_call(index, Event::ToolCall("bash".into(), command.into(), None));
        transcript.push_call(index, Event::ToolRunning(ago(5)));
    }
    transcript.push_call(0, Event::ToolOutput("1".into()));
    transcript.push_call(1, Event::ToolOutput("3".into()));
    transcript.push_call(0, Event::ToolOutput("1\n2".into()));
    let shown = |transcript: &mut Transcript| -> Vec<String> {
        transcript.render(look(40, false), &hide);
        let lines = transcript.window(0, 100).into_iter();
        lines
            .map(|line| plain(&line.shown).trim().to_owned())
            .collect()
    };
    // The third call has not started: it shows nothing yet.
    let running = [
        "● bash(seq 1 2)",
        "⎿  1",
        "2",
        "",
        "● bash(seq 3 4)",
        "⎿  3",
        "",
    ];
    assert_eq!(shown(&mut transcript)[2..], running);
    let result = Event::ToolResult("bash".into(), "1\n2\n".into(), None, false, ago(3));
    transcript.push_call(0, result);
    let ended = shown(&mut transcript);
    // It took what it took when it ended, however late it renders.
    assert_eq!(ended[2..6], ["● bash(seq 1 2)", "⎿  1", "2", "Took 2.0s"]);
    assert_eq!(
        ended[ended.len() - 4..],
        ["", "● bash(seq 3 4)", "⎿  3", ""]
    );
    // What follows the calls comes after them all, a running one's block ended first.
    transcript.push(Event::Assistant("Done.".into()));
    assert_eq!(
        shown(&mut transcript)[ended.len() - 1..],
        ["", "● Done.", ""]
    );
}

#[test]
fn parts_render_again_only_when_they_or_the_look_change() {
    let hide = Arc::new(AtomicBool::new(false));
    let mut transcript = Transcript::default();
    transcript.push(Event::UserPrompt("count".into()));
    transcript.push(Event::ToolCall("bash".into(), "seq 1 9".into(), None));
    let output: Vec<_> = (1..=9).map(|n| n.to_string()).collect();
    transcript.push(Event::ToolResult(
        "bash".into(),
        output.join("\n"),
        None,
        false,
        Instant::now(),
    ));
    transcript.split();
    transcript.push(Event::Text("✓ done".into()));
    transcript.render(look(40, false), &hide);
    let window = |transcript: &Transcript, top, count| -> Vec<String> {
        let lines = transcript.window(top, count).into_iter();
        lines.map(|line| line.shown).collect()
    };
    let cut = window(&transcript, 0, 100);
    assert!(
        cut.iter()
            .any(|line| line.contains("earlier lines, Ctrl+O to expand")),
        "{cut:?}"
    );
    assert_eq!(
        cut[cut.len() - 2..],
        [format!("{}  ✓ done", style::RESET), "".into()]
    );
    let kept = std::mem::take(&mut transcript.parts[0].lines);
    transcript.render(look(40, false), &hide);
    assert!(transcript.parts[0].lines.is_empty());
    transcript.parts[0].lines = kept;
    transcript.render(look(40, true), &hide);
    let whole = window(&transcript, 0, 100);
    assert!(whole.len() > cut.len() && !whole.iter().any(|line| line.contains("earlier")));
    assert_eq!(transcript.len(), whole.len());
    assert_eq!(window(&transcript, 2, 1), whole[2..3]);
    // A line of the part after the result stays in view as the result grows.
    let done = Place { part: 1, line: 0 };
    assert_eq!(transcript.locate(whole.len() - 2), done);
    assert_eq!(transcript.line(done), whole.len() - 2);
    transcript.render(look(40, false), &hide);
    assert_eq!(transcript.line(done), cut.len() - 2);
    let done_row = format!("{}  ✓ done", style::RESET);
    assert_eq!(window(&transcript, transcript.line(done), 1), [done_row]);
}

/// Turns as a resumed session shows them, each with a result `lines` long.
fn resumed(turns: usize, lines: usize) -> Transcript {
    let mut transcript = Transcript::default();
    let output: Vec<_> = (0..lines).map(|n| n.to_string()).collect();
    for turn in 0..turns {
        transcript.push(Event::UserPrompt(format!("turn {turn}")));
        transcript.push(Event::ToolCall("bash".into(), "seq".into(), None));
        let result = output.join("\n");
        let at = Instant::now();
        transcript.push(Event::ToolResult("bash".into(), result, None, false, at));
        transcript.push(Event::Assistant(format!("Turn {turn} done.")));
    }
    transcript
}

#[test]
fn a_resumed_conversations_turns_are_parts_but_a_prompt_during_a_reply_is_not() {
    let transcript = resumed(3, 2);
    assert_eq!(transcript.parts.len(), 3);
    let first = |part: &Part| matches!(part.events[0], Event::UserPrompt(_));
    assert!(transcript.parts.iter().all(first));
    let mut transcript = resumed(1, 2);
    transcript.push(Event::Waiting(Purpose::Reply));
    transcript.push(Event::UserPrompt("and also".into()));
    assert_eq!(transcript.parts.len(), 1);
    transcript.turn_ended();
    transcript.push(Event::UserPrompt("next".into()));
    assert_eq!(transcript.parts.len(), 2);
}

#[test]
fn a_changed_look_renders_what_is_shown_first_and_the_rest_until_all_is_rendered() {
    let hide = Arc::new(AtomicBool::new(false));
    let mut transcript = resumed(40, 30);
    let mut all = resumed(40, 30);
    all.render(look(40, true), &hide);
    transcript.render(look(40, false), &hide);
    let rows = 10;
    let mut left = transcript.render_shown(look(40, true), &hide, None, rows);
    // The end is shown in the new look at once, however much is left.
    let shown = |transcript: &Transcript| {
        let length = transcript.len();
        transcript.window(length - rows, rows)
    };
    assert_eq!(shown(&transcript), shown(&all));
    assert!(transcript.parts.last().unwrap().current(look(40, true)));
    // And a place scrolled to, its part's lines and those after it.
    let place = Place { part: 5, line: 3 };
    left |= transcript.render_shown(look(40, true), &hide, Some(place), rows);
    let top = transcript.line(place);
    assert_eq!(
        transcript.window(top, rows),
        all.window(all.line(place), rows)
    );
    let mut frames = 0;
    while left {
        left = transcript.render_shown(look(40, true), &hide, None, rows);
        frames += 1;
        assert!(frames < 1000);
    }
    assert_eq!(transcript.window(0, usize::MAX), all.window(0, usize::MAX));
    // Back to the look before, each part takes the lines it had in it.
    let before = transcript.parts[7].lines.as_ptr();
    transcript.render_shown(look(40, true), &hide, None, rows);
    assert!(!transcript.render_shown(look(40, false), &hide, None, rows));
    assert!(
        transcript
            .parts
            .iter()
            .all(|part| part.current(look(40, false)))
    );
    transcript.render_shown(look(40, true), &hide, None, rows);
    assert_eq!(transcript.parts[7].lines.as_ptr(), before);
    // A part changed since renders again.
    transcript.push(Event::Text("more".into()));
    transcript.render(look(40, false), &hide);
    assert!(
        transcript
            .window(0, usize::MAX)
            .iter()
            .any(|line| plain(&line.shown) == "  more")
    );
}

#[test]
fn a_replys_lines_carry_its_markdown_streamed_or_whole() {
    let hide = Arc::new(AtomicBool::new(false));
    let reply = "Use **bold** text.\n\n- one";
    for streamed in [true, false] {
        let mut transcript = Transcript::default();
        transcript.push(Event::UserPrompt("go".into()));
        if streamed {
            transcript.push(Event::Progress(StreamProgress::Text(reply.into())));
        }
        transcript.push(Event::Assistant(reply.into()));
        transcript.push(Event::UserPrompt("next".into()));
        transcript.render(look(40, true), &hide);
        let lines = transcript.window(0, 100);
        let sourced: Vec<String> = (lines.iter())
            .filter(|line| line.source.as_deref() == Some(reply))
            .map(|line| plain(&line.shown))
            .collect();
        assert_eq!(sourced, ["● Use bold text.", "  ", "  - one"], "{lines:?}");
        let first = lines.iter().position(|line| line.source.is_some()).unwrap();
        let (from, whole) = transcript.reply(first + 2);
        assert_eq!((from, whole.len()), (first, 3));
        assert_eq!(transcript.reply(first - 1).1.len(), first);
    }
}

#[test]
fn a_providers_error_shows_its_message_and_its_lines_keep_the_body_as_it_came() {
    let hide = Arc::new(AtomicBool::new(false));
    let error = "provider: anthropic/claude-haiku-5-5: HTTP 529 <unknown status code>: \
            {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}";
    let mut transcript = Transcript::default();
    transcript.push(Event::UserPrompt("go".into()));
    transcript.push(Event::Stopped(Some(error.into())));
    transcript.push(Event::UserPrompt("next".into()));
    let original = format!("Error: {error}");
    let readable = "Error: provider: anthropic/claude-haiku-5-5: HTTP 529 <unknown status code>: \
            Overloaded (overloaded_error)";
    // Shown whole (Ctrl+O), the body is as it came.
    for (whole, shown) in [(false, readable), (true, original.as_str())] {
        transcript.render(look(40, whole), &hide);
        let lines = transcript.window(0, 100);
        let error_lines: Vec<&Line> = (lines.iter())
            .filter(|line| line.band.is_none() && !line.shown.is_empty())
            .collect();
        assert!(error_lines.len() > 1, "{lines:?}");
        let text = selection::text(&lines, 0, usize::MAX);
        assert!(text.contains(&format!("go\n\n{shown}\n\nnext")), "{text}");
        let kept = (error_lines.iter()).all(|line| line.original.as_deref() == Some(&original));
        assert_eq!(kept, !whole, "{lines:?}");
        let others = lines.iter().filter(|line| line.original.is_some()).count();
        assert_eq!(others, if whole { 0 } else { error_lines.len() });
    }
}

#[test]
fn a_copy_holds_what_was_written_rather_than_how_it_wrapped() {
    let hide = Arc::new(AtomicBool::new(false));
    let mut transcript = Transcript::default();
    let prompt = "please run the tests,  then say what fails";
    transcript.push(Event::UserPrompt(prompt.into()));
    let reply =
        "Run `cargo test --offline --no-fail-fast` to see:\n\n- every failing test with its output";
    transcript.push(Event::Progress(StreamProgress::Text(reply.into())));
    transcript.push(Event::Assistant(reply.into()));
    let command = "cargo test --offline --no-fail-fast";
    transcript.push(Event::ToolCall("bash".into(), command.into(), None));
    let output = "test a ... ok\ntest agent::tests::compaction ... FAILED";
    transcript.push(Event::ToolResult(
        "bash".into(),
        output.into(),
        None,
        true,
        Instant::now(),
    ));
    transcript.render(look(24, true), &hide);
    let lines = transcript.window(0, 100);
    assert!(lines.len() > 16, "{lines:?}");
    assert_eq!(
        selection::text(&lines[..lines.len() - 1], 0, usize::MAX),
        format!(
            "{prompt}\n\nRun cargo test --offline --no-fail-fast to see:\n\n\
                - every failing test with its output\n\n● bash({command})\n{output}"
        )
    );
    // Previews wrap long lines too, and a copy joins them again.
    transcript.render(look(24, false), &hide);
    let lines = transcript.window(0, 100);
    let first = lines
        .iter()
        .position(|line| plain(&line.shown) == "  ⎿  test a ... ok");
    let first = first.unwrap_or_else(|| panic!("{lines:?}"));
    let end = lines
        .iter()
        .rposition(|line| !line.shown.is_empty())
        .unwrap();
    let rows = &lines[first..=end];
    assert!(rows.len() > 2, "{rows:?}");
    assert_eq!(selection::text(rows, 0, usize::MAX), output);
}

/// A turn that thinks, runs a command that fails after two seconds, and replies, then a
/// prompt that leaves a call running; as each look shows it, 40 columns wide, its rows
/// without styles and the bands they are on.
fn shown_in(design: Design) -> Vec<(String, Option<Band>)> {
    let styled = styled_in(design).into_iter();
    styled.map(|(row, band)| (plain(&row), band)).collect()
}

fn styled_in(design: Design) -> Vec<(String, Option<Band>)> {
    let hide = Arc::new(AtomicBool::new(false));
    let mut transcript = Transcript::default();
    let started = Instant::now();
    transcript.push(Event::UserPrompt("fix the test".into()));
    let thought = "Looking at it.\n\n";
    transcript.push(Event::Progress(StreamProgress::Reasoning(thought.into())));
    transcript.push(Event::ToolCall("bash".into(), "cargo test".into(), None));
    transcript.push(Event::ToolRunning(started));
    let output = "1 failed\n\nCommand exited with code 101";
    let ended = started + Duration::from_secs(2);
    let result = Event::ToolResult("bash".into(), output.into(), None, true, ended);
    transcript.push(result);
    transcript.push(Event::Progress(StreamProgress::Text("It fails.".into())));
    transcript.push(Event::Assistant("It fails.".into()));
    transcript.push(Event::Worked(Duration::from_secs(75)));
    transcript.split();
    transcript.push(Event::UserPrompt("again".into()));
    transcript.push(Event::ToolCall("bash".into(), "make".into(), None));
    transcript.push(Event::ToolRunning(started));
    transcript.push(Event::ToolOutput("building".into()));
    let look = Look {
        design,
        ..look(40, false)
    };
    transcript.render(look, &hide);
    let lines = transcript.window(0, 100).into_iter();
    lines.map(|line| (line.shown, line.band)).collect()
}

fn rows(shown: &[(String, Option<Band>)]) -> Vec<&str> {
    shown.iter().map(|(row, _)| row.trim_end()).collect()
}

#[test]
fn each_look_shows_prompts_reasoning_calls_and_replies_its_own_way() {
    let classic = shown_in(Design::Classic);
    assert_eq!(
        rows(&classic),
        [
            "❯ fix the test",
            "",
            "  Looking at it.",
            "",
            "● bash(cargo test)",
            "  ⎿  1 failed",
            "     Command exited with code 101",
            "     Took 2.0s",
            "",
            "● It fails.",
            "",
            "✻ Worked for 1m 15s",
            "",
            "❯ again",
            "",
            "● bash(make)",
            "  ⎿  building",
            "",
        ]
    );
    let mut banded = classic.iter().filter(|(_, band)| band.is_some());
    assert!(banded.all(|(row, _)| plain(row).starts_with('❯')));
    assert_eq!(
        rows(&shown_in(Design::Rails)),
        [
            "▌",
            "▌ fix the test",
            "▌",
            "",
            "┊ Looking at it.",
            "",
            "✗ bash cargo test                   2.0s",
            "│ 1 failed",
            "│ Command exited with code 101",
            "",
            "▏ It fails.",
            "",
            "▌",
            "▌ again",
            "▌",
            "",
            "○ bash make",
            "│ building",
            "",
        ]
    );
    assert_eq!(
        rows(&shown_in(Design::Margin)),
        [
            "─".repeat(40).as_str(),
            "   you fix the test",
            "",
            " think Looking at it.",
            "",
            "  bash cargo test                 2.0s ✗",
            "▏ 1 failed",
            "▏ Command exited with code 101",
            "",
            " reply It fails.",
            "",
            "─".repeat(40).as_str(),
            "   you again",
            "",
            "  bash make                            ○",
            "▏ building",
            "",
        ]
    );
    // Tinted cards, where the theme paints no backgrounds, as these tests', frame prompts in
    // the accent and calls in the color of how they went.
    assert_eq!(
        rows(&shown_in(Design::Tinted)),
        [
            "╭──────────────────────────────────────╮",
            "│ › fix the test                       │",
            "╰──────────────────────────────────────╯",
            "",
            "  Looking at it.",
            "",
            "╭─ ✗ bash cargo test ─────────── 2.0s ─╮",
            "│ 1 failed                             │",
            "│ Command exited with code 101         │",
            "╰──────────────────────────────────────╯",
            "",
            "✦ It fails.",
            "",
            "╭──────────────────────────────────────╮",
            "│ › again                              │",
            "╰──────────────────────────────────────╯",
            "",
            "╭─ ○ bash make ────────────────────────╮",
            "│ building                             │",
            "╰──────────────────────────────────────╯",
            "",
        ]
    );
    assert_eq!(styled_in(Design::Ribbons), styled_in(Design::Tinted));
    // Cards put a prompt after `>`, a call's heading inside its card and a row before its
    // output, reasoning beside a rail.
    assert_eq!(
        rows(&shown_in(Design::Cards)),
        [
            "▎> fix the test",
            "",
            " │ Looking at it.",
            "",
            "╭──────────────────────────────────────╮",
            "│ ✗  bash cargo test              2.0s │",
            "│                                      │",
            "│ 1 failed                             │",
            "│ Command exited with code 101         │",
            "╰──────────────────────────────────────╯",
            "",
            "✦ It fails.",
            "",
            "▎> again",
            "",
            "╭──────────────────────────────────────╮",
            "│ ○  bash make                         │",
            "│                                      │",
            "│ building                             │",
            "╰──────────────────────────────────────╯",
            "",
        ]
    );
    // Outline puts `$` before a command and its output at the edge, how it went under it
    // once it ended, and says how long a turn worked once it ends; no other look shows that.
    assert_eq!(
        rows(&shown_in(Design::Outline)),
        [
            "› fix the test",
            "",
            "  Looking at it.",
            "",
            "$ cargo test",
            "1 failed",
            "Command exited with code 101",
            "✗ • 2.0s",
            "",
            "• It fails.",
            "",
            "  Worked for 1m 15s",
            "",
            "› again",
            "",
            "$ make",
            "building",
            "",
        ]
    );
    // Timeline runs one spine down the conversation, through the rows between its blocks,
    // with a node on it for each.
    assert_eq!(
        rows(&shown_in(Design::Timeline)),
        [
            "◆ fix the test",
            "│",
            "┊ Looking at it.",
            "│",
            "✗ bash cargo test                   2.0s",
            "│ 1 failed",
            "│ Command exited with code 101",
            "│",
            "◇ It fails.",
            "│",
            "◆ again",
            "│",
            "○ bash make",
            "│ building",
            "│",
        ]
    );
    // Mono tells a call's state by its glyph and rail: dashed while it runs, heavy once failed.
    assert_eq!(
        rows(&shown_in(Design::Mono)),
        [
            "─".repeat(40).as_str(),
            "› fix the test",
            "",
            "  Looking at it.",
            "",
            "✗ bash cargo test                   2.0s",
            "┃ 1 failed",
            "┃ Command exited with code 101",
            "",
            "  It fails.",
            "",
            "─".repeat(40).as_str(),
            "› again",
            "",
            "○ bash make",
            "┆ building",
            "",
        ]
    );
    // Panels put prompts on a band of their own, and each call on one for how it went; where
    // the theme has no such backgrounds, as these tests' 16 colors, an edge marks each band.
    let panels = shown_in(Design::Panels);
    let (prompt, failed, running) = (Some(Band::Prompt), Some(Band::Failed), Some(Band::Running));
    assert_eq!(
        panels
            .iter()
            .map(|(row, band)| (row.trim_end(), *band))
            .collect::<Vec<_>>(),
        [
            ("▎", prompt),
            ("▎› fix the test", prompt),
            ("▎", prompt),
            ("", None),
            (" Looking at it.", None),
            ("", None),
            ("▎", failed),
            ("▎bash  cargo test                2.0s ✗", failed),
            ("▎", failed),
            ("▎1 failed", failed),
            ("▎Command exited with code 101", failed),
            ("▎", failed),
            ("", None),
            (" It fails.", None),
            ("", None),
            ("▎", prompt),
            ("▎› again", prompt),
            ("▎", prompt),
            ("", None),
            ("▎", running),
            ("▎bash  make                           ○", running),
            ("▎", running),
            ("▎building", running),
            ("▎", running),
            ("", None),
        ]
    );
}

#[test]
fn a_question_in_a_panel_has_one_pad_above_and_one_below_while_asked_and_answered() {
    let hide = Arc::new(AtomicBool::new(false));
    let mut transcript = Transcript::default();
    let call = Event::ToolCall("get_scramjet_user_input".into(), String::new(), None);
    transcript.push(call);
    transcript.push(Event::ToolRunning(Instant::now()));
    transcript.push(Event::Question("Delete it?".into()));
    let shown = |transcript: &mut Transcript| {
        let look = Look {
            design: Design::Panels,
            ..look(40, false)
        };
        transcript.render(look, &hide);
        let lines = transcript.window(0, 100).into_iter();
        let rows = lines.map(|line| (plain(&line.shown).trim_end().to_owned(), line.band));
        rows.filter(|(_, band)| band.is_some()).collect::<Vec<_>>()
    };
    let running = Some(Band::Running);
    assert_eq!(
        shown(&mut transcript),
        [
            ("▎".into(), running),
            ("▎get_scramjet_user_input              ○".into(), running),
            ("▎".into(), running),
            ("▎Delete it?".into(), running),
            ("▎".into(), running),
        ]
    );
    let answer = "Answer: Yes".into();
    let result = Event::ToolResult(
        "get_scramjet_user_input".into(),
        answer,
        None,
        false,
        Instant::now(),
    );
    transcript.push(result);
    let done = Some(Band::Done);
    assert_eq!(
        shown(&mut transcript),
        [
            ("▎".into(), done),
            ("▎get_scramjet_user_input              ✓".into(), done),
            ("▎".into(), done),
            ("▎Delete it?".into(), done),
            ("▎".into(), done),
            ("▎Answer: Yes".into(), done),
            ("▎".into(), done),
        ]
    );
}

#[test]
fn a_call_waiting_for_approval_says_so_then_quietly_how_it_was_answered() {
    let hide = Arc::new(AtomicBool::new(false));
    let mut transcript = Transcript::default();
    transcript.push(Event::ToolCall("bash".into(), "ls".into(), None));
    transcript.push(Event::Approving);
    let shown = |transcript: &mut Transcript| {
        let look = Look {
            design: Design::Panels,
            ..look(40, false)
        };
        transcript.render(look, &hide);
        let lines = transcript.window(0, 100).into_iter();
        let rows = lines.map(|line| (plain(&line.shown).trim_end().to_owned(), line.band));
        rows.filter(|(_, band)| band.is_some()).collect::<Vec<_>>()
    };
    let running = Some(Band::Running);
    assert_eq!(
        shown(&mut transcript),
        [
            ("▎".into(), running),
            ("▎bash  ls                             ○".into(), running),
            ("▎".into(), running),
            ("▎Waiting for approval".into(), running),
            ("▎".into(), running),
        ]
    );
    transcript.push(Event::Approval(Answer::AllowAll));
    transcript.push(Event::ToolRunning(Instant::now()));
    let at = Instant::now();
    transcript.push(Event::ToolResult(
        "bash".into(),
        "a\n".into(),
        None,
        false,
        at,
    ));
    let done = Some(Band::Done);
    assert_eq!(
        shown(&mut transcript),
        [
            ("▎".into(), done),
            ("▎bash  ls                             ✓".into(), done),
            ("▎".into(), done),
            ("▎Allowed all until exit".into(), done),
            ("▎a".into(), done),
            ("▎".into(), done),
        ]
    );
}

#[test]
fn in_classic_a_question_opens_its_calls_block_and_the_answer_goes_on_under_it() {
    let hide = Arc::new(AtomicBool::new(false));
    let mut transcript = Transcript::default();
    let call = Event::ToolCall("get_scramjet_user_input".into(), String::new(), None);
    transcript.push(call);
    transcript.push(Event::ToolRunning(Instant::now()));
    transcript.push(Event::Question("Delete it?".into()));
    let at = Instant::now();
    let answer = "Answer: Yes".into();
    let result = Event::ToolResult("get_scramjet_user_input".into(), answer, None, false, at);
    transcript.push(result);
    transcript.render(look(40, false), &hide);
    let lines = transcript.window(0, 100).into_iter();
    let rows: Vec<_> = lines.map(|line| plain(&line.shown)).collect();
    assert_eq!(
        rows,
        [
            "● get_scramjet_user_input",
            "  ⎿  Delete it?",
            "",
            "     Answer: Yes",
            "",
        ]
    );
}

#[test]
fn a_card_is_closed_while_its_question_is_asked_and_holds_the_answer_once_given() {
    let hide = Arc::new(AtomicBool::new(false));
    let mut transcript = Transcript::default();
    let call = Event::ToolCall("get_scramjet_user_input".into(), String::new(), None);
    transcript.push(call);
    transcript.push(Event::ToolRunning(Instant::now()));
    transcript.push(Event::Question("Delete it?".into()));
    let shown = |transcript: &mut Transcript| {
        let look = Look {
            design: Design::Cards,
            ..look(36, false)
        };
        transcript.render(look, &hide);
        let lines = transcript.window(0, 100).into_iter();
        let rows = lines.map(|line| plain(&line.shown).trim_end().to_owned());
        rows.filter(|row| !row.is_empty()).collect::<Vec<_>>()
    };
    assert_eq!(
        shown(&mut transcript),
        [
            "╭──────────────────────────────────╮",
            "│ ○  get_scramjet_user_input       │",
            "│                                  │",
            "│ Delete it?                       │",
            "│                                  │",
            "╰──────────────────────────────────╯",
        ]
    );
    let answer = "Answer: Yes".into();
    let at = Instant::now();
    let result = Event::ToolResult("get_scramjet_user_input".into(), answer, None, false, at);
    transcript.push(result);
    assert_eq!(
        shown(&mut transcript),
        [
            "╭──────────────────────────────────╮",
            "│ ✓  get_scramjet_user_input       │",
            "│                                  │",
            "│ Delete it?                       │",
            "│                                  │",
            "│ Answer: Yes                      │",
            "╰──────────────────────────────────╯",
        ]
    );
}

#[test]
fn a_failed_calls_output_is_red_but_where_a_band_rail_or_label_says_it_failed() {
    let row = |design| {
        let styled = styled_in(design);
        let failed = styled
            .into_iter()
            .find(|(row, _)| plain(row).contains("1 failed"));
        failed.expect("the failed call's output").0
    };
    assert!(row(Design::Classic).contains(style::TOOL_FAILED.get()));
    for design in Design::ALL.into_iter().filter(|&d| d != Design::Classic) {
        let row = row(design);
        // What follows the gutter: the rails' own, and a panel's edge in 16 colors, are in
        // the error color.
        let row = ["│", "▏", "└"].iter().fold(row, |row, rail| {
            row.replace(&format!("{}{rail}{}", style::RAIL_FAILED, style::RESET), "")
        });
        let row = ["▎", "│"].iter().fold(row, |row, edge| {
            row.replace(
                &format!("{}{edge}{}", style::OUTCOME_FAILED, style::RESET),
                "",
            )
        });
        assert!(row.contains(style::TOOL_OUTPUT.get()), "{row:?}");
        assert!(!row.contains(style::TOOL_FAILED.get()), "{row:?}");
    }
}

#[test]
fn the_classic_looks_mark_takes_how_a_call_went_and_a_sent_prompt_its_own_style() {
    let styled = styled_in(Design::Classic);
    let row = |start: &str| {
        let found = styled.iter().find(|(row, _)| plain(row).starts_with(start));
        found
            .unwrap_or_else(|| panic!("{start:?} in {styled:?}"))
            .0
            .clone()
    };
    let mark = |outcome: Outcome| format!("{}●{}", outcome.style(), style::RESET);
    assert!(row("● bash(cargo").contains(&mark(Outcome::Failed)));
    assert!(row("● bash(make").contains(&mark(Outcome::Running)));
    assert!(row("● bash(make").contains(style::TOOL_NAME.get()));
    let prompt = row("❯ again");
    assert!(prompt.contains(&format!("{}❯", style::MUTED)), "{prompt:?}");
    assert!(prompt.contains(style::PROMPT_TEXT.get()), "{prompt:?}");
}

#[test]
fn a_copy_leaves_out_what_a_look_puts_before_the_rows() {
    let hide = Arc::new(AtomicBool::new(false));
    let mut transcript = Transcript::default();
    let prompt = "please run the tests,  then say what fails";
    transcript.push(Event::UserPrompt(prompt.into()));
    transcript.push(Event::Progress(StreamProgress::Reasoning(
        "Run them all.".into(),
    )));
    let command = "cargo test --offline --no-fail-fast";
    transcript.push(Event::ToolCall("bash".into(), command.into(), None));
    let output = "test a ... ok\ntest agent::tests::compaction ... FAILED";
    let result = Event::ToolResult("bash".into(), output.into(), None, true, Instant::now());
    transcript.push(result);
    // As a resumed session shows a reply: whole, not streamed.
    let retry = Event::Retrying("busy".into(), 1, 3, std::time::Duration::from_secs(2));
    transcript.push(retry);
    let reply = "One fails: compaction, in the agent's tests.\n\nRun it alone.";
    transcript.push(Event::Assistant(reply.into()));
    for design in Design::ALL.into_iter().filter(|&d| d != Design::Classic) {
        let look = Look {
            design,
            ..look(24, true)
        };
        transcript.render(look, &hide);
        let lines = transcript.window(0, 100);
        assert_eq!(
            selection::text(&lines[..lines.len() - 1], 0, usize::MAX).trim(),
            format!(
                "{prompt}\n\nRun them all.\n\n{command}\n{output}\n\nbusy\n{}\n\n{reply}",
                "Retrying (1/3) in 2s (Ctrl-C to cancel)"
            ),
            "{design:?}"
        );
    }
}

#[test]
fn a_subagent_call_s_heading_names_the_agent_its_model_effort_and_time() {
    use scramjet::agent::{ChildRun, ChildState, ChildUsage, Children, Delegation, ToolDetail};
    let started = Instant::now();
    let children = |state| Children {
        mode: Delegation::Single,
        runs: vec![ChildRun {
            agent: "scout".into(),
            source: "user".into(),
            model: "gpt-6-luna".into(),
            effort: Some("low".into()),
            task: "Look around".into(),
            state,
            items: Vec::new(),
            usage: ChildUsage::default(),
            responses: Vec::new(),
            warnings: Vec::new(),
            worktree: None,
            seconds: None,
            started: None,
        }],
    };
    let call = Event::ToolCall("subagent".into(), "scout\nLook around".into(), None);
    let running = [
        call,
        Event::ToolRunning(started),
        Event::Subagents(children(ChildState::Running)),
    ];
    let at = started + Duration::from_secs(3);
    let done = Event::ToolResult(
        "subagent".into(),
        "Found.".into(),
        Some(ToolDetail::Subagents(children(ChildState::Done))),
        false,
        at,
    );
    let ended = vec![
        Event::ToolCall("bash".into(), "ls".into(), None),
        Event::ToolCall("subagent".into(), "scout\nLook around".into(), None),
        Event::ToolRunning(started),
        done,
    ];
    assert_eq!(
        record::delegated(&ended)
            .iter()
            .map(|found| found
                .as_ref()
                .map(|children| children.runs[0].state.clone()))
            .collect::<Vec<_>>(),
        [None, Some(ChildState::Done)]
    );
    let look = Look {
        design: Design::Tinted,
        ..look(60, false)
    };
    let hide = Arc::new(AtomicBool::new(false));
    let rows = |events: &[Event]| -> Vec<String> {
        let lines = render(events, look, hide.clone(), at);
        lines
            .iter()
            .map(|line| plain(&line.shown).trim_end().to_owned())
            .collect()
    };
    let (running, ended) = (rows(&running), rows(&ended[1..]));
    for (rows, took) in [(running, "3s"), (ended, "3.0s")] {
        assert!(
            rows[0].contains("○ scout ") || rows[0].contains("✓ scout "),
            "{rows:?}"
        );
        assert!(
            rows[0].contains(&format!("gpt-6-luna · low · {took}")),
            "{rows:?}"
        );
        assert_eq!(
            rows.iter()
                .filter(|row| row.contains("Look around"))
                .count(),
            1
        );
        assert!(!rows.iter().any(|row| row.contains("subagent")), "{rows:?}");
    }
}

#[test]
fn calls_are_found_in_the_order_they_show_with_how_they_went() {
    let started = Instant::now();
    let ended = |failed, seconds| {
        let at = started + Duration::from_secs(seconds);
        Event::ToolResult("bash".into(), String::new(), None, failed, at)
    };
    let call = || Event::ToolCall("bash".into(), "x".into(), None);
    let events = [
        call(),
        Event::ToolRunning(started),
        ended(true, 1),
        Event::Calls(vec![
            vec![call(), ended(false, 0)],
            Vec::new(),
            vec![call(), Event::ToolRunning(started)],
        ]),
        call(),
    ];
    // A call still running has run for as long as it has by then.
    let later = started + Duration::from_secs(3);
    assert_eq!(
        record::outcomes(&events, later),
        [
            (Outcome::Failed, Some(Duration::from_secs(1))),
            (Outcome::Done, None),
            (Outcome::Running, Some(Duration::from_secs(3))),
            (Outcome::Running, None),
        ]
    );
    assert_eq!(record::clock(&events, later), Some((3, vec![3])));
    assert_eq!(record::clock(&events[..3], later), None);
}

#[test]
fn a_running_commands_time_goes_on_in_its_heading_once_a_second() {
    let hide = Arc::new(AtomicBool::new(false));
    let started = Instant::now();
    let mut transcript = Transcript::default();
    transcript.push(Event::UserPrompt("build".into()));
    transcript.push(Event::ToolCall("bash".into(), "make".into(), None));
    transcript.push(Event::ToolRunning(started));
    transcript.push(Event::ToolOutput("building".into()));
    let heading = |transcript: &mut Transcript, design, seconds: f64| {
        let look = Look {
            design,
            ..look(40, false)
        };
        let part = &mut transcript.parts[0];
        part.render(look, &hide, started + Duration::from_secs_f64(seconds));
        let rows: Vec<String> = part.lines.iter().map(|line| plain(&line.shown)).collect();
        let row = rows.iter().find(|row| row.contains("make")).cloned();
        (row.unwrap_or_else(|| panic!("{rows:?}")), part.version)
    };
    // None under a second, as when it ends.
    let (row, version) = heading(&mut transcript, Design::Panels, 0.5);
    assert!(row.trim_end().ends_with('○'), "{row}");
    assert!(!row.contains("0s"), "{row}");
    let (row, after) = heading(&mut transcript, Design::Panels, 2.4);
    assert!(row.contains("2s ○"), "{row}");
    assert_eq!(after, version + 1);
    // Within the same second, it is not rendered again.
    let (row, same) = heading(&mut transcript, Design::Panels, 2.9);
    assert!(row.contains("2s ○"), "{row}");
    assert_eq!(same, after);
    let (row, _) = heading(&mut transcript, Design::Margin, 12.0);
    assert!(row.contains("12s ○"), "{row}");
    // Once it ends, its time is what it took.
    let ended = started + Duration::from_millis(13_200);
    let result = Event::ToolResult("bash".into(), "built".into(), None, false, ended);
    transcript.push(result);
    let (row, _) = heading(&mut transcript, Design::Panels, 20.0);
    assert!(row.contains("13.2s ✓"), "{row}");
    assert_eq!(transcript.parts[0].clock, None);
}

#[test]
fn a_long_turn_renders_again_only_from_its_latest_response_as_it_would_whole() {
    let hide = Arc::new(AtomicBool::new(false));
    let started = Instant::now();
    let result = |output: &str, failed| {
        let output = output.into();
        Event::ToolResult("bash".into(), output, None, failed, started)
    };
    for design in Design::ALL {
        for whole in [false, true] {
            let look = Look {
                design,
                ..look(40, whole)
            };
            let mut transcript = Transcript::default();
            let push = |transcript: &mut Transcript, event| {
                transcript.push(event);
                // `render` checks each time that it shows what rendering it whole would.
                transcript.render(look, &hide);
            };
            push(&mut transcript, Event::UserPrompt("go".into()));
            for step in 0..4 {
                push(&mut transcript, Event::Waiting(Purpose::Reply));
                let thought = StreamProgress::Reasoning("Thinking **hard**".into());
                push(&mut transcript, Event::Progress(thought));
                let text = format!("Step {step}: `code` and *more*\n\n- a list");
                push(
                    &mut transcript,
                    Event::Progress(StreamProgress::Text(text.clone())),
                );
                push(&mut transcript, Event::Assistant(text));
                let command = format!("seq 1 {}", 9 * step);
                push(
                    &mut transcript,
                    Event::ToolCall("bash".into(), command, None),
                );
                push(&mut transcript, Event::ToolRunning(started));
                push(&mut transcript, Event::ToolOutput("1\n2".into()));
                if step == 1 {
                    push(&mut transcript, Event::Question("Go on?".into()));
                    push(&mut transcript, Event::Notice("Autopilot is on".into()));
                }
                let output: Vec<_> = (1..=9 * step).map(|n| n.to_string()).collect();
                push(&mut transcript, result(&output.join("\n"), step == 2));
            }
            push(&mut transcript, Event::Waiting(Purpose::Reply));
            push(&mut transcript, Event::Calls(vec![Vec::new(), Vec::new()]));
            for index in 0..2 {
                let call = Event::ToolCall("bash".into(), format!("make {index}"), None);
                transcript.push_call(index, call);
                transcript.push_call(index, Event::ToolRunning(started));
                transcript.render(look, &hide);
            }
            transcript.push_call(0, result("made", false));
            transcript.render(look, &hide);
            transcript.push_call(1, result("failed", true));
            push(&mut transcript, Event::Waiting(Purpose::Reply));
            for word in ["Done", " with **it**", "\n\n| a | b |\n|-|-|\n| 1 | 2 |"] {
                push(
                    &mut transcript,
                    Event::Progress(StreamProgress::Text(word.into())),
                );
            }
            let settled = transcript.parts[0]
                .settled
                .as_ref()
                .map(|settled| settled.events);
            assert!(settled > Some(30), "{design:?} {whole}: {settled:?}");
            // Shown whole or cut again, it renders from the start, the same.
            let other = Look {
                whole: !whole,
                ..look
            };
            transcript.render(other, &hide);
            transcript.render(look, &hide);
        }
    }
}

#[test]
fn a_pages_rows_link_to_it_however_it_wraps_and_a_copy_holds_its_address() {
    let hide = Arc::new(AtomicBool::new(false));
    let page = "https://auth.example.com/authorize?client_id=scramjet&state=abc123&redirect=x";
    let said = "Open this page in your browser to sign in to docs (copied):";
    for design in [Design::Classic, Design::Timeline] {
        let mut transcript = Transcript::default();
        transcript.push(Event::Page(said.into(), page.into()));
        transcript.push(Event::Text("after".into()));
        transcript.render(
            Look {
                design,
                ..look(30, false)
            },
            &hide,
        );
        let lines = transcript.window(0, 100);
        let linked: Vec<&Line> = (lines.iter()).filter(|line| line.page.is_some()).collect();
        let shown: String = linked.iter().map(|line| plain(&line.shown)).collect();
        assert!(linked.len() > 2, "{lines:?}");
        assert!(
            shown.contains("https://auth") && shown.ends_with("redirect=x"),
            "{shown}"
        );
        assert!(
            !shown.contains("Open") && !shown.contains("after"),
            "{shown}"
        );
        let text = selection::text(&lines, 0, usize::MAX);
        assert!(text.contains(&format!("(copied):\n{page}\n")), "{text}");
        for line in linked {
            let drawn = selection::linked(line.shown.clone(), line);
            let opened = format!("\x1b]8;;{page}\x1b\\");
            let start = drawn.find(&opened).expect(&drawn);
            assert!(drawn.ends_with("\x1b]8;;\x1b\\"), "{drawn:?}");
            // The gutter stays outside the link.
            assert_eq!(
                selection::width(&drawn[..start]),
                line_from(line),
                "{drawn:?}"
            );
        }
    }
}

/// Where `line`'s copy starts, its gutter's columns, as far as its first cell shown there.
fn line_from(line: &Line) -> usize {
    let at = line.copied(0, usize::MAX).map_or(0, |(from, _)| from);
    let rest = plain(&line.shown)
        .chars()
        .skip(at)
        .take_while(|c| *c == ' ')
        .count();
    at + rest
}

#[test]
fn a_page_with_a_control_character_in_it_is_shown_but_not_linked() {
    let hide = Arc::new(AtomicBool::new(false));
    let mut transcript = Transcript::default();
    let page = "https://example.com/\x07\x1b]8;;https://evil.example/\x1b\\";
    transcript.push(Event::Page("Open this page:".into(), page.into()));
    transcript.render(look(80, false), &hide);
    for line in transcript.window(0, 100) {
        let drawn = selection::linked(line.shown.clone(), &line);
        assert!(!drawn.contains("\x1b]"), "{drawn:?}");
    }
}

/// An earlier session of a chain whose summary runs `lines` lines.
fn earlier(id: usize, lines: usize) -> Event {
    let summary = (1..=lines)
        .map(|line| format!("Summary line {line}.\n"))
        .collect();
    Event::Earlier(Box::new(record::Earlier {
        id,
        open: false,
        heading: format!("/flow:step {id}"),
        summary: Some(summary),
        events: vec![
            Event::UserPrompt("Earlier prompt".into()),
            Event::Assistant("Earlier reply.".into()),
        ],
    }))
}

#[test]
fn an_earlier_sessions_summary_shows_whole_and_its_conversation_only_once_opened() {
    let hide = Arc::new(AtomicBool::new(false));
    let mut transcript = Transcript::default();
    transcript.push(earlier(7, 20));
    transcript.push(earlier(8, 1));
    let shown = |transcript: &mut Transcript, whole| {
        transcript.render(look(100, whole), &hide);
        let lines = transcript.window(0, usize::MAX);
        lines
            .iter()
            .map(|line| plain(&line.shown))
            .collect::<Vec<_>>()
    };
    let replies = |lines: &[String]| {
        (lines.iter())
            .filter(|line| line.contains("Earlier reply"))
            .count()
    };
    // Ctrl+O shows tool results whole, but no earlier session's conversation.
    for whole in [false, true] {
        let lines = shown(&mut transcript, whole);
        assert!(lines.iter().any(|line| line.contains("Summary line 20.")));
        assert!(!lines.iter().any(|line| line.contains("more lines")));
        assert_eq!(replies(&lines), 0, "{lines:#?}");
    }
    let lines = shown(&mut transcript, false);
    let heading = |id: usize| {
        let row = (lines.iter())
            .position(|line| line.contains(&format!("/flow:step {id}")))
            .unwrap();
        assert!(
            lines[row].ends_with("(click or Alt+O to show its conversation)"),
            "{}",
            lines[row]
        );
        assert_eq!(transcript.heading(row), Some(id));
        assert_eq!(transcript.heading(row + 2), None);
        row
    };
    heading(7);
    heading(8);
    // Wrapped, its heading's rows all open it.
    transcript.render(look(40, false), &hide);
    let rows: Vec<_> = (0..transcript.len())
        .filter(|&row| transcript.heading(row) == Some(7))
        .collect();
    assert_eq!(rows, [0, 1], "{:#?}", transcript.window(0, 4));
    // One opens alone; then all open, and all close.
    assert!(transcript.open_earlier(Some(8)));
    assert_eq!(replies(&shown(&mut transcript, false)), 1);
    assert!(transcript.open_earlier(None));
    let lines = shown(&mut transcript, false);
    assert_eq!(replies(&lines), 2);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("to hide its conversation"))
    );
    assert!(transcript.open_earlier(None));
    assert_eq!(replies(&shown(&mut transcript, false)), 0);
    assert!(!transcript.open_earlier(Some(99)));
}
