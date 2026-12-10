#[cfg(unix)]
use super::process::{COMMAND_VARIABLE, left_running, run_command};
use super::process::{OUTPUT_TAIL_BYTES, output_tail};
use super::*;
use std::time::Instant;

fn call(name: &str, arguments: Value) -> Call<'_> {
    Call { name, arguments }
}

#[test]
fn a_refused_edit_names_the_lines_of_its_occurrences() {
    assert_eq!(on_lines(vec![4, 4, 4]), "all on line 4");
    assert_eq!(on_lines(vec![2, 9]), "on lines 2 and 9");
    assert_eq!(on_lines(vec![1, 1, 5, 7]), "on lines 1, 5 and 7");
    assert_eq!(
        on_lines((1..=12).collect()),
        "on lines 1, 2, 3, 4, 5, 6, 7, 8, 9, 10 and 2 more"
    );
}

#[test]
fn edit_requires_unique_non_overlapping_matches() {
    let root = std::env::temp_dir().join(format!("scramjet-agent-edit-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(root.clone());
    std::fs::write(root.join("f.txt"), "alpha beta gamma beta\n").unwrap();
    let cancel = AtomicBool::new(false);
    let run = |edits: Value| {
        call("edit", json!({"path":"f.txt","edits":edits})).run(&root, None, &cancel, &mut |_| {})
    };
    let path = root.join("f.txt").display().to_string();
    assert_eq!(
        run(json!([{"oldText":"beta","newText":"x"}])).unwrap_err(),
        format!(
            "Found 2 occurrences of the text in {path}, all on line 1. The text must be \
unique. Please provide more context to make it unique, or set replaceAll to replace every \
occurrence."
        )
    );
    assert_eq!(
        run(json!([{"oldText":"delta","newText":"x"}])).unwrap_err(),
        format!(
            "Could not find the exact text in {path}. The old text must match exactly \
including all whitespace and newlines."
        )
    );
    std::fs::write(root.join("g.txt"), "x\n  a\n    b\n  c\n").unwrap();
    // Lines matched with their indentation aside take the new text as given, as in Codex.
    let uneven = json!({"path":"g.txt","edits":[{"oldText":"a\nb\nc","newText":"d\ne"}]});
    assert!((call("edit", uneven).run(&root, None, &cancel, &mut |_| {})).is_ok());
    assert_eq!(
        std::fs::read_to_string(root.join("g.txt")).unwrap(),
        "x\n  d\ne\n"
    );
    assert_eq!(
        run(json!([{"oldText":"alpha","newText":"x"},{"oldText":"delta","newText":"x"}]))
            .unwrap_err(),
        format!(
            "Could not find edits[1] in {path}. The oldText must match exactly including \
all whitespace and newlines."
        )
    );
    assert_eq!(
        run(json!([{"oldText":"gamma","newText":"x"},{"oldText":"","newText":"x"}])).unwrap_err(),
        format!("edits[1].oldText must not be empty in {path}.")
    );
    assert_eq!(
        run(json!([{"oldText":"gamma beta","newText":"y"},{"oldText":"alpha beta","newText":"x"},{"oldText":"beta gamma","newText":"y"}])).unwrap_err(),
        format!(
            "edits[1] and edits[2] overlap in {path}. Merge them into one edit or target \
disjoint regions."
        )
    );
    assert_eq!(
        run(json!([{"oldText":"beta","newText":"B","replaceAll":true},{"oldText":"gamma beta","newText":"y"}]))
            .unwrap_err(),
        format!(
            "edits[1] and edits[0] overlap in {path}. Merge them into one edit or target \
disjoint regions."
        )
    );
    let applied =
        run(json!([{"oldText":"gamma","newText":"G"},{"oldText":"alpha","newText":"A"}])).unwrap();
    assert_eq!(applied.text, format!("Applied 2 edit(s) to {path}"));
    assert_eq!(
        std::fs::read_to_string(root.join("f.txt")).unwrap(),
        "A beta G beta\n"
    );
    let applied = run(json!([{"oldText":"beta","newText":"B","replaceAll":true},{"oldText":"G","newText":"g","replace_all":true}]))
        .unwrap();
    assert_eq!(
        applied.text,
        format!("Applied 2 edit(s), 3 replacements, to {path}")
    );
    assert_eq!(
        std::fs::read_to_string(root.join("f.txt")).unwrap(),
        "A B g B\n"
    );
    let written = call("write", json!({"path":"new/g.txt","content":"é\nx\n"}))
        .run(&root, None, &cancel, &mut |_| {})
        .unwrap();
    assert_eq!(
        written.text,
        format!(
            "Wrote 5 bytes to {}",
            crate::os::join(&root, "new/g.txt").display()
        )
    );
    assert_eq!(
        written.detail,
        Some(ToolDetail::Written {
            path: "new/g.txt".into(),
            content: "é\nx\n".into(),
            created: true,
        })
    );
    assert_eq!(
        std::fs::read_to_string(root.join("new/g.txt")).unwrap(),
        "é\nx\n"
    );
    // An empty file, new or over one with other links (both written in place).
    let empty = |path: &str| {
        let run = call("write", json!({"path":path,"content":""}));
        run.run(&root, None, &cancel, &mut |_| {})
            .map(|output| output.text)
    };
    assert!(
        empty("new/__init__.py")
            .unwrap()
            .starts_with("Wrote 0 bytes")
    );
    std::fs::hard_link(root.join("new/g.txt"), root.join("linked.txt")).unwrap();
    assert!(empty("new/g.txt").unwrap().starts_with("Wrote 0 bytes"));
    for path in ["new/__init__.py", "new/g.txt", "linked.txt"] {
        assert_eq!(std::fs::read(root.join(path)).unwrap(), b"", "{path}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn file_tools_with_stores_hidden_refuse_the_processes_files() {
    let root = std::env::temp_dir();
    let hidden = Hidden::current(&[], &Default::default());
    let cancel = AtomicBool::new(false);
    let run = |name: &str, arguments: Value| {
        call(name, arguments).run_read_only(&root, &hidden, false, &cancel)
    };
    let own = format!("/proc/{}", std::process::id());
    let parent = format!("/proc/{}/environ", std::os::unix::process::parent_id());
    for path in [
        "/proc/self/environ",
        "/proc/thread-self/environ",
        &format!("{own}/environ"),
        &parent,
        "/proc/self/root/proc/self/environ",
        "/proc/mounts",
    ] {
        let refused = run("read", json!({"path": path})).unwrap_err();
        assert!(
            refused.contains("in a process's directory of /proc"),
            "{refused}"
        );
    }
    for name in ["ls", "find", "grep"] {
        let arguments = json!({"path": "/proc/self", "pattern": "*"});
        assert!(run(name, arguments).is_err(), "{name}");
    }
    let walked = |path: &str| {
        let metadata = std::fs::symlink_metadata(path).unwrap();
        hidden.is_store(Path::new(path), &metadata)
    };
    assert!(walked("/proc/1") && walked("/proc/self") && !walked("/proc/sys"));
    let cpu = run("read", json!({"path": "/proc/cpuinfo"})).unwrap();
    assert!(cpu.text.contains("processor"));
}

#[test]
fn read_sends_an_image_with_its_text_and_says_why_one_is_left_out() {
    let root = std::env::temp_dir().join(format!("scramjet-agent-image-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(root.clone());
    let png = crate::agent::image::tests::png(3, 2);
    std::fs::write(root.join("shot.png"), &png).unwrap();
    std::fs::write(root.join("bad.jpg"), b"\xff\xd8\xff\xe0 cut short").unwrap();
    let cancel = AtomicBool::new(false);
    let read = |path: &str| {
        call("read", json!({"path":path}))
            .run_read_only(
                &root,
                &Hidden::current(&[], &Default::default()),
                false,
                &cancel,
            )
            .unwrap()
    };
    let shot = read("shot.png");
    assert_eq!(shot.text, "Read image file [image/png]");
    let image = &shot.images[0];
    assert_eq!(image.mime, "image/png");
    let output = shot.sent();
    assert_eq!(
        output[0],
        json!({"type":"input_text","text":"Read image file [image/png]"})
    );
    assert_eq!(output[1]["type"], "input_image");
    assert_eq!(
        output[1]["image_url"],
        format!("data:image/png;base64,{}", image.data)
    );
    assert_eq!(result_text(&output), shot.text);
    assert_eq!(
        (result_images(&output), result_images(&json!("text"))),
        (1, 0)
    );
    let bad = read("bad.jpg");
    assert_eq!(
        (bad.text.as_str(), bad.images.is_empty(), bad.sent()),
        (
            "Read image file [image/jpeg]\n[Image omitted: could not be resized below the \
inline image size limit.]",
            true,
            json!(bad.text),
        )
    );
}

#[test]
fn reads_of_skills_context_files_and_the_readme_are_compact() {
    let root = Path::new("/work/project");
    let compact = |arguments| call("read", arguments).compact(root);
    let home = std::env::home_dir().unwrap();
    let skill = home.join(".agents/skills/release-notes/SKILL.md");
    assert_eq!(
        compact(json!({"path":skill,"offset":5,"limit":10})),
        Some(CompactRead::Skill("release-notes:5-14".into()))
    );
    assert_eq!(
        compact(json!({"path":"SKILL.md"})),
        Some(CompactRead::Skill("project".into()))
    );
    assert_eq!(
        compact(json!({"path":"./CLAUDE.md"})),
        Some(CompactRead::Resource("CLAUDE.md".into()))
    );
    assert_eq!(
        compact(json!({"path":"/work/project/sub/AGENTS.MD"})),
        Some(CompactRead::Resource(
            Path::new("sub").join("AGENTS.MD").display().to_string()
        ))
    );
    assert_eq!(
        compact(json!({"path":home.join("AGENTS.md"),"offset":2})),
        Some(CompactRead::Resource(format!(
            "~{}AGENTS.md:2",
            std::path::MAIN_SEPARATOR
        )))
    );
    assert_eq!(
        compact(json!({"path":"../CLAUDE.md"})),
        Some(CompactRead::Resource(
            crate::os::join(Path::new(""), "/work/CLAUDE.md")
                .display()
                .to_string()
        ))
    );
    let checkout = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (path, shown) in [
        ("README.md", "README.md"),
        ("docs/guide/providers.md", "guide/providers.md"),
    ] {
        let path = crate::os::join(checkout, path);
        assert_eq!(
            compact(json!({ "path": path })),
            Some(CompactRead::Docs(shown.into()))
        );
    }
    for other in [
        "README.md",
        "skill.md",
        "CLAUDE.md.bak",
        "docs/AGENT.md",
        "",
    ] {
        assert_eq!(compact(json!({"path":other})), None, "{other}");
    }
    let write = call("write", json!({"path":"CLAUDE.md","content":""}));
    assert_eq!(write.compact(root), None);
}

#[test]
fn read_takes_a_file_in_pieces_and_refuses_one_that_may_never_end() {
    let root = std::env::temp_dir().join(format!("scramjet-read-pieces-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(root.clone());
    let cancel = AtomicBool::new(false);
    let read = |arguments: Value| call("read", arguments).run(&root, None, &cancel, &mut |_| {});
    // 1999-byte lines of two-byte characters, so that pieces end within characters.
    let line = |n: usize| format!("{n:06}{}\n", "é".repeat(996));
    let text: String = (1..=3000).map(line).collect();
    std::fs::write(root.join("wide.txt"), &text).unwrap();
    let page = read(json!({"path":"wide.txt","offset":2001,"limit":3}))
        .unwrap()
        .text;
    assert_eq!(
        page,
        format!(
            "{}{}{}\n[Showing lines 2001-2003 of 3000. Use offset=2004 to continue.]",
            line(2001),
            line(2002),
            line(2003)
        )
    );
    let first = read(json!({"path":"wide.txt"})).unwrap().text;
    assert!(first.starts_with(&line(1)));
    assert!(
        first.ends_with(
            "\n\n[Showing lines 1-25 of 3000 (50.0KB limit). Use offset=26 to continue.]"
        )
    );
    let mut bad = text.into_bytes();
    bad.extend_from_slice(b"tail\xc3");
    std::fs::write(root.join("bad.txt"), &bad).unwrap();
    let refused = read(json!({"path":"bad.txt","offset":1,"limit":1})).unwrap_err();
    assert!(
        refused.ends_with("bad.txt is not a UTF-8 text file"),
        "{refused}"
    );
    std::fs::write(root.join("empty.txt"), "").unwrap();
    assert_eq!(read(json!({"path":"empty.txt"})).unwrap().text, "");
    std::fs::write(root.join("open.txt"), "a\nb").unwrap();
    assert_eq!(
        read(json!({"path":"open.txt","offset":2})).unwrap().text,
        "b"
    );
    let past = read(json!({"path":"open.txt","offset":3})).unwrap_err();
    assert_eq!(past, "offset 3 is past the end of the file (2 lines)");
    let directory = read(json!({"path":"."})).unwrap_err();
    assert!(
        directory.ends_with(" is a directory; use ls"),
        "{directory}"
    );
    #[cfg(unix)]
    {
        let fifo = root.join("fifo");
        let made = Command::new("mkfifo").arg(&fifo).status().unwrap();
        assert!(made.success());
        for path in [fifo.to_str().unwrap(), "/dev/zero"] {
            let refused = read(json!({"path":path})).unwrap_err();
            assert!(refused.contains("is not a regular file"), "{refused}");
            let edited = call("edit", json!({"path":path,"oldText":"a","newText":"b"}))
                .run(&root, None, &cancel, &mut |_| {})
                .unwrap_err();
            assert!(edited.contains("is not a regular file"), "{edited}");
        }
    }
    cancel.store(true, Ordering::Relaxed);
    let aborted = read(json!({"path":"wide.txt"})).unwrap_err();
    assert_eq!(aborted, "Operation aborted");
}

#[test]
#[cfg(unix)]
fn a_timed_out_command_names_what_still_ran() {
    use super::super::sandbox::{Sandbox, SandboxMode};
    let home = std::env::temp_dir().join(format!("scramjet-tool-hung-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    let root = home.join("project");
    std::fs::create_dir_all(&root).unwrap();
    let hidden = Hidden::under(&home, Vec::new());
    let cancel = AtomicBool::new(false);
    let sandbox = Sandbox {
        mode: SandboxMode::WorkspaceWrite,
        network: false,
        writable: Vec::new(),
    };
    let piped = "{ echo started; sleep 31; } | tail -3";
    let mut ways = vec!["plain", "hidden"];
    if super::super::sandbox::available().is_ok() {
        ways.push("sandboxed");
    }
    for way in ways {
        for (command, expected) in [
            (piped, "sleep 31\ntail -3"),
            ("sleep 32", "sleep 32"),
            ("(sleep 33 &); sleep 34", "sleep 33\nsleep 34"),
        ] {
            let call = call("bash", json!({"command":command,"timeout":1}));
            let output = match way {
                "plain" => call.run(&root, None, &cancel, &mut |_| {}),
                "hidden" => call.run(&root, Some(&hidden), &cancel, &mut |_| {}),
                _ => call.run_in_sandbox(&root, &sandbox, &hidden, &cancel, &mut |_| {}),
            }
            .unwrap();
            assert!(output.failed, "{way}: {}", output.text);
            let (_, listed) = (output.text)
                .split_once("; these still ran and were stopped:\n")
                .unwrap_or_else(|| panic!("{way}: {}", output.text));
            let mut listed: Vec<&str> = listed.lines().collect();
            listed.sort_unstable();
            assert_eq!(listed.join("\n"), expected, "{way}: {}", output.text);
        }
    }
}

#[test]
#[cfg(unix)]
fn a_cut_commands_output_is_saved_whole_to_a_file_it_names() {
    let root = std::env::temp_dir();
    let cancel = AtomicBool::new(false);
    let bash = |command: &str| {
        (call("bash", json!({"command":command})).run(&root, None, &cancel, &mut |_| {}))
            .unwrap()
            .text
    };
    let output = bash("seq 1 5000");
    let note = output.lines().next().unwrap();
    let path = (note.split_once("; all of it is in "))
        .and_then(|(_, path)| path.strip_suffix(']'))
        .unwrap_or_else(|| panic!("{note}"));
    let saved = std::fs::read_to_string(path).unwrap();
    let mode =
        std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(path).unwrap().permissions());
    std::fs::remove_file(path).unwrap();
    let expected: String = (1..=5000).map(|n| format!("{n}\n")).collect();
    assert_eq!((saved, mode & 0o777), (expected, 0o600));
    let long = bash("head -c 60000 /dev/zero | tr '\\0' x");
    let path = (long.split_once("; all of it is in "))
        .and_then(|(_, rest)| rest.split_once(']'))
        .unwrap_or_else(|| panic!("{}", &long[..200]))
        .0;
    assert_eq!(std::fs::metadata(path).unwrap().len(), 60000);
    std::fs::remove_file(path).unwrap();
    assert_eq!(bash("seq 1 2000").lines().count(), 2000);
}

#[test]
fn read_pages_long_files_and_bash_reports_exit_and_tail() {
    if crate::agent::tests::missing("bash") {
        return;
    }
    let root = std::env::temp_dir().join(format!("scramjet-agent-read-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(root.clone());
    let text: String = (1..=3000).map(|n| format!("line {n}\n")).collect();
    std::fs::write(root.join("long.txt"), &text).unwrap();
    let cancel = AtomicBool::new(false);
    let first = call("read", json!({"path":"long.txt"}))
        .run(&root, None, &cancel, &mut |_| {})
        .unwrap()
        .text;
    assert!(first.starts_with("line 1\n") && first.contains("Use offset=2001 to continue"));
    let page = call("read", json!({"path":"long.txt","offset":2999}))
        .run(&root, None, &cancel, &mut |_| {})
        .unwrap()
        .text;
    assert_eq!(page, "line 2999\nline 3000\n");
    let wide = format!("short\n{}\nlast\n", "x".repeat(60_000));
    std::fs::write(root.join("it's wide.txt"), &wide).unwrap();
    let read = |arguments| {
        call("read", arguments)
            .run(&root, None, &cancel, &mut |_| {})
            .unwrap()
            .text
    };
    assert_eq!(
        read(json!({"path":"it's wide.txt"})),
        "short\n\n[Showing lines 1-1 of 3 (50.0KB limit). Use offset=2 to continue.]"
    );
    let stuck = read(json!({"path":"it's wide.txt","offset":2}));
    assert_eq!(
        stuck,
        "[Line 2 is 58.6KB, exceeds 50.0KB limit. Use bash: sed -n '2p' 'it'\\''s wide.txt' \
| head -c 51200]"
    );
    assert!(read_line_too_long(&stuck));
    assert_eq!(read(json!({"path":"it's wide.txt","offset":3})), "last\n");
    assert_eq!(shell_word("~/a/b-c.txt"), "~/a/b-c.txt");
    let summary = |arguments| call("read", arguments).summary();
    assert_eq!(summary(json!({"path":"f"})), "f");
    assert_eq!(summary(json!({"path":"f","offset":40})), "f:40");
    assert_eq!(
        summary(json!({"path":"f","offset":40,"limit":20})),
        "f:40-59"
    );
    assert_eq!(summary(json!({"path":"f","limit":20})), "f:1-20");
    let home = std::env::home_dir().unwrap();
    let home = home.to_str().unwrap();
    assert_eq!(
        summary(json!({"path":format!("{home}/repos/a.rs"),"offset":3,"limit":2})),
        "~/repos/a.rs:3-4"
    );
    assert_eq!(
        summary(json!({"path":format!("{home}x/a.rs")})),
        format!("{home}x/a.rs")
    );
    assert_eq!(call("write", json!({"path":home})).summary(), "~");
    let bash = |command: &str| {
        let output = call("bash", json!({"command":command,"timeout":1}))
            .run(&root, None, &cancel, &mut |_| {})
            .unwrap();
        (output.text, output.failed)
    };
    let (output, failed) = bash("seq 1 5000; echo err >&2; exit 3");
    assert!(output.contains("[Output truncated") && failed);
    let saved = output.split_once("; all of it is in ").unwrap().1;
    std::fs::remove_file(saved.split_once(']').unwrap().0).unwrap();
    assert!(output.ends_with("5000\nerr\n\nCommand exited with code 3"));
    assert!(!output.contains("\n1\n"));
    assert_eq!(bash("echo ok"), ("ok\n".into(), false));
    assert_eq!(bash("true"), ("(no output)".into(), false));
    assert_eq!(bash("false"), ("Command exited with code 1".into(), true));
    let (timed, failed) = bash("echo started; sleep 30");
    assert!(timed.starts_with("started\n\nCommand timed out after ") && failed);
    let limit = |arguments: Value| timeout(&call("bash", arguments));
    assert_eq!(limit(json!({"command":"x"})), Some(BASH_TIMEOUT));
    assert_eq!(limit(json!({"timeout":0})), Some(BASH_TIMEOUT));
    assert_eq!(limit(json!({"timeout":"60"})), Some(BASH_TIMEOUT));
    assert_eq!(
        limit(json!({"timeout":3600})),
        Some(Duration::from_secs(3600))
    );
    assert_eq!(
        limit(json!({"timeout":1.5})),
        Some(Duration::from_millis(1500))
    );
    assert_eq!(limit(json!({"timeout":1e300})), Some(Duration::MAX));
    let mut shown = Vec::new();
    call(
        "bash",
        json!({"command":"echo first; sleep 1; echo second"}),
    )
    .run(&root, None, &cancel, &mut |output| {
        shown.push(output.to_owned())
    })
    .unwrap();
    assert_eq!(shown.first().map(String::as_str), Some("first\n"));
    assert!(shown.len() <= 2, "{shown:?}");
    let long: String = (1..=5000).map(|n| format!("{n}\n")).collect();
    let end = output_tail(long.as_bytes());
    assert!(end.len() <= OUTPUT_TAIL_BYTES && end.ends_with("\n5000\n"));
    assert!(long.contains(&format!("\n{end}")));
    assert_eq!(output_tail(b"partial"), "partial");
    let question = |command: &str| match call("bash", json!({"command":command})).approval(&root) {
        Approval::Ask(question) => question.replace(&root.display().to_string(), "ROOT"),
        Approval::None => panic!("bash runs without approval"),
    };
    assert_eq!(question("make -j4\n"), "Run in ROOT");
    assert_eq!(question("git status"), "Run in ROOT");
    assert_eq!(question("cd x\nmake"), "Run in ROOT");
    assert!(
        call("write", json!({"path":"a/b.txt","content":"hi"}))
            .approval(&root)
            .is_none()
    );
    assert!(
        !call("write", json!({"path":"../escape.txt","content":"x"}))
            .approval(&root)
            .is_none()
    );
    assert!(
        !call("edit", json!({"path":"~/escape.txt","edits":[]}))
            .approval(&root)
            .is_none()
    );
}

#[cfg(unix)]
#[test]
fn writes_through_a_symlink_out_of_the_project_ask_naming_where_it_leads() {
    let base = std::env::temp_dir().join(format!("scramjet-agent-links-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(base.clone());
    let (root, out) = (base.join("project"), base.join("elsewhere"));
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::os::unix::fs::symlink(&out, root.join("away")).unwrap();
    std::os::unix::fs::symlink(root.join("sub"), root.join("here")).unwrap();
    std::os::unix::fs::symlink(out.join("gone/x"), root.join("dangling")).unwrap();
    std::os::unix::fs::symlink(&root, base.join("alias")).unwrap();
    let real = std::fs::canonicalize(&base).unwrap();
    let question =
        |path: &str| match call("write", json!({"path":path,"content":""})).approval(&root) {
            Approval::Ask(question) => Some(
                // macOS's temporary directory is under /var, a link to /private/var.
                (question.replace(&real.display().to_string(), "B"))
                    .replace(&base.display().to_string(), "B"),
            ),
            Approval::None => None,
        };
    assert_eq!(
        question("away/new/f.txt").as_deref(),
        Some(
            "write outside the project: away/new/f.txt (through a symlink to B/elsewhere/new/f.txt)"
        )
    );
    assert_eq!(question("here/f.txt"), None);
    assert_eq!(
        question(&base.join("alias/sub/f").display().to_string()),
        None
    );
    assert_eq!(
        question("dangling").as_deref(),
        Some("write through a symlink that leads nowhere: dangling")
    );
    assert_eq!(
        question("../elsewhere/f").as_deref(),
        Some("write outside the project: ../elsewhere/f")
    );
    assert!(
        call("edit", json!({"path":"sub/f","edits":[]}))
            .approval(&base.join("alias"))
            .is_none()
    );
}

#[test]
fn read_only_search_tools_answer_as_pis_do() {
    let root = std::env::temp_dir().join(format!("scramjet-agent-search-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(root.clone());
    std::fs::create_dir_all(root.join("src/deep")).unwrap();
    std::fs::write(
        root.join("src/a.rs"),
        "fn alpha() {}\n// one\n// two\nfn beta() {}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("src/deep/b.rs"),
        format!("fn Alpha() {{}}\n{}\n", "x".repeat(600)),
    )
    .unwrap();
    std::fs::write(root.join("notes.txt"), "a.b\naxb\n").unwrap();
    std::fs::write(root.join("latin1.txt"), b"caf\xe9 needle\n").unwrap();
    std::fs::write(root.join("near.txt"), "a\nb\nm1\nm2\nc\nd\n").unwrap();
    std::fs::write(
        root.join("huge.min.js"),
        format!("needle{}\n", "x".repeat(5 << 20)),
    )
    .unwrap();
    std::fs::write(root.join(".hidden.rs"), "fn alpha() {}\n").unwrap();
    std::fs::write(root.join(".gitignore"), "ignored.rs\n").unwrap();
    std::fs::write(root.join("ignored.rs"), "").unwrap();
    let cancel = AtomicBool::new(false);
    let run = |name: &str, arguments: Value| {
        call(name, arguments).run_read_only(
            &root,
            &Hidden::current(&[], &Default::default()),
            false,
            &cancel,
        )
    };
    // Shown with the system's separator, as rg and fd show them.
    let text = |name: &str, arguments: Value| {
        let text = run(name, arguments).unwrap().text;
        if cfg!(windows) {
            text.replace('\\', "/")
        } else {
            text
        }
    };
    assert_eq!(
        text("grep", json!({"pattern":"fn alpha","path":"src"})),
        "src/a.rs:1: fn alpha() {}"
    );
    assert_eq!(
        text(
            "grep",
            json!({"pattern":"fn alpha","path":"src","ignoreCase":true,"glob":"**/deep/*"})
        ),
        "src/deep/b.rs:1: fn Alpha() {}"
    );
    assert_eq!(
        text(
            "grep",
            json!({"pattern":"two","path":"src/a.rs","context":1})
        ),
        "src/a.rs-2- // one\nsrc/a.rs:3: // two\nsrc/a.rs-4- fn beta() {}"
    );
    assert_eq!(
        text(
            "grep",
            json!({"pattern":"a.b","literal":true,"path":"notes.txt"})
        ),
        "notes.txt:1: a.b"
    );
    assert_eq!(
        text(
            "grep",
            json!({"pattern":"^fn ","path":"src/a.rs","limit":1})
        ),
        "src/a.rs:1: fn alpha() {}\n\n[1 matches limit reached. Use limit=2 for more, or \
refine pattern]"
    );
    assert_eq!(
        text("grep", json!({"pattern":"alpha","glob":".hidden*"})),
        ".hidden.rs:1: fn alpha() {}"
    );
    assert_eq!(
        text("grep", json!({"pattern":"needle","path":"latin1.txt"})),
        "latin1.txt:1: caf\u{fffd} needle"
    );
    assert_eq!(
        text(
            "grep",
            json!({"pattern":"^m","path":"near.txt","context":2,"limit":1})
        ),
        "near.txt-1- a\nnear.txt-2- b\nnear.txt:3: m1\nnear.txt-4- m2\nnear.txt-5- c\n\n[1 \
matches limit reached. Use limit=2 for more, or refine pattern]"
    );
    assert_eq!(
        text(
            "grep",
            json!({"pattern":"Alpha|xxx","path":"src/deep","limit":1})
        ),
        "src/deep/b.rs:1: fn Alpha() {}\n\n[1 matches limit reached. Use limit=2 for more, or refine \
pattern]"
    );
    assert_eq!(
        text("grep", json!({"pattern":"needle","path":"huge.min.js"})),
        format!(
            "huge.min.js:1: needle{}... [truncated]\n\n[Some lines truncated to 500 chars. \
Use read tool to see full lines]",
            "x".repeat(494)
        )
    );
    let long = text("grep", json!({"pattern":"xxx","path":"src/deep"}));
    assert_eq!(
        long,
        format!(
            "src/deep/b.rs:2: {}... [truncated]\n\n[Some lines truncated to 500 chars. Use read tool \
to see full lines]",
            "x".repeat(500)
        )
    );
    assert_eq!(
        text("grep", json!({"pattern":"nowhere"})),
        "No matches found"
    );
    assert!(
        run("grep", json!({"pattern":"("}))
            .unwrap_err()
            .contains("regex parse error")
    );
    assert_eq!(
        run("grep", json!({"pattern":"x","path":"missing"})).unwrap_err(),
        format!("Path not found: {}", root.join("missing").display())
    );
    let mut found: Vec<String> = text("find", json!({"pattern":"*.rs"}))
        .lines()
        .map(str::to_owned)
        .collect();
    found.sort();
    assert_eq!(found, [".hidden.rs", "src/a.rs", "src/deep/b.rs"]);
    assert_eq!(
        text("find", json!({"pattern":"deep/*.rs","path":"src"})),
        "src/deep/b.rs"
    );
    assert_eq!(
        text("find", json!({"pattern":"*.md"})),
        "No files found matching pattern"
    );
    let limited = text("find", json!({"pattern":"*.rs","limit":1}));
    assert!(
        limited.ends_with("\n\n[1 results limit reached. Use limit=2 for more, or refine pattern]"),
        "{limited}"
    );
    assert_eq!(text("ls", json!({"path":"src"})), "a.rs\ndeep/");
    let shown = |name: &str, arguments: Value| call(name, arguments).summary();
    assert_eq!(shown("grep", json!({"pattern":"x","path":""})), "/x/ in .");
    assert_eq!(shown("find", json!({"pattern":"*.rs"})), "*.rs in .");
    assert_eq!(shown("ls", json!({"path":""})), ".");
    assert_eq!(
        text("ls", json!({"limit":2})),
        ".gitignore\n.hidden.rs\n\n[2 entries limit reached. Use limit=4 for more]"
    );
    assert!(run("write", json!({"path":"x","content":""})).is_err());
    assert!(!root.join("x").exists());
}

#[test]
fn a_search_walking_past_the_stores_leaves_them_out() {
    let home = std::env::temp_dir().join(format!("scramjet-agent-walk-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    std::fs::create_dir_all(home.join("project")).unwrap();
    std::fs::write(home.join(".netrc"), "SECRET-netrc\n").unwrap();
    std::fs::write(home.join(".ssh/id_x"), "SECRET-key\n").unwrap();
    std::fs::write(home.join("project/a.txt"), "SECRET-not\n").unwrap();
    let hidden = Hidden::under(&home, Vec::new());
    let cancel = AtomicBool::new(false);
    let run = |name: &str, arguments: Value| {
        let ran = call(name, arguments).run_read_only(&home, &hidden, false, &cancel);
        ran.unwrap().text.replace('\\', "/")
    };
    assert_eq!(
        run("grep", json!({"pattern":"SECRET"})),
        "project/a.txt:1: SECRET-not"
    );
    assert_eq!(
        run("find", json!({"pattern":"*"})),
        "project/\nproject/a.txt"
    );
}

#[cfg(unix)]
#[test]
fn tools_with_hidden_credentials_keep_out_of_their_stores() {
    let home = std::env::temp_dir().join(format!("scramjet-agent-hiding-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    let root = home.join("project");
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(home.join(".netrc"), "SECRET-netrc\n").unwrap();
    std::os::unix::fs::symlink(home.join(".ssh"), root.join("keys")).unwrap();
    let hidden = Hidden::under(&home, Vec::new());
    let cancel = AtomicBool::new(false);
    let run = |name: &str, arguments: Value| {
        call(name, arguments)
            .run(&root, Some(&hidden), &cancel, &mut |_| {})
            .map(|output| output.text)
    };
    let refused = |path: PathBuf| {
        Err(format!(
            "{}: hidden, as it holds credentials",
            path.display()
        ))
    };
    let netrc = home.join(".netrc");
    let edits = json!([{"oldText":"SECRET","newText":"x"}]);
    assert_eq!(
        run("read", json!({"path":"../.netrc"})),
        refused(netrc.clone())
    );
    assert_eq!(
        run("edit", json!({"path":"../.netrc","edits":edits})),
        refused(netrc)
    );
    let key = root.join("keys/authorized_keys");
    assert_eq!(
        run(
            "write",
            json!({"path":"keys/authorized_keys","content":"k"})
        ),
        refused(key)
    );
    assert_eq!(std::fs::read_dir(home.join(".ssh")).unwrap().count(), 0);
    assert!(run("write", json!({"path":"a.txt","content":"plain\n"})).is_ok());
    assert_eq!(
        run(
            "bash",
            json!({"command":"cat ../.netrc a.txt; echo more >> a.txt"})
        ),
        // Bubblewrap shows an empty file there; Seatbelt can only refuse it.
        Ok(if cfg!(target_os = "macos") {
            "cat: ../.netrc: Operation not permitted\nplain\n".into()
        } else {
            "plain\n".into()
        })
    );
    assert_eq!(
        std::fs::read_to_string(root.join("a.txt")).unwrap(),
        "plain\nmore\n"
    );
    assert_eq!(
        std::fs::read_to_string(home.join(".netrc")).unwrap(),
        "SECRET-netrc\n"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn the_file_tools_find_in_tmp_what_sandboxed_commands_put_there() {
    use super::super::sandbox::{Sandbox, SandboxMode, Scratch};
    let id = std::process::id();
    let root = std::env::temp_dir().join(format!("scramjet-tools-tmp-{id}"));
    let _root = crate::agent::tests::ScratchDir::new(root.clone());
    std::fs::create_dir_all(&root).unwrap();
    let users = std::env::temp_dir().join(format!("scramjet-tools-users-{id}"));
    std::fs::write(&users, "yours\n").unwrap();
    let cancel = AtomicBool::new(false);
    let scratch = std::sync::Arc::new(Scratch::default());
    let hidden = Hidden::current(&[], &Default::default()).scratch(&scratch);
    let text = |sandbox: &Sandbox, name: &str, arguments: Value| {
        let ran =
            call(name, arguments).run_in_sandbox(&root, sandbox, &hidden, &cancel, &mut |_| {});
        ran.map_or_else(|error| error, |output| output.text)
    };
    let read_only = Sandbox {
        mode: SandboxMode::ReadOnly,
        network: false,
        writable: Vec::new(),
    };
    // Even read-only, as its commands can write there.
    let wrote = text(
        &read_only,
        "write",
        json!({"path":"/tmp/s/a.sh","content":"echo ran\n"}),
    );
    assert!(
        wrote.contains("/tmp/s/a.sh") && !wrote.contains("scramjet-tmp"),
        "{wrote}"
    );
    let bash = json!({"command":"sh /tmp/s/a.sh; echo kept > /tmp/s/b.txt"});
    assert_eq!(text(&read_only, "bash", bash).trim(), "ran");
    assert_eq!(
        text(&read_only, "read", json!({"path":"/tmp/s/b.txt"})),
        "kept\n"
    );
    let edits = json!([{"oldText":"kept","newText":"edited"}]);
    let edited = text(
        &read_only,
        "edit",
        json!({"path":"/tmp/s/b.txt","edits":edits}),
    );
    assert!(!edited.contains("scramjet-tmp"), "{edited}");
    let bash = json!({"command":"cat /tmp/s/b.txt"});
    assert_eq!(text(&read_only, "bash", bash).trim(), "edited");
    let found = text(
        &read_only,
        "find",
        json!({"pattern":"*.txt","path":"/tmp/s"}),
    );
    assert_eq!(found.trim(), "/tmp/s/b.txt");
    let grepped = text(
        &read_only,
        "grep",
        json!({"pattern":"edited","path":"/tmp/s"}),
    );
    assert!(
        grepped.contains("b.txt") && !grepped.contains("scramjet-tmp"),
        "{grepped}"
    );
    // What it does not hold is read from the user's /tmp, as before.
    let path = users.to_string_lossy();
    assert_eq!(text(&read_only, "read", json!({"path":path})), "yours\n");
    // The project under /tmp is the project's, written in place.
    let writer = Sandbox {
        mode: SandboxMode::WorkspaceWrite,
        ..read_only
    };
    let path = root.join("p.txt").to_string_lossy().into_owned();
    text(&writer, "write", json!({"path":path,"content":"project\n"}));
    assert_eq!(
        std::fs::read_to_string(root.join("p.txt")).unwrap(),
        "project\n"
    );
    let listed = text(&writer, "ls", json!({"path":"/tmp"}));
    assert!(listed.lines().any(|line| line == "s/"), "{listed}");
    std::fs::remove_file(&users).unwrap();
}

#[cfg(unix)]
#[test]
fn a_symlink_swapped_in_alongside_never_leads_a_tool_into_a_store() {
    use super::super::sandbox::{Sandbox, SandboxMode};
    let home = std::env::temp_dir().join(format!("scramjet-tool-swap-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    let root = home.join("project");
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(home.join(".netrc"), "SECRET-netrc\n").unwrap();
    let hidden = Hidden::under(&home, Vec::new());
    let cancel = AtomicBool::new(false);
    let sandbox = Sandbox {
        mode: SandboxMode::WorkspaceWrite,
        network: true,
        writable: Vec::new(),
    };
    let done = AtomicBool::new(false);
    let mut shown = Vec::new();
    std::thread::scope(|scope| {
        // As a bash call running alongside would: the checked file, then a symlink to a
        // store, each renamed into place.
        scope.spawn(|| {
            let (file, link) = (root.join("file"), root.join("link"));
            while !done.load(Ordering::Relaxed) {
                std::os::unix::fs::symlink(home.join(".netrc"), &link).unwrap();
                std::fs::rename(&link, root.join("a.txt")).unwrap();
                std::fs::write(&file, "plain\n").unwrap();
                std::fs::rename(&file, root.join("a.txt")).unwrap();
            }
        });
        let edits = json!([{"oldText":"plain","newText":"PLAIN"}]);
        for round in 0..3000 {
            let (name, arguments) = match round % 3 {
                0 => ("read", json!({"path":"a.txt"})),
                1 => ("edit", json!({"path":"a.txt","edits":edits})),
                _ => ("write", json!({"path":"a.txt","content":"x\n"})),
            };
            let call = call(name, arguments);
            let output = match round % 2 {
                0 => call.run(&root, Some(&hidden), &cancel, &mut |_| {}),
                _ => call.run_in_sandbox(&root, &sandbox, &hidden, &cancel, &mut |_| {}),
            };
            shown.push(output.map_or_else(|error| error, |output| output.text));
        }
        done.store(true, Ordering::Relaxed);
    });
    // Every call of the race may meet the symlink (arm64's runners did): the tools read the
    // file once nothing swaps it.
    std::fs::write(root.join("a.txt"), "plain\n").unwrap();
    let read = call("read", json!({"path":"a.txt"}));
    let calm = read
        .run(&root, Some(&hidden), &cancel, &mut |_| {})
        .unwrap();
    assert_eq!(calm.text, "plain\n");
    let leaked = shown.iter().find(|text| text.contains("SECRET"));
    assert!(leaked.is_none(), "{leaked:?}");
    assert_eq!(
        std::fs::read_to_string(home.join(".netrc")).unwrap(),
        "SECRET-netrc\n"
    );
}

#[cfg(unix)]
#[test]
fn a_write_through_a_swapped_in_symlink_makes_nothing_in_a_store() {
    let home = std::env::temp_dir().join(format!("scramjet-put-dirs-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    let root = home.join("project");
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    std::fs::create_dir_all(&root).unwrap();
    let hidden = Hidden::under(&home, Vec::new());
    super::put(&root.join("new/deeper/a.txt"), "made\n", Some(&hidden)).unwrap();
    assert_eq!(
        std::fs::read_to_string(root.join("new/deeper/a.txt")).unwrap(),
        "made\n"
    );
    // As if swapped in after the path was checked.
    std::os::unix::fs::symlink(home.join(".ssh"), root.join("link")).unwrap();
    let error =
        super::put(&root.join("link/authorized_keys/x"), "key\n", Some(&hidden)).unwrap_err();
    assert!(error.contains("hidden, as it holds credentials"), "{error}");
    assert_eq!(std::fs::read_dir(home.join(".ssh")).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn a_file_written_again_is_replaced_whole_with_its_mode_group_and_links() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let home = std::env::temp_dir().join(format!("scramjet-put-whole-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    let root = home.join("project");
    std::fs::create_dir_all(&root).unwrap();
    // Another of the user's groups, where the system lets the file take one.
    let groups = std::process::Command::new("id").arg("-G").output().unwrap();
    let groups = String::from_utf8(groups.stdout).unwrap();
    let other_groups: Vec<_> = groups.split_whitespace().skip(1).collect();
    let shown = Hidden::under(&home, Vec::new());
    for hidden in [None, Some(&shown)] {
        let put = |name: &str, content: &str| super::put(&root.join(name), content, hidden);
        let file = root.join("a.txt");
        std::fs::write(&file, "old\n").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o751)).unwrap();
        for group in &other_groups {
            let changed = std::process::Command::new("chgrp")
                .args([group, file.to_str().unwrap()])
                .stderr(std::process::Stdio::null())
                .status();
            if changed.unwrap().success() {
                break;
            }
        }
        let before = std::fs::metadata(&file).unwrap();
        put("a.txt", "new\n").unwrap();
        let after = std::fs::metadata(&file).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new\n");
        assert_ne!(after.ino(), before.ino(), "replaced, not cut");
        assert_eq!(after.mode() & 0o7777, 0o751);
        assert_eq!(after.gid(), before.gid());
        // A symlink stays one, its file replaced.
        std::os::unix::fs::symlink("a.txt", root.join("link.txt")).unwrap();
        put("link.txt", "linked\n").unwrap();
        assert!(root.join("link.txt").is_symlink());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "linked\n");
        // A file with another name is written in place, so that both names see it.
        std::fs::hard_link(&file, root.join("b.txt")).unwrap();
        put("b.txt", "both\n").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "both\n");
        // A directory that takes no new file still lets its files be written.
        let mode = |mode| std::fs::Permissions::from_mode(mode);
        std::fs::create_dir(root.join("shut")).unwrap();
        std::fs::write(root.join("shut/c.txt"), "old\n").unwrap();
        std::fs::set_permissions(root.join("shut"), mode(0o555)).unwrap();
        put("shut/c.txt", "new\n").unwrap();
        std::fs::set_permissions(root.join("shut"), mode(0o755)).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("shut/c.txt")).unwrap(),
            "new\n"
        );
        // A file that may not be written stays so.
        std::fs::set_permissions(&file, mode(0o444)).unwrap();
        let error = put("a.txt", "refused\n").unwrap_err();
        assert!(error.contains("Permission denied"), "{error}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "both\n");
        let names: Vec<_> = std::fs::read_dir(&root)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 4, "{names:?}");
        std::fs::remove_dir_all(&root).unwrap();
        std::fs::create_dir(&root).unwrap();
    }
}

/// Runs in a mount namespace of its own, where `SCRAMJET_TEST_FULL_DIR` is a tmpfs that this
/// test fills; outside, it starts itself there, and passes where that cannot be done.
#[cfg(unix)]
#[test]
fn on_a_full_disk_write_and_edit_fail_leaving_the_file_whole() {
    const NAME: &str =
        "agent::tools::tests::on_a_full_disk_write_and_edit_fail_leaving_the_file_whole";
    let Some(directory) = std::env::var_os("SCRAMJET_TEST_FULL_DIR") else {
        let scratch =
            std::env::temp_dir().join(format!("scramjet-put-full-{}", std::process::id()));
        let _scratch = crate::agent::tests::ScratchDir::new(scratch.clone());
        let script = r#"mount -t tmpfs -o size=64k tmpfs "$1" || exit 77
                SCRAMJET_TEST_FULL_DIR="$1" exec "$2" --exact "$3" --nocapture"#;
        let status = std::process::Command::new("unshare")
            .args(["-r", "-m", "sh", "-c", script, "sh"])
            .arg(&scratch)
            .arg(std::env::current_exe().unwrap())
            .arg(NAME)
            .status();
        match status.map(|status| status.code()) {
            Ok(Some(0)) => {}
            Ok(Some(101)) => panic!("the test failed on a full tmpfs"),
            other => eprintln!("skipped: no tmpfs of its own ({other:?})"),
        }
        return;
    };
    let root = PathBuf::from(directory);
    let original = "line\n".repeat(400);
    std::fs::write(root.join("a.txt"), &original).unwrap();
    // A file with another name is written in place, so it must find room before cutting.
    std::fs::write(root.join("b.txt"), &original).unwrap();
    std::fs::hard_link(root.join("b.txt"), root.join("c.txt")).unwrap();
    let mut fill = std::fs::File::create(root.join("fill")).unwrap();
    while std::io::Write::write_all(&mut fill, &[0; 512]).is_ok() {}
    let shown = Hidden::under(&root, Vec::new());
    let cancel = AtomicBool::new(false);
    let longer = "longer line\n".repeat(400);
    let edits = json!([{"oldText": original.clone(), "newText": longer.clone()}]);
    for hidden in [None, Some(&shown)] {
        for path in ["a.txt", "b.txt"] {
            for (name, arguments) in [
                ("write", json!({"path": path, "content": longer})),
                ("edit", json!({"path": path, "edits": edits})),
            ] {
                let run = call(name, arguments).run(&root, hidden, &cancel, &mut |_| {});
                let error = run.map(|output| output.text).unwrap_err();
                assert!(error.contains("No space left on device"), "{name}: {error}");
                let now = std::fs::read_to_string(root.join(path)).unwrap();
                assert!(now == original, "{name} {path}");
                assert_eq!(std::fs::read_dir(&root).unwrap().count(), 4, "{name}");
            }
        }
    }
    drop(fill);
    std::fs::remove_file(root.join("fill")).unwrap();
    for path in ["a.txt", "b.txt"] {
        let run = call("write", json!({"path": path, "content": longer}));
        run.run(&root, Some(&shown), &cancel, &mut |_| {}).unwrap();
    }
    assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), longer);
    assert_eq!(std::fs::read_to_string(root.join("c.txt")).unwrap(), longer);
}

#[test]
#[cfg_attr(windows, ignore = "needs the sandbox, which Windows lacks")]
fn a_cancelled_command_with_hidden_credentials_stops_with_everything_it_started() {
    let marker = format!("{}.{}", 400 + std::process::id() % 100, std::process::id());
    let cancel = AtomicBool::new(false);
    let started = Instant::now();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_millis(300));
            cancel.store(true, Ordering::Relaxed);
        });
        let command = format!("sleep {marker} & sleep {marker}");
        let output = call("bash", json!({"command": command}))
            .run(
                Path::new("/"),
                Some(&Hidden::default()),
                &cancel,
                &mut |_| {},
            )
            .unwrap();
        assert!(
            output.text.contains("cancelled by the user"),
            "{}",
            output.text
        );
    });
    assert!(started.elapsed() < Duration::from_secs(5));
    std::thread::sleep(Duration::from_millis(200));
    let left = Command::new("pgrep")
        .args(["-f", &format!("sleep {marker}")])
        .output()
        .unwrap();
    assert!(
        left.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&left.stdout)
    );
}

#[cfg(unix)]
#[test]
fn a_loop_a_command_leaves_running_can_be_found_and_stopped() {
    let root = std::env::temp_dir().join(format!("scramjet-agent-left-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(root.clone());
    let cancel = AtomicBool::new(false);
    let bash = |command: &str| {
        call("bash", json!({"command": command}))
            .run(&root, None, &cancel, &mut |_| {})
            .unwrap()
            .text
    };
    let name = format!("scramjet-bash-{}-", std::process::id());
    let (first, second) = (bash("echo $0"), bash("echo $0"));
    assert!(
        first.starts_with(&name) && second.starts_with(&name),
        "{first}"
    );
    assert_ne!(first, second);
    assert_eq!(bash("sleep 0.1 & wait; echo done"), "done\n");
    let text = bash("while true; do sleep 0.05; done >/dev/null 2>&1 & echo started");
    let group = text
        .split("`kill -- -")
        .nth(1)
        .and_then(|rest| rest.split('`').next())
        .expect(&text)
        .to_owned();
    assert!(
        text.starts_with(&format!(
            "started\n\nProcesses it started still run in its process group {group}; \
                 `kill -- -{group}` stops them all:\n"
        )),
        "{text}"
    );
    let shell = text.lines().find(|line| line.contains(&name)).expect(&text);
    let named = shell.rsplit(' ').next().unwrap().to_owned();
    assert!(named.starts_with(&name) && named != first.trim(), "{text}");
    let killed = Command::new("pkill")
        .args(["-f", &format!("{named}$")])
        .status()
        .unwrap();
    assert!(killed.success(), "{text}");
    let gone = (0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(20));
        left_running(group.parse().unwrap()).is_none()
    });
    // Once its group is gone, its id may be another process's.
    if !gone {
        crate::os::kill_group(group.parse().unwrap());
    }
    assert!(gone, "{text}");
    let hidden = call(
        "bash",
        json!({"command": "sleep 30 >/dev/null 2>&1 & echo started"}),
    )
    .run(&root, Some(&Hidden::default()), &cancel, &mut |_| {})
    .unwrap()
    .text;
    let group = hidden.split("`kill -- -").nth(1).expect(&hidden);
    let group: u32 = group.split('`').next().unwrap().parse().unwrap();
    crate::os::kill_group(group);
    assert!(
        hidden.lines().any(|line| line.ends_with(" sleep 30")),
        "{hidden}"
    );
}

#[cfg(unix)]
#[test]
fn a_command_killing_processes_by_its_own_text_goes_on() {
    let root = std::env::temp_dir().join(format!("scramjet-agent-pkill-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(root.clone());
    let marker = format!("{}.{}", 500 + std::process::id() % 100, std::process::id());
    let command = format!(
        "sleep {marker} & sleep 0.2; pkill -f 'sleep {marker}'; wait; \
             echo \"after ${{{COMMAND_VARIABLE}-unset}} $(env | grep -c {COMMAND_VARIABLE})\"; \
             exit 3"
    );
    let cancel = AtomicBool::new(false);
    let expected = "after unset 0\n\nCommand exited with code 3";
    // macOS's bash 3.2 says when a job is killed.
    let shown = |text: &str| {
        (text.lines())
            .filter(|line| !line.contains(" Terminated: 15 "))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let plain = run_command(&root, &command, None, &cancel, &mut |_| {}).unwrap();
    assert_eq!(shown(&plain.tool_output().text), expected);
    let hidden = call("bash", json!({"command": command}))
        .run(&root, Some(&Hidden::default()), &cancel, &mut |_| {})
        .unwrap();
    assert_eq!(shown(&hidden.text), expected);
    let mut outside = Command::new("sleep")
        .arg(format!("2{marker}"))
        .spawn()
        .unwrap();
    // Seatbelt lists no process, as Codex's: `pkill` fails there, and `kill $!` is the way.
    let own = match cfg!(target_os = "macos") {
        true => command.replace(&format!("pkill -f 'sleep {marker}'"), "kill $!"),
        false => command.clone(),
    };
    let listed = format!("pgrep -f 'sleep 2{marker}' >/dev/null 2>&1 && echo listed\n{own}");
    let sandboxed = run_sandboxed(
        &root,
        &listed,
        &Hidden::default(),
        false,
        None,
        &cancel,
        &mut |_| {},
    );
    outside.kill().unwrap();
    outside.wait().unwrap();
    assert_eq!(shown(&sandboxed.unwrap().tool_output().text), expected);
}

#[cfg(target_os = "linux")]
#[test]
fn commands_run_in_a_session_of_their_own_without_the_terminal() {
    let root = std::env::temp_dir().join(format!("scramjet-agent-session-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(root.clone());
    let ours = rustix::process::getsid(None).unwrap().as_raw_nonzero();
    let command = "cut -d' ' -f6 /proc/$$/stat; : 2>/dev/null </dev/tty || echo none";
    let cancel = AtomicBool::new(false);
    let plain = run_command(&root, command, None, &cancel, &mut |_| {}).unwrap();
    let hidden = call("bash", json!({"command": command}))
        .run(&root, Some(&Hidden::default()), &cancel, &mut |_| {})
        .unwrap();
    for text in [plain.tool_output().text, hidden.text] {
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2, "{text}");
        assert_ne!(lines[0], ours.to_string(), "{text}");
        assert_eq!(lines[1], "none", "{text}");
    }
}

#[cfg(unix)]
#[test]
fn found_paths_show_from_the_working_directory_or_whole() {
    let root = Path::new("/w/project");
    assert_eq!(shown(root, Path::new("/w/project/src/a.rs")), "src/a.rs");
    assert_eq!(shown(root, Path::new("/w/other/a.rs")), "/w/other/a.rs");
    assert_eq!(shown(root, root), "/w/project");
}

#[cfg(unix)]
#[test]
fn subagent_tools_do_not_show_credential_stores() {
    let home = std::env::temp_dir().join(format!("scramjet-agent-hidden-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(home.clone());
    let root = home.join("project");
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(home.join(".netrc"), "SECRET-netrc\n").unwrap();
    std::fs::write(home.join(".ssh/id_x"), "SECRET-key\n").unwrap();
    std::fs::write(root.join("a.txt"), "plain SECRET-not\n").unwrap();
    std::os::unix::fs::symlink(home.join(".netrc"), root.join("link")).unwrap();
    std::fs::hard_link(home.join(".netrc"), root.join("hard")).unwrap();
    std::fs::create_dir_all(home.join("other")).unwrap();
    std::fs::write(home.join("other/f.txt"), "needle\n").unwrap();
    std::os::unix::fs::symlink(home.join("other"), root.join("abs")).unwrap();
    std::fs::create_dir_all(home.join("agent")).unwrap();
    std::fs::write(home.join("agent/auth.json"), "SECRET-auth\n").unwrap();
    let hidden = Hidden::under(&home, vec![home.join("agent/auth.json")]);
    let cancel = AtomicBool::new(false);
    let run = |name: &str, arguments: Value| {
        call(name, arguments)
            .run_read_only(&root, &hidden, false, &cancel)
            .map(|output| output.text)
    };
    let refused = |path: &str| format!("{path}: hidden, as it holds credentials");
    for (name, path, shown) in [
        ("read", "../.netrc", home.join(".netrc")),
        ("read", "link", root.join("link")),
        ("read", "../agent/auth.json", home.join("agent/auth.json")),
        ("ls", "~/../../..", PathBuf::from("/")),
        ("ls", "../.ssh", home.join(".ssh")),
        ("grep", "../.ssh/id_x", home.join(".ssh/id_x")),
        ("find", "../.ssh", home.join(".ssh")),
    ] {
        let result = run(name, json!({"path": path, "pattern": "*"}));
        match path {
            "~/../../.." => assert!(result.is_ok(), "{result:?}"),
            _ => assert_eq!(result, Err(refused(&shown.display().to_string()))),
        }
    }
    assert_eq!(
        run("grep", json!({"pattern":"SECRET","path":".."})),
        Ok("a.txt:1: plain SECRET-not".into())
    );
    assert_eq!(
        run("grep", json!({"pattern":"nowhere","path":".."})),
        Ok("No matches found".into())
    );
    assert_eq!(
        run("find", json!({"pattern":"id_*","path":".."})),
        Ok("No files found matching pattern".into())
    );
    assert_eq!(
        run("grep", json!({"pattern":"needle","path":"abs"})),
        Ok("abs/f.txt:1: needle".into())
    );
    assert_eq!(
        run("find", json!({"pattern":"*.txt","path":"abs"})),
        Ok("abs/f.txt".into())
    );
    let shown = run(
        "bash",
        json!({"command":"cat ../.netrc link ../.ssh/id_x ../agent/auth.json; ls -A ../.ssh"}),
    )
    .unwrap();
    assert!(!shown.contains("SECRET"), "{shown}");
    let alias = std::path::Path::new("/mnt/wslg/distro").join(home.strip_prefix("/").unwrap());
    if alias.is_dir() {
        for (name, path) in [("read", ".netrc"), ("read", ".ssh/id_x"), ("ls", ".ssh")] {
            let path = alias.join(path).display().to_string();
            assert_eq!(run(name, json!({ "path": path })), Err(refused(&path)));
        }
        let alias = alias.display().to_string();
        let command = format!("cat {alias}/.netrc {alias}/.ssh/id_x; ls {alias}/.ssh");
        let shown = run("bash", json!({ "command": command })).unwrap();
        assert!(
            !shown.contains("SECRET") && !shown.contains("id_x\n"),
            "{shown}"
        );
        let searched = format!(
            "{:?}",
            run("grep", json!({"pattern":"SECRET","path":alias}))
        );
        let stores = ["SECRET-netrc", "SECRET-key", "SECRET-auth"];
        assert!(
            !stores.iter().any(|store| searched.contains(store)),
            "{searched}"
        );
    }
}

#[test]
fn paths_starting_with_a_tilde_are_in_the_home_directory() {
    let home = std::env::home_dir().unwrap();
    let root = Path::new("/project");
    assert_eq!(resolve(root, "~/a/../b.txt"), home.join("b.txt"));
    assert_eq!(resolve(root, "~"), home);
    assert_eq!(resolve(root, "~other/x"), root.join("~other/x"));
    assert_eq!(resolve(root, "x/~/y"), root.join("x/~/y"));
}

#[test]
fn edit_keeps_line_endings_and_replaces_only_what_a_loose_match_covers() {
    let root =
        std::env::temp_dir().join(format!("scramjet-agent-edit-loose-{}", std::process::id()));
    let _scratch = crate::agent::tests::ScratchDir::new(root.clone());
    let cancel = AtomicBool::new(false);
    let file = root.join("f.txt");
    let path = file.display().to_string();
    let run = |arguments: Value| call("edit", arguments).run(&root, None, &cancel, &mut |_| {});

    std::fs::write(&file, "\u{feff}one\r\ntwo\nthree\r\n").unwrap();
    let output = run(json!({"path":"f.txt","edits":[
        {"oldText":"one\ntwo","newText":"uno\ndos"},
        {"oldText":"three\n","newText":"tres\r\nfour\n"}]}))
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "\u{feff}uno\r\ndos\ntres\r\nfour\r\n"
    );
    let Some(ToolDetail::Diff(diff)) = output.detail else {
        panic!("no diff")
    };
    assert_eq!(
        diff,
        "-1 one\n-2 two\n+1 uno\n+2 dos\n-3 three\n+3 tres\n+4 four\n"
    );

    let code = "say(“hi”) – 1  \nend\t\nsay(“hi”)\n";
    std::fs::write(&file, code).unwrap();
    assert_eq!(
        run(json!({"path":"f.txt","edits":[{"oldText":"say(\"hi\")","newText":"x"}]})).unwrap_err(),
        format!(
            "Found 2 occurrences of the text in {path}, on lines 1 and 3. The text must be \
unique. Please provide more context to make it unique, or set replaceAll to replace every \
occurrence."
        )
    );
    run(json!({"path":"f.txt","edits":[{"oldText":"say(\"hi\") - 1\nend","newText":"say('hi')\nend"}]}))
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "say('hi')\nend\t\nsay(“hi”)\n"
    );
    assert_eq!(
        run(json!({"path":"f.txt","edits":[{"oldText":"end","newText":"end"}]})).unwrap_err(),
        format!(
            "No changes made to {path}. The replacement produced identical content. This \
might indicate an issue with special characters or the text not existing as expected."
        )
    );
    assert_eq!(
        run(json!({"path":"f.txt","edits":[]})).unwrap_err(),
        "Edit tool input is invalid. edits must contain at least one replacement."
    );
    // A string that is not JSON says so, rather than that it held no replacement.
    assert_eq!(
        run(json!({"path":"f.txt","edits":"[{\"oldText\">x\"}]"})).unwrap_err(),
        "Edit tool input is invalid. edits came as a string that is not valid JSON (expected \
`:` at line 1 column 12); send edits as an array of {oldText, newText} objects."
    );
    // As in Scramjet, `edits` as a JSON string, and one edit's fields beside it, are taken.
    run(
        json!({"path":"f.txt","edits":"[{\"oldText\":\"end\",\"newText\":\"fin\"}]",
        "oldText":"say('hi')","newText":"go()"}),
    )
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "go()\nfin\t\nsay(“hi”)\n"
    );
}

#[test]
fn edit_diffs_show_changed_lines_with_context_and_new_numbering() {
    let original: String = (1..=20).map(|n| format!("line {n}.\n")).collect();
    let span = |old: &str, new: &'static str| {
        let start = original.find(old).unwrap();
        (start, start + old.len(), new)
    };
    let spans = [
        span("line 3.", "line 3!\nnew."),
        span("line 15.", "line 15!"),
    ];
    let expected = [
        "  1 line 1.",
        "  2 line 2.",
        "- 3 line 3.",
        "+ 3 line 3!",
        "+ 4 new.",
        "  4 line 4.",
        "  5 line 5.",
        "  6 line 6.",
        "  7 line 7.",
        "    ...",
        " 11 line 11.",
        " 12 line 12.",
        " 13 line 13.",
        " 14 line 14.",
        "-15 line 15.",
        "+16 line 15!",
        " 16 line 16.",
        " 17 line 17.",
        " 18 line 18.",
        " 19 line 19.",
        "    ...",
    ];
    assert_eq!(
        diff(&original, &spans).lines().collect::<Vec<_>>(),
        expected
    );
    assert_eq!(
        diff("one\ntwo\nthree\n", &[(0, 13, "one\n2\nthree")]),
        " 1 one\n-2 two\n+2 2\n 3 three\n"
    );
    assert_eq!(
        diff("f(x, y)\nend\n", &[(2, 3, "left"), (5, 6, "right")]),
        "-1 f(x, y)\n+1 f(left, right)\n 2 end\n"
    );
    // Unchanged lines inside one edit stay unchanged, as in a dogfood edit of a function.
    let original = "fn f() -> P {\n    let r =\n        g();\n    r\n}\n";
    let new = "fn f() -> G {\n    let r =\n        g();\n    G(r)\n";
    assert_eq!(
        diff(original, &[(0, original.len() - 2, new)]),
        "-1 fn f() -> P {\n+1 fn f() -> G {\n 2     let r =\n 3         g();\n-4     r\n+4     G(r)\n 5 }\n"
    );
    let original: String = (1..=12).map(|n| format!("{n}\n")).collect();
    let new = original.replace("1\n2", "one\n2").replace("12", "twelve");
    assert_eq!(
        diff(&original, &[(0, original.len(), &new)])
            .lines()
            .collect::<Vec<_>>(),
        [
            "- 1 1",
            "+ 1 one",
            "  2 2",
            "  3 3",
            "  4 4",
            "  5 5",
            "    ...",
            "  8 8",
            "  9 9",
            " 10 10",
            " 11 11",
            "-12 12",
            "+12 twelve",
        ]
    );
    assert_eq!(diff("same\n", &[(0, 4, "same")]), "");
}

impl Approval {
    fn is_none(&self) -> bool {
        matches!(self, Approval::None)
    }
}
