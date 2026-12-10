use super::*;
use std::{process::Stdio, sync::mpsc};

/// The scratch compositor the tests may use: never a desktop's, whose seat has one clipboard.
fn compositor() -> Option<PathBuf> {
    let path = std::env::var_os("SCRAMJET_RS_TEST_WAYLAND").map(PathBuf::from);
    if path.is_none() {
        eprintln!("no SCRAMJET_RS_TEST_WAYLAND: the Wayland clipboard is not tested");
    }
    path
}

/// Offers `offers` on `path`'s clipboard from a thread, once it owns it; the receiver says
/// how its offer ended.
fn own(path: &Path, offers: Vec<(&'static str, Vec<u8>)>) -> mpsc::Receiver<Result<(), String>> {
    let (owned, owning) = mpsc::channel();
    let (ended, ending) = mpsc::channel();
    let path = path.to_owned();
    std::thread::spawn(move || {
        let offered = Clipboard::new(&path, Duration::from_secs(5))
            .and_then(|clipboard| clipboard.offer(&offers, || owned.send(()).unwrap()));
        let _ = ended.send(offered.map_err(|Failed(why)| why));
    });
    owning.recv_timeout(Duration::from_secs(5)).unwrap();
    ending
}

fn read(path: &Path) -> Clipboard {
    Clipboard::new(path, Duration::from_secs(5)).unwrap()
}

#[test]
fn the_clipboard_is_read_in_its_types_offered_and_given_up() {
    let Some(path) = compositor() else {
        return;
    };
    let text = "one\r\ntwo \u{2014} \u{754c}\n";
    let first = own(&path, offers(text));
    assert_eq!(read(&path).text(1 << 20).unwrap().as_deref(), Some(text));
    assert_eq!(read(&path).image(1 << 20).unwrap(), None);

    let second = own(&path, offers("caf\u{e9}"));
    assert_eq!(first.recv_timeout(Duration::from_secs(5)).unwrap(), Ok(()));
    let mut latin1 = read(&path);
    let (id, types) = latin1.offered().unwrap().unwrap();
    assert_eq!(types, TEXT);
    assert_eq!(latin1.receive(&id, "STRING", 16).unwrap(), b"caf\xe9");
    assert_eq!(read(&path).text(16).unwrap().as_deref(), Some("caf\u{e9}"));
    let Err(Failed(why)) = read(&path).text(3) else {
        panic!("five bytes read within three");
    };
    assert_eq!(why, "the clipboard holds more than 1 MB");

    let long = "long text, ".repeat(500_000);
    let third = own(&path, offers(&long));
    assert_eq!(second.recv_timeout(Duration::from_secs(5)).unwrap(), Ok(()));
    assert_eq!(read(&path).text(10 << 20).unwrap(), Some(long));

    let images = vec![
        ("text/html", b"<img>".to_vec()),
        ("image/jpeg", b"jpeg".to_vec()),
        ("image/png", b"png".to_vec()),
    ];
    let fourth = own(&path, images);
    assert_eq!(third.recv_timeout(Duration::from_secs(5)).unwrap(), Ok(()));
    let image = read(&path).image(1 << 20).unwrap();
    assert_eq!(image, Some((b"png".to_vec(), "png")));
    assert_eq!(read(&path).text(1 << 20).unwrap(), None);

    // As wl-clipboard reads and writes it, when it is installed.
    let wl = |program: &str, arguments: &[&str]| {
        let mut command = Command::new(program);
        command.args(arguments).env("WAYLAND_DISPLAY", &path);
        command.stdin(Stdio::piped()).stdout(Stdio::piped());
        command.spawn().ok()
    };
    let Some(pasted) = wl("wl-paste", &["--list-types"]) else {
        eprintln!("no wl-paste: the Wayland clipboard is not checked against it");
        return;
    };
    let listed = String::from_utf8(pasted.wait_with_output().unwrap().stdout).unwrap();
    assert_eq!(listed, "text/html\nimage/jpeg\nimage/png\n");
    let fifth = own(&path, offers(text));
    assert_eq!(fourth.recv_timeout(Duration::from_secs(5)).unwrap(), Ok(()));
    let pasted = wl("wl-paste", &["--no-newline"])
        .unwrap()
        .wait_with_output()
        .unwrap();
    assert_eq!(String::from_utf8(pasted.stdout).unwrap(), text);
    let mut copying = wl("wl-copy", &[]).unwrap();
    copying
        .stdin
        .take()
        .unwrap()
        .write_all(b"from wl-copy")
        .unwrap();
    assert!(copying.wait().unwrap().success());
    assert_eq!(fifth.recv_timeout(Duration::from_secs(5)).unwrap(), Ok(()));
    assert_eq!(
        read(&path).text(1 << 20).unwrap().as_deref(),
        Some("from wl-copy")
    );
}
