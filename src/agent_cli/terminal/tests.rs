use super::*;
use crate::agent_cli::selection;
use crate::agent_cli::text::{Escape, JOINED, SPACE, plain};

#[test]
fn previews_keep_the_end_of_bash_output_and_are_safe_to_print() {
    let output: String = (1..=20).map(|n| format!("line {n}\n")).collect();
    let failed = format!("{output}\nCommand exited with code 1");
    assert_eq!(
        preview(
            &bash_shown(&failed, true),
            Shown::Last(5),
            80,
            ", Ctrl+O to expand",
            false
        ),
        [
            "… (16 earlier lines, Ctrl+O to expand)",
            "line 17",
            "line 18",
            "line 19",
            "line 20",
            "Command exited with code 1"
        ]
    );
    assert_eq!(
        bash_shown("started\n\nCommand timed out after 5s", true),
        "started\nCommand timed out after 5s"
    );
    assert_eq!(
        bash_shown("Command exited with code 1", true),
        "Command exited with code 1"
    );
    assert_eq!(bash_shown("a\n\nb", false), "a\n\nb");
    assert_eq!(bash_shown("\n \n  a\n\n", false), "  a");
    // Long lines wrap; the last rows hold the whole lines that fit, else one line's end.
    let long = "a\nbbbb bbbb bbbb\ncc";
    assert_eq!(
        preview(long, Shown::Last(3), 10, "", false),
        ["… (1 earlier lines)", "bbbb bbbb", "bbbb", "cc"]
    );
    assert_eq!(
        preview("x\none two three four five", Shown::Last(2), 10, "", false),
        ["… (1 earlier lines)", "three four", "five"]
    );
    assert_eq!(
        preview(long, Shown::First(2), 10, "", false),
        ["a", "bbbb bbbb", "bbbb", "… (1 more lines, 3 total)"]
    );
    let head = preview(&output, Shown::First(2), 80, "", false);
    assert_eq!(head, ["line 1", "line 2", "… (18 more lines, 20 total)"]);
    assert_eq!(
        printable("\x1b[31merror\x1b[0m:\tx\x1b]0;title\x07\x08 10%\r100%"),
        "100%"
    );
    assert_eq!(
        printable("\x1b[1m+\x1b(B\x1b[m    )\x1b#8\x1b7."),
        "+    )."
    );
    assert_eq!(
        printable("\x1b[1;31merror\x1b[0m:\tbad\x07"),
        "error:    bad"
    );
    assert_eq!(clip("abcdefgh", 5), "abcd…");
    assert_eq!(clip("日本語です", 6), "日本…");
    assert_eq!(clip("short", 5), "short");
}

#[test]
fn a_users_command_shows_as_scramjets_block_and_copies_without_its_rules() {
    let plain = |text: &str| {
        let lines = crate::agent_cli::selection::lines(text);
        let rows: Vec<String> = (lines.iter())
            .map(|line| line.shown.replace(style::RESET, ""))
            .collect();
        (
            rows,
            crate::agent_cli::selection::text(&lines, 0, usize::MAX),
        )
    };
    let hide = Arc::new(AtomicBool::new(false));
    let output: String = (1..=25).map(|n| format!("{n}\n")).collect();
    let ran = UserCommand {
        command: "seq 25; exit 2 # then a long comment".into(),
        include: true,
        output: output.clone(),
        ending: Ending::Exited(2),
    };
    let mut ui = Terminal::capture_shown(30, hide.clone(), false);
    ui.command_result(&ran);
    let (rows, copied) = plain(&ui.captured());
    let rule = format!("{}{}", style::COMMAND_RULE, "─".repeat(29));
    let header = format!(" {}$ seq 25; exit 2 # then a", style::COMMAND_LINE);
    let output = |n| format!(" {}{n}", style::TOOL_OUTPUT);
    let wrapped = format!(" {}long comment", style::COMMAND_LINE);
    let mut expected = vec![rule.clone(), header, wrapped];
    expected.push(String::new());
    expected.extend((6..=25).map(output));
    expected.push(String::new());
    expected.extend([
        format!(" {}… 5 earlier lines, Ctrl+O to expand", style::MUTED),
        format!(" {}(exit 2)", style::COMMAND_FAILED),
        rule,
    ]);
    assert_eq!(rows, expected);
    let lines: String = (6..=25).map(|n| format!("{n}\n")).collect();
    assert_eq!(
        copied,
        format!(
            "$ seq 25; exit 2 # then a long comment\n\n{lines}\n… 5 earlier lines, Ctrl+O \
to expand\n(exit 2)"
        )
    );
    // Expanded, every line; a `!!` command's rules and line are dim, and a running one has no
    // ending.
    let mut ui = Terminal::capture_shown(40, hide.clone(), true);
    ui.command_started("seq 25", false);
    ui.running_output(&output_text(25));
    let (rows, _) = plain(&ui.captured());
    assert_eq!(rows.len(), 1 + 1 + 1 + 25 + 1);
    assert_eq!(
        rows[0],
        format!("{}{}", style::COMMAND_EXCLUDED_RULE, "─".repeat(39))
    );
    assert_eq!(
        rows[1],
        format!(" {}$ seq 25", style::COMMAND_EXCLUDED_LINE)
    );
    assert_eq!(rows[3], format!(" {}1", style::TOOL_OUTPUT));
    let mut ui = Terminal::capture_shown(40, hide, false);
    let ran = UserCommand {
        output: String::new(),
        ending: Ending::Cancelled,
        ..ran
    };
    ui.command_result(&ran);
    let (rows, _) = plain(&ui.captured());
    assert_eq!(
        rows[2..4],
        [
            "".into(),
            format!(" {}(cancelled)", style::COMMAND_CANCELLED)
        ]
    );
}

fn output_text(lines: usize) -> String {
    (1..=lines).map(|n| format!("{n}\n")).collect()
}

#[test]
fn the_captured_conversation_shows_every_tool_result_in_full() {
    let mut ui = Terminal::capture(30, Arc::new(AtomicBool::new(false)));
    ui.user_prompt("count");
    ui.progress(&StreamProgress::Reasoning("Counting **now**.\n\n".into()));
    ui.tool_call("bash", "seq 1 12", None);
    let output: String = (1..=12).map(|n| format!("{n}\n")).collect();
    ui.tool_result("bash", &output, None, false);
    ui.tool_call("read", "a.txt", None);
    ui.tool_result("read", &"word ".repeat(10), None, false);
    let diff: String = (1..=50).map(|n| format!("+{n:>2} line {n}\n")).collect();
    ui.tool_result("edit", "ok", Some(&ToolDetail::Diff(diff)), false);
    ui.assistant("Counted to `12`.");
    let text = ui.captured();
    let plain = |text: &str| {
        let mut plain = String::new();
        let mut escape = Escape::None;
        plain.extend(text.chars().filter(|&c| !escape.step(c)));
        plain
    };
    let lines: Vec<String> = text.lines().map(plain).collect();
    let at = |line: &str| lines.iter().position(|shown| shown == line);
    let first = at("  ⎿  1").expect("the first output line");
    let numbers: Vec<_> = (2..=12).map(|n| format!("     {n}")).collect();
    assert_eq!(lines[first + 1..first + 12], numbers);
    // A long line wraps instead of being cut.
    let read = at("● read(a.txt)").unwrap();
    assert_eq!(lines[read + 1], "  ⎿  word word word word word");
    assert_eq!(lines[read + 2], "     word word word word word");
    assert!(at("     +50 line 50").is_some(), "{lines:?}");
    assert!(!text.contains("more lines") && !text.contains("earlier lines"));
    assert!(at("● Counted to 12.").is_some(), "{lines:?}");
    assert!(text.contains(style::REASONING.get()));
}

#[test]
fn files_read_and_written_show_in_the_language_their_names_show() {
    use style::{
        RESET, SYNTAX_COMMENT, SYNTAX_FUNCTION, SYNTAX_KEYWORD, SYNTAX_STRING, SYNTAX_TYPE,
    };
    let mut ui = Terminal::capture_shown(80, Arc::new(AtomicBool::new(false)), false);
    let read = format!("fn a() {{}}\n// x\n\n{READ_MORE}1-2 of 9. Use offset=3 to continue.]");
    ui.tool_result(
        "read",
        &read,
        Some(&ToolDetail::Read("src/a.rs".into())),
        false,
    );
    let content: String = (1..=12).map(|n| format!("print('{n}')\n")).collect();
    let path = "b.py".to_owned();
    let written = ToolDetail::Written {
        path,
        content,
        created: true,
    };
    ui.tool_result("write", "Wrote", Some(&written), false);
    let plain = ToolDetail::Read("notes.txt".into());
    ui.tool_result("read", "fn a() {}", Some(&plain), false);
    let text = ui.captured().replace(FROM, "");
    let lines: Vec<&str> = text.lines().collect();
    let dim = |text: &str| format!("{}{text}{RESET}", style::TOOL_OUTPUT);
    let corner = format!("  {}⎿{RESET}  ", style::MUTED);
    let lead = |n| {
        if n == 1 {
            corner.clone()
        } else {
            "     ".into()
        }
    };
    let print = |n| {
        format!(
            "{}{SYNTAX_TYPE}print{RESET}({SYNTAX_STRING}'{n}'{RESET})",
            lead(n)
        )
    };
    let mut expected = vec![
        format!("{corner}{SYNTAX_KEYWORD}fn{RESET} {SYNTAX_FUNCTION}a{RESET}() {{}}"),
        format!("     {SYNTAX_COMMENT}// x{RESET}"),
        format!("     {}", dim("")),
        format!(
            "     {}",
            dim("[Showing lines 1-2 of 9. Use offset=3 to continue.]")
        ),
        String::new(),
    ];
    expected.extend((1..=10).map(print));
    expected.push(format!(
        "     {}",
        dim("… (2 more lines, 12 total, Ctrl+O to expand)")
    ));
    expected.extend([
        String::new(),
        format!("{corner}{}", dim("fn a() {}")),
        String::new(),
    ]);
    assert_eq!(lines, expected);
    // Without colors, as written.
    let mut ui = Terminal::new(Arc::new(AtomicBool::new(false)), false);
    ui.capture = Some((String::new(), 80));
    ui.tool_result(
        "read",
        "fn a() {}",
        Some(&ToolDetail::Read("a.rs".into())),
        false,
    );
    assert_eq!(ui.captured(), "  ⎿  fn a() {}\n\n");
}

#[test]
fn markdown_files_read_show_as_documents() {
    use style::{RESET, STRONG, TITLE};
    let mut source = "# Title\n\nSome **bold** text.\n".to_owned();
    source += &(4..=12)
        .map(|n| format!("- item {n}\n"))
        .collect::<String>();
    let read = format!("{source}\n{READ_MORE}1-12 of 30. Use offset=13 to continue.]");
    let detail = ToolDetail::Read("docs/notes.md".into());
    let shown = |full| {
        let mut ui = Terminal::capture_shown(80, Arc::new(AtomicBool::new(false)), full);
        ui.tool_result("read", &read, Some(&detail), false);
        ui.captured().replace(FROM, "")
    };
    let dim = |text: &str| format!("     {}{text}{RESET}", style::TOOL_OUTPUT);
    let bullet = |n| format!("     {}-{RESET} item {n}", style::LIST_BULLET);
    let note = dim("[Showing lines 1-12 of 30. Use offset=13 to continue.]");
    let mut cut = vec![
        format!("  {}⎿{RESET}  {TITLE}Title{RESET}", style::MUTED),
        String::new(),
        format!("     Some {STRONG}bold{RESET} text."),
    ];
    cut.extend((4..=10).map(bullet));
    let mut whole = cut.clone();
    cut.extend([
        dim("… (2 more source lines, 12 total, Ctrl+O to expand)"),
        String::new(),
        note.clone(),
        String::new(),
    ]);
    assert_eq!(shown(false).lines().collect::<Vec<_>>(), cut);
    whole.extend((11..=12).map(bullet));
    whole.extend([String::new(), note, String::new()]);
    assert_eq!(shown(true).lines().collect::<Vec<_>>(), whole);
    // markdown.toolDisplay "source": its source, as other files read.
    let mut ui = Terminal::capture_shown(80, Arc::new(AtomicBool::new(false)), false);
    ui.markdown_reads = MarkdownReads::Source;
    ui.tool_result("read", &read, Some(&detail), false);
    let plain = crate::agent_cli::text::plain(&ui.captured().replace(FROM, ""));
    let mut source: Vec<String> = ["# Title", "", "Some **bold** text."]
        .map(String::from)
        .into();
    source.extend((4..=10).map(|n| format!("- item {n}")));
    let mut expected: Vec<String> = (source.iter().enumerate())
        .map(|(index, line)| match index {
            0 => format!("  ⎿  {line}"),
            _ => format!("     {line}").trim_end().to_owned(),
        })
        .collect();
    expected.extend([
        "     … (4 more lines, 14 total, Ctrl+O to expand)".into(),
        String::new(),
    ]);
    assert_eq!(plain.lines().collect::<Vec<_>>(), expected);
    // Without colors, its source.
    let mut ui = Terminal::new(Arc::new(AtomicBool::new(false)), false);
    ui.capture = Some((String::new(), 80));
    ui.tool_result("read", "# Title", Some(&detail), false);
    assert_eq!(ui.captured(), "  ⎿  # Title\n\n");
}

#[test]
fn compact_reads_show_what_was_read_until_expanded() {
    let call = |ui: &mut Terminal, compact: &CompactRead, failed| {
        ui.tool_call(
            "read",
            "~/skills/release-notes/SKILL.md:1-40",
            Some(compact),
        );
        let detail = ToolDetail::Read("~/skills/release-notes/SKILL.md".into());
        match failed {
            false => ui.tool_result("read", "# Release notes", Some(&detail), false),
            true => ui.tool_result("read", "Error: no such file", None, true),
        }
    };
    let lines = |ui: Terminal| {
        let text = crate::agent_cli::text::plain(&ui.captured().replace(FROM, ""));
        text.lines().map(str::to_owned).collect::<Vec<_>>()
    };
    let shown = |full, compact: &CompactRead, failed| {
        let mut ui = Terminal::capture_shown(80, Arc::new(AtomicBool::new(false)), full);
        call(&mut ui, compact, failed);
        lines(ui)
    };
    let skill = CompactRead::Skill("release-notes:1-40".into());
    let expand = " (Ctrl+O to expand)";
    assert_eq!(
        shown(false, &skill, false),
        [
            format!("● [skill](release-notes:1-40){expand}"),
            String::new()
        ]
    );
    assert_eq!(
        shown(true, &skill, false),
        [
            "● read(~/skills/release-notes/SKILL.md:1-40)",
            "  ⎿  Release notes",
            ""
        ]
    );
    let resource = CompactRead::Resource("CLAUDE.md".into());
    assert_eq!(
        shown(false, &resource, true),
        [
            format!("● read resource(CLAUDE.md){expand}"),
            "  ⎿  Error: no such file".into(),
            String::new()
        ]
    );
    // Printed, where nothing expands; the next call's result shows.
    let mut printed = Terminal::new(Arc::new(AtomicBool::new(false)), false);
    printed.capture = Some((String::new(), 80));
    call(&mut printed, &CompactRead::Docs("README.md".into()), false);
    printed.tool_call("read", "a.txt", None);
    printed.tool_result("read", "text", None, false);
    assert_eq!(
        lines(printed),
        [
            "● read docs(README.md)",
            "",
            "● read(a.txt)",
            "  ⎿  text",
            ""
        ]
    );
}

#[test]
fn summaries_and_command_texts_are_labeled_and_cut_until_expanded() {
    let summary: String = (1..=12).map(|n| format!("Point {n}\n")).collect();
    let sent = "<scramjet-command name=\"rs:loop\">\n# Build\n\nGo.\n</scramjet-command>";
    let skill = "<skill name=\"pdf\" location=\"/s/pdf/SKILL.md\">\nReferences are relative to \
                     /s/pdf.\n\nFill forms.\n</skill>\n\nform.pdf";
    let attached = "<file name=\"/p/notes.md\">\nhi\n</file>\nWhat?";
    let shown = |full| {
        let mut ui = Terminal::capture_shown(70, Arc::new(AtomicBool::new(false)), full);
        ui.command_prompt("/rs:loop", sent);
        ui.command_prompt("/skill:pdf form.pdf", skill);
        ui.command_prompt("@notes.md What?", attached);
        ui.compaction_summary(&summary);
        ui.branch_summary("Short");
        let compaction = Compaction {
            tokens_before: 52_600,
            kept_items: 4,
            summary: "Done.".into(),
        };
        ui.compacted(&compaction, Some(AutoCompaction::Threshold));
        ui.compacted(&compaction, None);
        let text = ui.captured();
        let mut plain = String::new();
        let mut escape = Escape::None;
        let marker = |c| [FROM, JOINED, SPACE, style::Band::Prompt.mark()].contains(&c);
        plain.extend(text.chars().filter(|&c| !escape.step(c) && !marker(c)));
        plain
    };
    // The terminal's colors give the box no background, so it has no padding.
    let cut = shown(false);
    let points: String = (1..=10).map(|n| format!("Point {n}\n")).collect();
    assert!(
        cut.starts_with(
            "❯ /rs:loop\n[command] rs:loop, sent as 3 lines (Ctrl+O to expand)\n\n\
                 ❯ /skill:pdf form.pdf\n[skill] pdf, sent as 3 lines (Ctrl+O to expand)\n\n\
                 ❯ @notes.md What?\n… (sent as 4 lines, Ctrl+O to expand)\n\n\
                 [compaction] The earlier conversation is summarized\n\n"
        ),
        "{cut:?}"
    );
    assert!(cut.contains(&format!(
        "{points}… (2 more lines, 12 total, Ctrl+O to expand)\n\n"
    )));
    // A compaction says how large the context was, and why it ran when automatic; the next
    // block comes after a blank line, also after `/compact`.
    assert!(
        cut.ends_with(
            "\n[branch] The branch this conversation came back from is summarized\n\nShort\n\n\
                 [compaction] The context was about 53k tokens; kept the last 4 items\n\
                 Automatic: the context was nearing the model's window.\n\nDone.\n\n\
                 [compaction] The context was about 53k tokens; kept the last 4 items\n\nDone.\n\n"
        ),
        "{cut:?}"
    );
    let whole = shown(true);
    assert!(
        whole.starts_with(
            "❯ /rs:loop\n[command] rs:loop\n\nBuild\n\nGo.\n\n❯ /skill:pdf form.pdf\n\
                 [skill] pdf\n\nReferences are relative to /s/pdf.\n\nFill forms.\n\n\
                 ❯ @notes.md What?\n\n"
        ),
        "{whole:?}"
    );
    assert!(whole.contains(&summary) && !whole.contains("Ctrl+O"));
}

#[test]
fn a_message_box_is_on_its_band_with_padding_a_copy_leaves_out() {
    let mut ui = Terminal::capture_shown(20, Arc::new(AtomicBool::new(false)), true);
    ui.design = Design::Panels;
    let rows = ui.framed(ui.frame("branch"), "\x1b[1m[branch]\x1b[0m Went\n\nThere");
    assert_eq!(
        rows,
        "\x16\x1c\n\x16 \x1d\x1b[1m[branch]\x1b[0m Went\n\x16 \x1d\n\x16 \x1dThere\n\x16\x1c\n"
    );
    let lines = selection::lines(&rows);
    assert!(
        lines
            .iter()
            .all(|line| line.band == Some(style::Band::Message))
    );
    assert_eq!(
        lines
            .iter()
            .map(|line| plain(&line.shown))
            .collect::<Vec<_>>(),
        ["", " [branch] Went", " ", " There", ""]
    );
}

#[test]
fn a_copy_of_a_card_holds_its_call_and_output_without_its_edges_gap_or_sides() {
    let mut ui = Terminal::capture_shown(30, Arc::new(AtomicBool::new(false)), true);
    ui.design = Design::Cards;
    ui.tool_call("bash", "seq 1 2", None);
    ui.tool_result("bash", "1\n2\n", None, false);
    let lines = selection::lines(&ui.captured());
    let rows: Vec<String> = lines.iter().map(|line| plain(&line.shown)).collect();
    assert_eq!(rows[0], format!("╭{}╮", "─".repeat(28)));
    assert_eq!(rows[1], "│ ○  bash seq 1 2            │");
    assert_eq!(rows[2], format!("│{}│", " ".repeat(28)));
    assert_eq!(selection::text(&lines, 0, usize::MAX), "seq 1 2\n1\n2");
}

#[test]
fn each_look_frames_the_harnesss_messages_and_a_copy_holds_their_text_alone() {
    let shown = |design| {
        let mut ui = Terminal::capture_shown(30, Arc::new(AtomicBool::new(false)), true);
        ui.design = design;
        ui.compaction_summary("Kept **this**.");
        let lines = selection::lines(&ui.captured());
        let copy = selection::text(&lines, 0, usize::MAX);
        let rows: Vec<String> = lines.iter().map(|line| plain(&line.shown)).collect();
        (rows, copy)
    };
    let heading = "The earlier conversation";
    // The terminal's colors paint no fills, so tinted cards and ribbons frame it as cards do.
    for design in [Design::Cards, Design::Tinted, Design::Ribbons] {
        let (rows, copy) = shown(design);
        assert_eq!(rows[0], "╭─ compaction ───────────────╮", "{design:?}");
        assert_eq!(rows[1], format!("│ {heading}   │"));
        assert_eq!(rows.last().unwrap(), &format!("╰{}╯", "─".repeat(28)));
        assert_eq!(copy, "The earlier conversation is summarized\n\nKept this.");
    }
    let (rows, copy) = shown(Design::Margin);
    assert_eq!(rows[0], " recap The earlier");
    assert_eq!(copy, "The earlier conversation is summarized\n\nKept this.");
    let (rows, copy) = shown(Design::Timeline);
    assert_eq!(rows[0], "◈ [compaction] The earlier");
    assert_eq!(rows[1], "│ conversation is summarized");
    assert!(copy.starts_with("[compaction] The earlier conversation is"));
    let (rows, _) = shown(Design::Rails);
    assert_eq!(rows[1], "┃ conversation is summarized");
    let (rows, _) = shown(Design::Outline);
    assert_eq!(rows[0], "▸ [compaction] The earlier");
    let (rows, copy) = shown(Design::Mono);
    assert_eq!(
        (rows[0].as_str(), rows[1].as_str()),
        (&*"─".repeat(30), "  [compaction] The earlier")
    );
    assert!(!copy.contains('─'));
    // The classic look keeps Scramjet's box, which these colors do not paint.
    let (rows, _) = shown(Design::Classic);
    assert_eq!(rows[0], "[compaction] The earlier");
}

#[test]
fn commands_and_skills_are_framed_as_scramjet_parses_them() {
    let command = "<scramjet-command name=\"rs:loop\">\n# Build\n\nGo.\n</scramjet-command>\n";
    assert_eq!(
        framed(command),
        Some(Framed {
            label: "command",
            name: "rs:loop",
            body: "# Build\n\nGo."
        })
    );
    let skill = "<skill name=\"pdf\" location=\"/s/SKILL.md\">\nFill.\n</skill>\n\nform.pdf";
    assert_eq!(
        framed(skill),
        Some(Framed {
            label: "skill",
            name: "pdf",
            body: "Fill."
        })
    );
    assert_eq!(framed("<file name=\"a.md\">\nhi\n</file>\nWhat?"), None);
    assert_eq!(framed("<skill>\nno name\n</skill>"), None);
    assert_eq!(framed("plain"), None);
}

#[test]
fn a_commands_instructions_are_shown_when_expanded_and_refusals_always() {
    let body = "<scramjet-command-instructions name=\"rs:read\" for=\"rs:top\">\nRead issue \
42.\n\nThen stop.\n</scramjet-command-instructions>";
    // As a session saved before `get_command` has them.
    let old = "<scramjet-command name=\"rs:edit\">\nEdit\n</scramjet-command>";
    let shown = |full| {
        let mut ui = Terminal::capture_shown(40, Arc::new(AtomicBool::new(false)), full);
        ui.tool_call(GET_COMMAND, "/rs:read 42", None);
        ui.tool_result(GET_COMMAND, body, None, false);
        ui.tool_call(GET_COMMAND, "/rs:edit", None);
        ui.tool_result(GET_COMMAND, old, None, false);
        ui.tool_call(GET_COMMAND, "/rs:nope", None);
        ui.tool_result(GET_COMMAND, "ERROR: unknown command 'rs:nope'.", None, true);
        let text = ui.captured();
        let mut plain = String::new();
        let mut escape = Escape::None;
        let marker = |c| [FROM, JOINED, SPACE].contains(&c);
        plain.extend(text.chars().filter(|&c| !escape.step(c) && !marker(c)));
        plain
    };
    assert_eq!(
        shown(false),
        "● get_command(/rs:read 42)\n  ⎿  … (3 lines, Ctrl+O to expand)\n\n● \
get_command(/rs:edit)\n  ⎿  … (1 line, Ctrl+O to expand)\n\n● get_command(/rs:nope)\n  ⎿  \
ERROR: unknown command 'rs:nope'.\n\n"
    );
    let whole = shown(true);
    assert!(
        whole.starts_with(
            "● get_command(/rs:read 42)\n  ⎿  Read issue 42.\n     \n     Then stop.\n\n● \
get_command(/rs:edit)\n  ⎿  Edit\n\n"
        ),
        "{whole:?}"
    );
}

#[test]
fn a_publications_result_is_shown_whole_with_its_url_and_its_payload_once_expanded() {
    let verified = "Create issue publication verified: https://github.com/o/r/issues/5";
    let payload = "## Title\n\n```\nFix it\n```\n\n## Body\n\n````\nIt **breaks**\x1b[2J.\n## \
Target\n![a](https://x.example/a.png) <!-- hid -->\n```\n````";
    let shown = |full, detail: Option<&ToolDetail>| {
        let mut ui = Terminal::capture_shown(40, Arc::new(AtomicBool::new(false)), full);
        ui.tool_call("create_issue", "Fix it", None);
        ui.tool_result("create_issue", verified, detail, false);
        let text = ui.captured();
        let mut plain = String::new();
        let mut escape = Escape::None;
        let marker = |c| [FROM, JOINED, SPACE].contains(&c);
        plain.extend(text.chars().filter(|&c| !escape.step(c) && !marker(c)));
        plain
    };
    let result = "  ⎿  Create issue publication verified:\n     https://github.com/o/r/issues/5\n";
    assert_eq!(
        shown(false, None),
        format!("● create_issue(Fix it)\n{result}\n")
    );
    let detail = ToolDetail::Publication(payload.into());
    assert_eq!(
        shown(false, Some(&detail)),
        format!(
            "● create_issue(Fix it)\n{result}     … (the issue, 14 lines, Ctrl+O to \
expand)\n\n"
        )
    );
    assert_eq!(
        shown(true, Some(&detail)),
        "● create_issue(Fix it)\n  ⎿  Title\n\n     ```\n       Fix it\n     ```\n\n     \
Body\n\n     ```\n       It **breaks**\\u{1b}[2J.\n       ## Target\n       \
![a](https://x.example/a.png)\n       <!-- hid -->\n       ```\n     ```\n\n     Create issue \
publication verified:\n     https://github.com/o/r/issues/5\n\n"
    );
}

#[test]
fn replies_and_reasoning_on_a_terminal_show_control_characters_as_escapes() {
    let reply = "a\x1b]52;c;aGk=\x07b \x1b[2J\r\n";
    let mut ui = Terminal::capture(40, Arc::new(AtomicBool::new(false)));
    ui.waiting(Purpose::Reply);
    ui.progress(&StreamProgress::Reasoning("think\x1b]0;T\x07\n\n".into()));
    ui.progress(&StreamProgress::Text(reply.into()));
    ui.assistant(reply);
    ui.waiting(Purpose::Reply);
    ui.assistant("only\x1b[2Jfinal");
    let shown = ui.captured();
    assert!(
        !shown.contains('\x07') && !shown.contains('\r'),
        "{shown:?}"
    );
    for escaped in [
        "think\\u{1b}]0;T\\u{7}",
        "a\\u{1b}]52;c;aGk=\\u{7}b \\u{1b}[2J\\r",
        "only\\u{1b}[2Jfinal",
    ] {
        assert!(shown.contains(escaped), "{escaped} in {shown:?}");
    }
}

#[test]
fn a_captured_reply_missing_deltas_is_replaced_by_its_final_text() {
    let mut ui = Terminal::capture(30, Arc::new(AtomicBool::new(false)));
    ui.user_prompt("go");
    ui.waiting(Purpose::Reply);
    ui.progress(&StreamProgress::Text(" of the reply that\nwraps.".into()));
    ui.assistant("The start of the reply that\nwraps.");
    assert_eq!(
        plain(&ui.captured()),
        "\u{11}❯ go\n\n● The start of the reply that\n  wraps.\n\n"
    );
}

#[test]
fn approval_text_shows_hidden_characters() {
    assert_eq!(
        visible("rm -rf ~\r\x1b[2Kecho é\t\u{202e}txt.sh\nls"),
        "rm -rf ~\\r\\u{1b}[2Kecho é\t\\u{202e}txt.sh\nls"
    );
    let answers: Vec<_> = ["y\n", "yes", "a\n", "all", "", "n", "ya"]
        .map(answer)
        .into();
    use Answer::*;
    assert_eq!(
        answers,
        [Allow, Allow, AllowAll, AllowAll, Deny, Deny, Deny]
    );
}
#[test]
fn context_is_shown_as_scramjet_formats_it() {
    assert_eq!(context(52_500, Some(1_050_000)), "53k/1.1M (5.0%)");
    assert_eq!(context(999, Some(2_000)), "999/2.0k (50.0%)");
    assert_eq!(context(9_950, Some(200_000)), "9.9k/200k (5.0%)");
    assert_eq!(context(12_000_000, Some(20_000_000)), "12M/20M (60.0%)");
    assert_eq!(context(53_000, None), "53k");
}
#[test]
fn status_shows_whole_seconds_then_minutes() {
    let shown: Vec<_> = [0, 1, 59, 60, 185].map(elapsed).into();
    assert_eq!(shown, ["", " 1s", " 59s", " 1m 00s", " 3m 05s"]);
    let started = Instant::now() - Duration::from_millis(1500);
    let mut status = Status {
        activity: Some((retrying(2, 3), started)),
        countdown: Some(Duration::from_secs(4)),
        ..Status::default()
    };
    assert_eq!(status.line().unwrap(), "Retrying (2/3) in 3s");
    status.countdown = Some(Duration::from_secs(1));
    assert_eq!(status.line().unwrap(), "Retrying (2/3) in 0s");
    status.activity = Some(("Thinking".into(), started));
    status.countdown = None;
    status.note = Some(("Thinking blocks: hidden", Instant::now()));
    assert_eq!(
        status.line().unwrap(),
        "Thinking 1s · Thinking blocks: hidden"
    );
    status.note = Some(("Thinking blocks: hidden", started - NOTE_TIME));
    assert_eq!(status.line().unwrap(), "Thinking 1s");
}
