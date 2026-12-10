use super::update_target;

#[test]
fn update_takes_scramjet_1s_options() {
    let target = |arguments: &[&str]| {
        let arguments: Vec<String> = arguments.iter().map(|a| a.to_string()).collect();
        update_target(&arguments)
    };
    let one = |name: &str| Some(Some(name.to_owned()));
    assert_eq!(target(&[]), Some((Some(None), true, false)));
    assert_eq!(target(&["self"]), Some((None, true, false)));
    assert_eq!(target(&["--self"]), Some((None, true, false)));
    assert_eq!(
        target(&["self", "--self", "--force"]),
        Some((None, true, true))
    );
    assert_eq!(target(&["--extensions"]), Some((Some(None), false, false)));
    assert_eq!(
        target(&["--self", "--extensions"]),
        Some((Some(None), true, false))
    );
    assert_eq!(
        target(&["self", "--extensions"]),
        Some((Some(None), true, false))
    );
    assert_eq!(target(&["mach12"]), Some((one("mach12"), false, false)));
    assert_eq!(
        target(&["--extension", "mach12"]),
        Some((one("mach12"), false, false))
    );
    for refused in [
        &["a", "b"][..],
        &["mach12", "--self"],
        &["mach12", "--extensions"],
        &["--extension", "a", "b"],
        &["--extension", "a", "--extensions"],
        &["--extension", "a", "--extension", "b"],
        &["--extension"],
        &["--local"],
    ] {
        assert_eq!(target(refused), None, "{refused:?}");
    }
}
