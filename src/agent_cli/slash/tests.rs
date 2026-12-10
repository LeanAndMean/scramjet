use super::*;

#[test]
fn a_path_argument_is_its_first_word_or_quoted() {
    assert_eq!(path_argument(""), None);
    assert_eq!(path_argument("out.html"), Some("out.html"));
    assert_eq!(path_argument("out.jsonl now"), Some("out.jsonl"));
    assert_eq!(path_argument("\"my file.html\" x"), Some("my file.html"));
    assert_eq!(path_argument("'a b.jsonl'"), Some("a b.jsonl"));
    assert_eq!(path_argument("\"open"), None);
    assert_eq!(path_argument("\"\""), None);
}

#[test]
fn builtins_typed_during_a_turn_stop_it_when_they_replace_the_conversation() {
    let stops = |prompt| Builtin::parse(prompt).map(Builtin::interrupts);
    for prompt in [
        "/status",
        "/context",
        "/system-prompt",
        "/export",
        "/export out.jsonl",
        "/hotkeys",
        "/keybindings",
        "/keymap",
        "/release-notes",
        "/changelog",
        "/copy",
        "/rename",
        "/rename  my work ",
        "/model",
        "/model gpt-6-terra",
        "/scoped-models",
        "/login",
        "/logout",
        "/autopilot on",
        "/reload",
    ] {
        assert_eq!(stops(prompt), Some(false), "{prompt}");
    }
    for prompt in [
        "/clear",
        "/import old.jsonl",
        "/compact keep tests",
        "/resume 2",
        "/fork",
        "/branch",
        "/tree",
        "/exit",
    ] {
        assert_eq!(stops(prompt), Some(true), "{prompt}");
    }
    // These go to the model as they are, as before a turn.
    for prompt in [
        "/status now",
        "/context all",
        "/system-prompt all",
        "/hotkeys all",
        "/copy all",
        "/scoped-models luna",
        "/login github",
        "/exit now",
        "/quit now",
        "/reload all",
        "/sessions",
        "/Clear",
        "/rs:loop",
        "clear",
        "!ls",
    ] {
        assert_eq!(stops(prompt), None, "{prompt}");
    }
    assert_eq!(
        Builtin::parse("/rename  my work "),
        Some(Builtin::Rename("my work"))
    );
    assert_eq!(Builtin::parse("/copy"), Some(Builtin::Copy));
    assert_eq!(Builtin::parse("/copy 2"), None);
    // A new session's name, as Claude Code's `/clear [name]` and `/branch [name]` take one.
    assert_eq!(
        Builtin::parse("/clear  next "),
        Some(Builtin::Clear("next"))
    );
    assert_eq!(Builtin::parse("/branch try"), Some(Builtin::Branch("try")));
    assert_eq!(
        Builtin::parse("/effort  high "),
        Some(Builtin::Effort("high"))
    );
    assert_eq!(Builtin::parse("/effort"), Some(Builtin::Effort("")));
    assert_eq!(
        Builtin::parse("/theme pi-light"),
        Some(Builtin::Theme("pi-light"))
    );
    assert_eq!(Builtin::parse("/theme"), Some(Builtin::Theme("")));
}

#[test]
fn other_names_typed_run_the_listed_commands() {
    for (typed, listed) in [
        ("/new", Builtin::Clear("")),
        ("/reset", Builtin::Clear("")),
        ("/new one", Builtin::Clear("one")),
        ("/quit", Builtin::Exit),
        ("/name my work", Builtin::Rename("my work")),
        ("/session", Builtin::Status),
        ("/cost", Builtin::Usage(false)),
        ("/stats", Builtin::Usage(false)),
        ("/config", Builtin::Settings),
        ("/clone", Builtin::Branch("")),
        ("/continue 2", Builtin::Resume("2")),
        ("/help", Builtin::Hotkeys),
        ("/keymap", Builtin::Hotkeys),
        ("/changelog", Builtin::ReleaseNotes),
    ] {
        assert_eq!(Builtin::parse(typed), Some(listed), "{typed}");
    }
    assert_eq!(Builtin::parse("/session now"), None);
}

#[test]
fn token_counts_are_grouped_by_thousands() {
    let counts = [0, 999, 1_000, 15_224, 1_234_567].map(grouped);
    assert_eq!(counts, ["0", "999", "1,000", "15,224", "1,234,567"]);
}

#[test]
fn mcp_reconnect_enable_and_disable_take_a_server_or_all() {
    use McpCommand::*;
    assert_eq!(Builtin::parse("/mcp"), Some(Builtin::Mcp("")));
    assert_eq!(mcp_command(""), Some(List));
    assert_eq!(mcp_command("reconnect"), Some(Reconnect(None)));
    assert_eq!(mcp_command("reconnect all"), Some(Reconnect(None)));
    assert_eq!(
        mcp_command("reconnect  time "),
        Some(Reconnect(Some("time")))
    );
    assert_eq!(mcp_command("enable"), Some(Enable(None)));
    assert_eq!(mcp_command("disable time"), Some(Disable(Some("time"))));
    assert_eq!(mcp_command("disable all"), Some(Disable(None)));
    assert_eq!(mcp_command("reconnect a b"), None);
    assert_eq!(mcp_command("reconnected"), None);
    assert_eq!(mcp_command("login docs"), Some(Login("docs")));
    assert_eq!(mcp_command("logout docs"), Some(Logout("docs")));
    assert_eq!(mcp_command("login"), None);
    assert_eq!(mcp_command("login all"), None);
    assert_eq!(mcp_command("time"), None);
}
