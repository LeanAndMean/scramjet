use super::*;
use crate::agent_cli::keys::tests::keys;

fn view(name: &str, details: &str) -> ReportView {
    let tab = Tab {
        name: name.to_owned(),
        summary: format!("{name}'s report"),
        details: details.to_owned(),
    };
    ReportView::new(name, "summary", vec![tab], 0, false)
}

#[test]
fn arrows_and_home_and_end_scroll_and_a_link_opens_its_view_in_place() {
    let key = |text: &[u8]| keys(text).remove(0);
    let mut shown = view("Context", "more").linking("s", "system prompt", view("Prompt", ""));
    let hint = style::themed(&shown.lines(100)[0], false);
    assert!(hint.contains("d details · s system prompt · "), "{hint}");
    assert_eq!(shown.key(&key(b"\x1b[A")), Took::Scrolled(-1));
    assert_eq!(shown.key(&key(b"\x1b[B")), Took::Scrolled(1));
    assert_eq!(shown.key(&key(b"\x1b[H")), Took::Scrolled(isize::MIN));
    assert_eq!(shown.key(&key(b"\x1b[F")), Took::Scrolled(isize::MAX));
    assert_eq!(shown.key(&key(b"s")), Took::Moved);
    assert_eq!(shown.report(), "Prompt's report");
    // Without details, d does nothing and is not offered.
    assert_eq!(shown.key(&key(b"d")), Took::Nothing);
    assert_eq!(shown.key(&key(b"s")), Took::Nothing);
    let hint = style::themed(&shown.lines(100)[0], false);
    assert!(
        !hint.contains("details") && !hint.contains("system prompt"),
        "{hint}"
    );
    assert_eq!(shown.key(&key(b"\x1b")), Took::Closed);
}
