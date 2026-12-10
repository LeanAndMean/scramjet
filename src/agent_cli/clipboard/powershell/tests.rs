use super::*;

/// A reader answering as the script does: `hello` as text, bytes with a NUL and line breaks
/// as the image, `-1` to `fail`; `stop` ends it, and `wait` answers nothing.
fn scripted() -> io::Result<Reader> {
    let script = "printf '0\\n'; while read -r request; do case $request in \
            text) printf '5\\nhello' ;; image) printf '5\\n\\000\\n\\211P\\r' ;; \
            fail) printf -- '-1\\n' ;; big) printf '11\\n' ;; wait) exec sleep 5 ;; *) exit ;; \
            esac; done";
    Reader::start("sh", &["-c", script], 10)
}

const QUICK: Duration = Duration::from_millis(300);

#[test]
#[cfg_attr(windows, ignore = "runs `sh` scripts as programs")]
fn a_reader_answers_each_request_with_the_bytes_it_sent() {
    let mut reader = scripted().unwrap();
    assert_eq!(reader.ask("text", QUICK).unwrap(), b"hello");
    assert_eq!(reader.ask("image", QUICK).unwrap(), b"\0\n\x89P\r");
    assert_eq!(reader.ask("fail", QUICK), Err(Failure::Failed));
    assert_eq!(reader.ask("text", QUICK).unwrap(), b"hello");
    assert_eq!(
        reader.ask("big", QUICK),
        Err(Failure::Stopped("the clipboard holds too much".to_owned()))
    );
    let mut reader = scripted().unwrap();
    assert_eq!(reader.ask("wait", QUICK), Err(Failure::TimedOut));
    let mut reader = scripted().unwrap();
    assert!(matches!(
        reader.ask("stop", QUICK),
        Err(Failure::Stopped(_))
    ));
}

#[test]
#[cfg_attr(windows, ignore = "runs `sh` scripts as programs")]
fn a_reader_that_stopped_is_started_again_once() {
    let mut slot = Some(scripted().unwrap());
    assert!(slot.as_mut().unwrap().ask("stop", QUICK).is_err());
    assert_eq!(
        read_with(&mut slot, scripted, "text", QUICK).unwrap(),
        b"hello"
    );
    assert!(slot.is_some());
    let mut slot = None;
    let broken = || Reader::start("sh", &["-c", "printf 'no\\n'"], 10);
    let error = read_with(&mut slot, broken, "text", QUICK).unwrap_err();
    assert!(
        error.starts_with("PowerShell stopped: unexpected output"),
        "{error}"
    );
    assert!(slot.is_none());
    let missing = || Reader::start("scramjet-rs-no-such-tool", &[], 10);
    let error = read_with(&mut slot, missing, "text", QUICK).unwrap_err();
    assert!(error.starts_with("cannot start PowerShell: "), "{error}");
    let error = read_with(&mut slot, scripted, "fail", QUICK).unwrap_err();
    assert_eq!(error, "the clipboard could not be read");
    assert!(slot.is_some());
    let error = read_with(&mut slot, scripted, "wait", QUICK).unwrap_err();
    assert_eq!(error, "PowerShell did not answer in time");
    assert!(slot.is_none());
}
