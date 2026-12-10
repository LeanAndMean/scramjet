use super::*;

/// A selection of the tests' own, never the clipboard, named after `case`.
fn name(case: &str) -> String {
    format!("SCRAMJET_RS_TEST_{}_{case}", std::process::id())
}

/// Owns `name(case)` on the X server of `DISPLAY` and offers each target's bytes, in `INCR`
/// pieces of `piece` bytes when longer; an owner that does not `answer` ignores every
/// request. `None` when no X server can be reached, as in a sandbox or a terminal without a
/// display.
fn own(case: &str, offers: &[(&'static str, &[u8])], piece: usize, answer: bool) -> Option<String> {
    let selection = name(case);
    let offers: Vec<_> = (offers.iter())
        .map(|(target, bytes)| (*target, bytes.to_vec()))
        .collect();
    let (ready, owning) = mpsc::channel();
    let name = selection.clone();
    std::thread::spawn(move || {
        let owner = Selection::new(None, &name, Duration::from_secs(5));
        let Ok(owner) = owner.and_then(|owner| owner.own().map(|()| owner)) else {
            let _ = ready.send(false);
            return;
        };
        let _ = ready.send(true);
        if !answer {
            loop {
                std::thread::park();
            }
        }
        let offered = (offers.iter())
            .map(|(target, bytes)| {
                let [atom] = atoms(&owner.connection, [*target])?;
                Ok((atom, atom, bytes.as_slice()))
            })
            .collect::<Result<Vec<_>, Failed>>();
        let _ = owner.serve(&offered.unwrap(), piece);
    });
    match owning.recv() {
        Ok(true) => Some(selection),
        _ => {
            eprintln!("no X server reached: the X11 clipboard is not tested");
            None
        }
    }
}

fn read(selection: &str) -> Selection {
    Selection::new(None, selection, Duration::from_secs(5)).unwrap()
}

#[test]
fn text_is_read_as_utf8_else_latin1_and_long_text_in_pieces() {
    let text = "one\r\ntwo \u{2014} \u{754c}\n";
    let Some(utf8) = own("utf8", &[("UTF8_STRING", text.as_bytes())], 1 << 20, true) else {
        return;
    };
    assert_eq!(read(&utf8).text(1000).unwrap().as_deref(), Some(text));
    let latin1 = own("latin1", &[("STRING", b"caf\xe9\n")], 1 << 20, true).unwrap();
    assert_eq!(
        read(&latin1).text(1000).unwrap().as_deref(),
        Some("caf\u{e9}\n")
    );
    let long: String = (0..100_000).map(|line| format!("{line}\n")).collect();
    let pieces = own(
        "pieces",
        &[("UTF8_STRING", long.as_bytes())],
        64 << 10,
        true,
    )
    .unwrap();
    assert_eq!(read(&pieces).text(1 << 20).unwrap(), Some(long));
}

#[test]
fn text_longer_than_allowed_is_refused_whole_or_in_pieces() {
    let long = [b'a'; 2000];
    let Some(whole) = own("whole", &[("UTF8_STRING", &long)], 1 << 20, true) else {
        return;
    };
    let pieces = own("toolong", &[("UTF8_STRING", &long)], 300, true).unwrap();
    for selection in [whole, pieces] {
        let refused = read(&selection).text(1000).unwrap_err();
        assert_eq!(refused.0, "the clipboard holds more than 1 MB");
        assert_eq!(read(&selection).text(2000).unwrap().unwrap().len(), 2000);
    }
}

#[test]
fn an_image_is_read_in_the_first_type_read_sends_that_the_owner_offers() {
    let offers: [(&str, &[u8]); 3] = [
        ("image/bmp", b"BM"),
        ("image/gif", b"GIF89a"),
        ("image/jpeg", b"\xff\xd8\xff"),
    ];
    let Some(images) = own("image", &offers, 1 << 20, true) else {
        return;
    };
    let image = read(&images).image(1000).unwrap();
    assert_eq!(image, Some((b"\xff\xd8\xff".to_vec(), "jpg")));
    assert_eq!(read(&images).text(1000).unwrap(), None);
    let text = own("noimage", &[("UTF8_STRING", b"text")], 1 << 20, true).unwrap();
    assert_eq!(read(&text).image(1000).unwrap(), None);
}

#[test]
fn nothing_is_read_from_a_selection_nobody_owns_and_a_silent_owner_times_out() {
    let Some(silent) = own("silent", &[("UTF8_STRING", b"text")], 1 << 20, false) else {
        return;
    };
    let unowned = name("unowned");
    assert_eq!(read(&unowned).text(1000).unwrap(), None);
    assert_eq!(read(&unowned).image(1000).unwrap(), None);
    let started = Instant::now();
    let waiting = Selection::new(None, &silent, Duration::from_millis(200)).unwrap();
    assert_eq!(waiting.text(1000).unwrap_err().0, "timed out");
    assert!(started.elapsed() < Duration::from_secs(2));
    let absent = Selection::new(Some(":9999"), "CLIPBOARD", Duration::from_secs(5));
    assert_eq!(absent.err().unwrap().0, "the X server cannot be reached");
}

#[test]
fn a_copy_is_offered_as_text_in_latin1_when_it_fits_until_another_takes_it() {
    let offer = |case: &str, text: &'static str| {
        let selection = name(case);
        let owner = Selection::new(None, &selection, Duration::from_secs(5)).ok()?;
        let (owning, owned) = mpsc::channel();
        let (ending, ended) = mpsc::channel();
        std::thread::spawn(move || {
            let offered = owner.offer(text, || owning.send(()).unwrap());
            let _ = ending.send(offered.map_err(|Failed(why)| why));
        });
        owned.recv().unwrap();
        Some((selection, ended))
    };
    let Some((latin1, _)) = offer("copied", "caf\u{e9}\n") else {
        eprintln!("no X server reached: the X11 clipboard is not tested");
        return;
    };
    let reader = read(&latin1);
    let [utf8, mime, any, string, targets] = atoms(
        &reader.connection,
        [
            "UTF8_STRING",
            "text/plain;charset=utf-8",
            "TEXT",
            "STRING",
            "TARGETS",
        ],
    )
    .unwrap();
    let converted = |target| reader.convert(target, 1000).unwrap();
    for target in [utf8, mime, any] {
        assert_eq!(converted(target).as_deref(), Some("caf\u{e9}\n".as_bytes()));
    }
    assert_eq!(converted(string).as_deref(), Some(&b"caf\xe9\n"[..]));
    let listed = |reader: &Selection| -> Vec<u32> {
        let listed = reader.convert(targets, 1000).unwrap().unwrap();
        (listed.as_chunks().0.iter())
            .map(|atom| u32::from_ne_bytes(*atom))
            .collect()
    };
    assert_eq!(listed(&reader), [targets, utf8, mime, any, string]);
    let (other, ended) = offer("wider", "\u{754c}").unwrap();
    let reader = read(&other);
    assert_eq!(reader.text(1000).unwrap().as_deref(), Some("\u{754c}"));
    assert_eq!(reader.convert(string, 1000).unwrap(), None);
    assert_eq!(listed(&reader), [targets, utf8, mime, any]);
    assert_eq!(ended.try_recv(), Err(mpsc::TryRecvError::Empty));
    let taker = Selection::new(None, &other, Duration::from_secs(5)).unwrap();
    taker.own().unwrap();
    assert_eq!(ended.recv_timeout(Duration::from_secs(5)), Ok(Ok(())));
}

#[test]
fn an_owner_is_started_in_a_session_of_its_own_and_waited_for_until_it_owns() {
    let script = |script: &str| {
        let mut owner = Command::new("sh");
        owner.args(["-c", script]);
        owner
    };
    // Says `ok` only once it has the text, in a session of its own in `/`. macOS's `ps` shows
    // no session's ID: there, the process group's, which `setsid` makes too.
    let session = if cfg!(target_os = "macos") {
        "pgid"
    } else {
        "sid"
    };
    let owning = script(&format!(
        "read -r text; session=$(ps -o {session}= -p $$); \
             [ \"$text\" = copied ] && [ $session = $$ ] && [ \"$(pwd -P)\" = / ] && echo ok; \
             exec sleep 1"
    ));
    assert_eq!(
        start_owner(owning, "copied\n", Duration::from_secs(5)),
        Ok(())
    );
    let refusing = script("cat > /dev/null; echo 'another program kept the clipboard'; exit 1");
    assert_eq!(
        start_owner(refusing, "text", Duration::from_secs(5)).unwrap_err(),
        "another program kept the clipboard"
    );
    let ending = script("exit 1");
    assert_eq!(
        start_owner(ending, "text", Duration::from_secs(5)).unwrap_err(),
        "the clipboard's owner ended"
    );
    let started = Instant::now();
    let silent = script("cat > /dev/null; exec sleep 30");
    assert_eq!(
        start_owner(silent, "text", Duration::from_millis(300)).unwrap_err(),
        "the clipboard's owner did not answer in time"
    );
    assert!(started.elapsed() < Duration::from_secs(5));
    let missing = Command::new("scramjet-rs-no-such-tool");
    let error = start_owner(missing, "text", Duration::from_secs(5)).unwrap_err();
    assert!(
        error.starts_with("cannot start the clipboard's owner: "),
        "{error}"
    );
}
