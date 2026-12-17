use super::*;
use crate::agent_cli::keys::Mouse;
use crate::agent_cli::keys::tests::keys;
use crate::agent_cli::settings::Delivery;

fn app() -> (App, mpsc::Receiver<Input>) {
    let (inputs, from) = mpsc::channel();
    let (_, wake) = io::pipe().unwrap();
    let sides = Sides {
        root: PathBuf::new(),
        wake,
        threads: Vec::new(),
        started: 0,
    };
    let editor = Editor::new(
        Vec::new(),
        Arc::default(),
        PathBuf::new(),
        Completions::default(),
        Vec::new(),
        false,
    );
    let queue = Arc::new(Mutex::new(Queue::default()));
    (
        App::new(editor, Arc::default(), Arc::default(), inputs, queue, sides),
        from,
    )
}

fn typed(app: &mut App, text: &[u8]) {
    for key in keys(text) {
        app.key(key, false);
    }
}

fn prompts(from: &mpsc::Receiver<Input>) -> Vec<String> {
    (from.try_iter())
        .filter_map(|input| match input {
            Input::Prompt(text) => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn a_message_sent_as_a_turn_finishes_goes_when_the_session_waits() {
    let (mut app, from) = app();
    app.message(ToScreen::Turn(EffortCycle::default()));
    typed(&mut app, b"one\r");
    // The turn took nothing more, and ended before the screen knew.
    app.message(ToScreen::Ended { finished: true });
    typed(&mut app, b"two\r");
    assert_eq!(app.draft.text(), "");
    app.send_waiting();
    assert!(prompts(&from).is_empty());
    app.message(ToScreen::Ready);
    app.send_waiting();
    assert_eq!(prompts(&from), ["one"]);
    // Its turn takes the other.
    assert_eq!(app.queue().messages.take(), ["two"]);
}

#[test]
fn during_a_turn_ctrl_s_and_a_tab_that_completes_nothing_queue_a_follow_up() {
    let (mut app, _from) = app();
    app.editor = Editor::new(
        Vec::new(),
        Arc::default(),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")),
        Completions::default(),
        Vec::new(),
        false,
    );
    app.message(ToScreen::Turn(EffortCycle::default()));
    typed(&mut app, b"one\x13two\t\t");
    // A path is completed first; the next Tab queues it.
    typed(&mut app, b"see Cargo.to\t");
    assert_eq!(app.draft.text(), "see Cargo.toml");
    typed(&mut app, b"\t");
    let follow_ups = app.queue().messages.follow_up(Delivery::All);
    assert_eq!(follow_ups, ["one", "two", "see Cargo.toml"]);
    // Between turns Tab sends nothing.
    app.message(ToScreen::Ended { finished: true });
    typed(&mut app, b"three\t");
    assert_eq!(app.draft.text(), "three");
    assert!(app.queue().messages.is_empty());
}

#[test]
fn a_report_taller_than_the_screen_says_what_is_below_but_not_to_go_back() {
    use crate::agent_cli::report::Tab;
    let (mut app, _from) = app();
    let status = |app: &App| crate::agent_cli::text::plain(&app.dock((100, 30)).0[0].shown);
    // The conversation scrolled up: PgDn or Escape goes back to its end.
    (app.top, app.last) = (Some(Place::START), 12);
    assert!(
        status(&app).ends_with("12 more lines below · PgDn or Esc to go back"),
        "{}",
        status(&app)
    );
    let tab = Tab {
        name: "All".into(),
        summary: "line\n".repeat(60),
        details: String::new(),
    };
    let view = ReportView::new("What's new", "titles", vec![tab], 0, false);
    let (reply, _answer) = mpsc::channel();
    app.message(ToScreen::Dialog(
        Dialog::Report(Box::new(view)),
        reply,
        false,
    ));
    app.preview();
    app.last = 40;
    assert!(
        status(&app).ends_with("40 more lines below"),
        "{}",
        status(&app)
    );
}

#[test]
fn the_bottoms_other_than_pi_keep_all_the_footer_tells_however_narrow() {
    use super::footer::Shown;
    let (mut app, _from) = app();
    app.footer.show(Shown {
        name: Some("Refactor".into()),
        tokens: scramjet::agent::Tokens {
            input: 12_000,
            output: 3_400,
            cache_read: 104_000,
            cost: 0.0531,
            ..Default::default()
        },
        context: Some(176_000),
        window: Some(200_000),
        auto_compact: true,
        rate: Some(52.4),
        model: "gpt-6-luna".into(),
        provider: Some("screens".into()),
        effort: Some("medium".into()),
        sandbox: Some("read-only"),
        autopilot: true,
        looping: None,
        notifier: None,
    });
    app.queue()
        .messages
        .steering
        .push("Use split_whitespace".into());
    for (bottom, width) in [Bottom::Boxed, Bottom::Composer, Bottom::Bar]
        .into_iter()
        .flat_map(|bottom| [100, 60, 36].map(|width| (bottom, width)))
    {
        app.bottom = bottom;
        let (rows, cursor, _) = app.dock((width, 30));
        let text: Vec<String> = rows
            .iter()
            .map(|row| crate::agent_cli::text::plain(&row.shown))
            .collect();
        let all = text.join("\n");
        // Boxed labels its columns, as Gemini CLI's footer, where they fit.
        let modes = match (bottom, width) {
            (Bottom::Boxed, 100) => ["/sandbox", "read-only", "/autopilot"],
            _ => ["sandbox read-only", "autopilot", "autopilot"],
        };
        for told in modes.into_iter().chain([
            "Refactor",
            "52tok/s",
            "176k/200k (88.0%)",
            "$0.053",
            "(screens) gpt-6-luna • medium",
            "Steering: Use split_whitespace",
        ]) {
            assert!(
                all.contains(told),
                "{told} in {bottom:?} at {width}:\n{all}"
            );
        }
        // Cache reads and `auto` inform no decision: they stay in `/usage` and `/status`.
        assert!(!all.contains("R104k") && !all.contains("auto)"), "{all}");
        assert!(
            text.iter()
                .all(|row| crate::agent_cli::text::columns(row) < width),
            "{all}"
        );
        let (row, column) = cursor.unwrap();
        let (edge, prompt, at) = match bottom {
            Bottom::Composer => ("", "› ", 2),
            Bottom::Bar => ("─", "> ", 2),
            _ => ("─", " > ", 3),
        };
        assert!(text[row - 1].starts_with(edge), "{all}");
        assert!(text[row].starts_with(prompt), "{all}");
        assert_eq!(column, at);
    }
}

#[test]
fn the_mouse_in_the_prompt_places_the_cursor_and_selects_its_text_in_every_bottom() {
    for bottom in [Bottom::Pi, Bottom::Boxed, Bottom::Composer, Bottom::Bar] {
        let (mut app, _from) = app();
        app.bottom = bottom;
        typed(&mut app, b"hello world\nsecond line");
        // As drawn: the conversation's rows, then the dock with the prompt's.
        let (dock, _, area) = app.dock((60, 30));
        let area = area.unwrap();
        app.rows = 30 - dock.len();
        app.docked = dock;
        app.area = Some(area);
        let first = app.rows + area.at.0;
        let shown = |app: &App| crate::agent_cli::text::plain(&app.docked[area.at.0].shown);
        assert!(
            shown(&app).contains("hello world"),
            "{bottom:?} {:?} {:?}",
            shown(&app),
            app.draft.text()
        );
        let x = |column: usize| area.at.1 + 2 + column;
        let mouse = |app: &mut App, button, column, row, release| {
            app.mouse(Mouse {
                button,
                column,
                row,
                release,
            })
        };
        let click = |app: &mut App, column, row| {
            mouse(app, LEFT, column, row, false);
            mouse(app, LEFT, column, row, true);
        };
        // A click moves the cursor before the character there, and selects nothing.
        click(&mut app, x(7), first);
        assert!(app.selection.is_none() && app.draft.selected().is_none());
        typed(&mut app, b"Z\x7f");
        assert!(app.draft.selected().is_none(), "{bottom:?}");
        // A second click there takes the word, a third the line.
        click(&mut app, x(7), first);
        click(&mut app, x(7), first);
        assert_eq!(app.draft.selected(), Some("world"), "{bottom:?}");
        click(&mut app, x(7), first);
        assert_eq!(app.draft.selected(), Some("hello world"), "{bottom:?}");
        typed(&mut app, b"\x1b");
        click(&mut app, x(7), first);
        typed(&mut app, b"Z");
        assert_eq!(app.draft.text(), "hello wZorld\nsecond line", "{bottom:?}");
        typed(&mut app, b"\x7f");
        // A drag selects from the place pressed to the one under the pointer, also on the
        // next row, which typing replaces.
        mouse(&mut app, LEFT, x(6), first, false);
        mouse(&mut app, DRAG, x(8), first, false);
        mouse(&mut app, DRAG, x(3), first + 1, false);
        mouse(&mut app, LEFT, x(3), first + 1, true);
        assert_eq!(app.draft.selected(), Some("world\nsec"), "{bottom:?}");
        assert!(app.selection.is_none());
        // Shift+Left takes one less, and typing replaces what is selected.
        typed(&mut app, b"\x1b[1;2D");
        assert_eq!(app.draft.selected(), Some("world\nse"));
        typed(&mut app, b"X");
        assert_eq!(app.draft.text(), "hello Xcond line", "{bottom:?}");
        // A drag past the text's end stops at it; Backspace deletes what it took.
        mouse(&mut app, LEFT, x(6), first, false);
        mouse(&mut app, DRAG, 59, 29, false);
        mouse(&mut app, LEFT, 59, 29, true);
        assert_eq!(app.draft.selected(), Some("Xcond line"), "{bottom:?}");
        typed(&mut app, b"\x7f");
        assert_eq!(app.draft.text(), "hello ", "{bottom:?}");
    }
    // A text dialog's editor likewise.
    let (mut app, _from) = app();
    let (reply, _answer) = mpsc::channel();
    let dialog = Dialog::Text("Key".into(), "one two".into(), Optional::No);
    app.message(ToScreen::Dialog(dialog, reply, false));
    app.preview();
    let (dock, _, area) = app.dock((60, 30));
    let area = area.unwrap();
    app.rows = 30 - dock.len();
    (app.docked, app.area) = (dock, Some(area));
    let row = app.rows + area.at.0;
    for release in [false, true, false, true] {
        app.mouse(Mouse {
            button: LEFT,
            column: area.at.1 + 6,
            row,
            release,
        });
    }
    typed(&mut app, b"X");
    assert_eq!(app.shown_draft().text(), "one X");
    assert_eq!(app.draft.text(), "");
}

#[test]
fn an_approval_is_a_dialog_named_after_its_call_its_rows_and_letters_answering_it() {
    let call = ("bash".to_owned(), "seq 1 30".to_owned());
    let answers = [
        (&b"\r"[..], agent::Answer::Allow),
        (b"y", agent::Answer::Allow),
        (b"\x1b[B\r", agent::Answer::AllowAll),
        (b"A", agent::Answer::AllowAll),
        (b"\x1b[B\x1b[B\r", agent::Answer::Deny),
        (b"n", agent::Answer::Deny),
        (b"\x1b", agent::Answer::Deny),
    ];
    for (typed_keys, expected) in answers {
        let (mut app, _from) = app();
        let (reply, answer) = mpsc::channel();
        let picker = link::approval(Some(&call), "Run in /project");
        app.message(ToScreen::Dialog(
            Dialog::Approve(Box::new(picker)),
            reply,
            false,
        ));
        let rows: Vec<_> = (app.dock((60, 30)).0.iter())
            .map(|line| {
                crate::agent_cli::text::plain(&line.shown)
                    .trim_end()
                    .to_owned()
            })
            .collect();
        for shown in [
            "Allow bash: seq 1 30",
            "→ Allow once (y)",
            "  Deny (n)",
            "Run in /project",
        ] {
            assert!(
                rows.iter().any(|row| row == shown),
                "{shown:?} in {rows:#?}"
            );
        }
        typed(&mut app, b"x");
        assert!(answer.try_recv().is_err(), "x answered");
        typed(&mut app, typed_keys);
        let got = answer.try_recv();
        assert!(
            matches!(got, Ok(Answer::Approved(got)) if got == expected),
            "{typed_keys:?}"
        );
    }
    // Without the call, as when a command's shell line is approved, the question is the title.
    let picker = link::approval(None, "Run in /project");
    let rows = picker.lines((60, 20));
    let plain = |row: &String| crate::agent_cli::text::plain(row).trim_end().to_owned();
    assert_eq!(plain(&rows[1]), "Run in /project");
}

#[test]
fn a_finished_turn_that_ran_calls_says_how_long_it_worked_in_the_outline_look() {
    let (mut app, _from) = app();
    app.design = Design::Outline;
    let turn = |app: &mut App, call: bool, finished: bool| {
        app.message(ToScreen::Turn(EffortCycle::default()));
        if call {
            let call = Event::ToolCall("bash".into(), "make".into(), None);
            app.message(ToScreen::Event(call));
        }
        app.message(ToScreen::Event(Event::Assistant("done".into())));
        app.message(ToScreen::Ended { finished });
    };
    let worked = |app: &mut App| {
        let look = app.look(60);
        app.transcript.render(look, &app.hide_thinking.clone());
        let count = app.transcript.len();
        (0..count)
            .filter(|&line| app.transcript.shown(line).contains("Worked for <1s"))
            .count()
    };
    turn(&mut app, true, true);
    assert_eq!(worked(&mut app), 1);
    // Not after a turn that only replied, nor one stopped.
    turn(&mut app, false, true);
    turn(&mut app, true, false);
    assert_eq!(worked(&mut app), 1);
    turn(&mut app, true, true);
    assert_eq!(worked(&mut app), 2);
}

#[test]
fn a_stopped_turn_puts_what_it_did_not_take_back_in_the_editor() {
    let (mut app, from) = app();
    app.message(ToScreen::Turn(EffortCycle::default()));
    typed(&mut app, b"kept\r");
    app.message(ToScreen::Ended { finished: false });
    assert_eq!(app.draft.text(), "kept");
    app.message(ToScreen::Ready);
    app.send_waiting();
    assert!(prompts(&from).is_empty());
}

#[test]
fn a_list_that_samples_shows_the_sample_after_the_banner_and_stays_there_as_it_changes() {
    let (mut app, _from) = app();
    app.message(ToScreen::Event(Event::UserPrompt("The real prompt".into())));
    let opening = || Opening {
        model: "gpt-6-luna".into(),
        root: "/work/words".into(),
        session: None,
        context: Vec::new(),
        sets: Vec::new(),
        providers: Vec::new(),
        skills: Vec::new(),
        claude_commands: Vec::new(),
        commands: 0,
        agents: 0,
    };
    let list = |sampled: bool| {
        let picker =
            super::super::select::Picker::select("Appearance", 10, 2, 0, None, |_, _| "row".into());
        let picker = match sampled {
            true => picker.sampling(opening()),
            false => picker,
        };
        let (reply, answer) = mpsc::channel();
        std::mem::forget(answer);
        ToScreen::Dialog(Dialog::Pick(Box::new(picker)), reply, false)
    };
    let shows = |app: &mut App, text: &str| {
        let look = app.look(80);
        app.transcript.render(look, &app.hide_thinking.clone());
        (0..app.transcript.len()).any(|line| app.transcript.shown(line).contains(text))
    };
    app.message(list(true));
    app.preview();
    assert!(shows(&mut app, "/work/words"));
    assert!(shows(&mut app, "The words test fails. Fix it."));
    assert!(!shows(&mut app, "The real prompt"));
    assert_eq!(app.top, Some(Place::START));
    // Its status line runs the working animation, as during its running call.
    let status = |app: &App| crate::agent_cli::text::plain(&app.status(80).join("\n"));
    assert!(status(&app).contains("Running"), "{}", status(&app));
    // The next list over it, after a value changed, leaves the sample at its start.
    app.message(list(true));
    app.preview();
    assert_eq!(app.top, Some(Place::START));
    assert!(shows(&mut app, "The words test fails. Fix it."));
    // A list that does not sample gives the conversation back, at its end.
    app.message(list(false));
    app.preview();
    assert!(shows(&mut app, "The real prompt"));
    assert!(!shows(&mut app, "The words test fails. Fix it."));
    assert_eq!(app.top, None);
    assert!(!status(&app).contains("Running"), "{}", status(&app));
}

#[test]
fn notification_hooks_are_told_once_a_reply_or_a_question_has_waited_untouched() {
    let (mut app, _from) = app();
    let start = Instant::now();
    let at = |seconds| start + Duration::from_secs(seconds);
    assert_eq!(app.waited(at(600)), None, "no turn has ended yet");
    app.message(ToScreen::Turn(EffortCycle::default()));
    assert_eq!(app.waited(at(600)), None, "the agent works");
    app.message(ToScreen::Ended { finished: true });
    let ended = Instant::now();
    let after = |seconds| ended + Duration::from_secs(seconds);
    assert_eq!(app.waited(ended), None);
    assert_eq!(app.waited(after(59)), None);
    assert_eq!(app.waited(after(60)), Some(Waits::Input));
    assert_eq!(app.waited(after(120)), None, "told once");

    app.message(ToScreen::Turn(EffortCycle::default()));
    app.activity = Some(Activity::asking());
    let asked = Instant::now();
    assert_eq!(app.waited(asked), None);
    app.touched = asked + Duration::from_secs(4);
    assert_eq!(app.waited(asked + Duration::from_secs(9)), None);
    let answer = app.waited(asked + Duration::from_secs(10));
    assert_eq!(answer, Some(Waits::Answer), "6 s after the last key");
    assert_eq!(
        app.waited(asked + Duration::from_secs(60)),
        None,
        "told once"
    );
    app.touched = asked;
    let (reply, _answer) = mpsc::channel();
    app.message(ToScreen::Dialog(
        Dialog::Press("Next".into(), String::new()),
        reply,
        true,
    ));
    let next = Instant::now();
    assert_eq!(app.waited(next), None);
    let told = app.waited(next + Duration::from_secs(6));
    assert_eq!(
        told,
        Some(Waits::Answer),
        "the next question is told of too"
    );

    app.message(ToScreen::Ended { finished: true });
    let ended = Instant::now();
    app.touched = ended + Duration::from_secs(2);
    assert_eq!(app.waited(ended), None);
    let later = ended + Duration::from_secs(300);
    assert_eq!(app.waited(later), None, "touched since the turn ended");
    app.message(ToScreen::Turn(EffortCycle::default()));
    app.message(ToScreen::Ended { finished: true });
    app.footer.shown.looping = Some("5m".into());
    let ended = Instant::now();
    assert_eq!(app.waited(ended), None);
    let later = ended + Duration::from_secs(300);
    assert_eq!(app.waited(later), None, "/loop sends it again");
}

#[test]
fn a_click_on_an_earlier_sessions_heading_or_alt_o_shows_its_conversation() {
    let (mut app, _from) = app();
    let size = (60, 30);
    app.size = size;
    app.rows = 20;
    app.transcript
        .push(Event::Earlier(Box::new(record::Earlier {
            id: 3,
            open: false,
            heading: "/flow:step one".into(),
            summary: Some("It ran.".into()),
            events: vec![Event::Assistant("Earlier reply.".into())],
        })));
    let rendered = |app: &mut App| {
        let look = app.look(size.0);
        let hide = app.hide_thinking.clone();
        app.transcript.render(look, &hide);
        app.last = app.transcript.len().saturating_sub(app.rows);
        let lines = app.transcript.window(0, usize::MAX);
        let lines: Vec<_> = lines
            .iter()
            .map(|line| crate::agent_cli::text::plain(&line.shown))
            .collect();
        lines.iter().any(|line| line.contains("Earlier reply"))
    };
    assert!(!rendered(&mut app));
    let row = (0..app.transcript.len())
        .find(|&line| app.transcript.heading(line).is_some())
        .unwrap();
    let click = |app: &mut App, column, row| {
        for release in [false, true] {
            app.mouse(Mouse {
                button: LEFT,
                column,
                row,
                release,
            });
        }
    };
    click(&mut app, 5, row);
    assert!(rendered(&mut app) && app.selection.is_none());
    // A click elsewhere changes nothing; one on the heading again closes it.
    click(&mut app, 5, row + 2);
    assert!(rendered(&mut app));
    std::thread::sleep(CLICKS);
    click(&mut app, 5, row);
    assert!(!rendered(&mut app));
    typed(&mut app, b"\x1bo");
    assert!(rendered(&mut app));
    typed(&mut app, b"\x1bo");
    assert!(!rendered(&mut app));
}
