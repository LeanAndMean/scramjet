use super::*;

fn plain(text: &str) -> String {
    super::super::text::plain(text)
}

fn footer(shown: Shown) -> Footer {
    Footer {
        directory: "~/repos/project".into(),
        folder: "project".into(),
        head: None,
        branch: Some("main".into()),
        checked: Instant::now(),
        pull_request: PullRequest::new(Path::new("/")),
        shown,
        running: Vec::new(),
    }
}

fn opus() -> Shown {
    Shown {
        name: Some("Refactor".into()),
        tokens: Tokens {
            input: 12_345,
            output: 3_400,
            cache_read: 104_000,
            ..Tokens::default()
        },
        context: Some(53_000),
        window: Some(1_000_000),
        auto_compact: true,
        rate: None,
        model: "claude-opus-5-5".into(),
        provider: None,
        effort: Some("high".into()),
        sandbox: None,
        autopilot: false,
        looping: None,
        notifier: None,
    }
}

#[test]
fn the_lines_say_where_what_was_spent_and_the_model_as_scramjets() {
    let [place, stats] = footer(opus()).lines(67).map(|line| plain(&line));
    assert_eq!(place, "~/repos/project (main) • Refactor");
    let sandboxed = Shown {
        sandbox: Some("read-only"),
        ..opus()
    };
    let [place, _] = footer(sandboxed).lines(67).map(|line| plain(&line));
    assert_eq!(
        place,
        "~/repos/project (main) • Refactor • sandbox read-only"
    );
    let autopilot = Shown {
        autopilot: true,
        ..opus()
    };
    let [place, _] = footer(autopilot).lines(67).map(|line| plain(&line));
    assert_eq!(place, "~/repos/project (main) • Refactor • autopilot");
    let looping = Shown {
        looping: Some("5m".into()),
        ..opus()
    };
    let [place, _] = footer(looping).lines(67).map(|line| plain(&line));
    assert_eq!(place, "~/repos/project (main) • Refactor • loop every 5m");
    // The branch's pull request follows it, in every bottom, and not another branch's.
    let pulled = footer(opus());
    pulled.pull_request.found("main", Some(72));
    let [place, _] = pulled.lines(67).map(|line| plain(&line));
    assert_eq!(place, "~/repos/project (main) • PR #72 • Refactor");
    let texts: Vec<_> = pulled
        .parts()
        .place
        .into_iter()
        .map(|(text, _)| text)
        .collect();
    assert_eq!(texts, ["~/repos/project (main)", "PR #72", "Refactor"]);
    pulled.pull_request.found("other", Some(72));
    let [place, _] = pulled.lines(67).map(|line| plain(&line));
    assert_eq!(place, "~/repos/project (main) • Refactor");
    assert_eq!(
        stats,
        "↑12k ↓3.4k R104k 53k/1.0M (5.3%, auto)      claude-opus-5-5 • high"
    );
    assert_eq!(stats.width(), 66);
    // Tokens never counted are left out; `none` is Scramjet's `off`.
    let fresh = Shown {
        name: None,
        tokens: Tokens::default(),
        context: Some(0),
        effort: Some("none".into()),
        ..opus()
    };
    let [place, stats] = footer(fresh).lines(61).map(|line| plain(&line));
    assert_eq!(place, "~/repos/project (main)");
    assert!(
        stats.starts_with("0/1.0M (0.0%, auto) ")
            && stats.ends_with(" claude-opus-5-5 • thinking off"),
        "{stats}"
    );
    // Without automatic compaction, as Scramjet's, no `auto`.
    let manual = Shown {
        auto_compact: false,
        ..opus()
    };
    let stats = plain(&footer(manual).lines(67)[1]);
    assert!(
        stats.starts_with("↑12k ↓3.4k R104k 53k/1.0M (5.3%) "),
        "{stats}"
    );
    // A model that does not reason shows no effort.
    let plain_model = Shown {
        effort: None,
        ..opus()
    };
    assert!(plain(&footer(plain_model).lines(61)[1]).ends_with(" claude-opus-5-5"));
}

#[test]
fn cache_writes_and_the_cost_follow_the_tokens_with_what_is_not_known() {
    let spent = |cost, unpriced| {
        let tokens = Tokens {
            cache_write: 2_000,
            cost,
            unpriced,
            ..opus().tokens
        };
        let shown = Shown { tokens, ..opus() };
        plain(&footer(shown).lines(80)[1])
    };
    assert_eq!(
        spent(0.4567, false),
        "↑12k ↓3.4k R104k W2.0k $0.457 53k/1.0M (5.3%, auto)      claude-opus-5-5 • high"
    );
    // Responses without a price, or saved before costs were, leave the total open.
    assert!(spent(0.4567, true).starts_with("↑12k ↓3.4k R104k W2.0k $0.457+? 53k/1.0M "));
    // Nothing priced shows no cost at all.
    assert!(spent(0.0, true).starts_with("↑12k ↓3.4k R104k W2.0k 53k/1.0M "));
    assert!(spent(0.0, false).starts_with("↑12k ↓3.4k R104k W2.0k 53k/1.0M "));
}

#[test]
fn a_running_subagent_calls_spending_counts_until_the_session_has_it() {
    use scramjet::agent::{ChildRun, ChildState, ChildUsage, Delegation};
    let child = |turns, cost| ChildRun {
        agent: "scout".into(),
        source: "user".into(),
        model: "gpt-6-luna".into(),
        effort: None,
        task: "Look.".into(),
        state: ChildState::Running,
        items: Vec::new(),
        usage: ChildUsage {
            turns,
            cost,
            ..ChildUsage::default()
        },
        responses: Vec::new(),
        warnings: Vec::new(),
        worktree: None,
        seconds: None,
        started: None,
    };
    let children = |runs| Children {
        mode: Delegation::Parallel,
        runs,
    };
    let spent = |footer: &Footer| {
        let stats = plain(&footer.lines(80)[1]);
        stats
            .split(' ')
            .find(|part| part.starts_with('$'))
            .map(str::to_owned)
    };
    let tokens = Tokens {
        cost: 0.015,
        ..opus().tokens
    };
    let mut shown = footer(Shown { tokens, ..opus() });
    // A child that has not replied yet has spent nothing.
    shown.subagents(0, &children(vec![child(1, Some(0.03)), child(0, None)]));
    assert_eq!(spent(&shown).as_deref(), Some("$0.045"));
    shown.subagents(0, &children(vec![child(2, Some(0.07)), child(1, None)]));
    assert_eq!(spent(&shown).as_deref(), Some("$0.085+?"));
    // Another call running at the same time adds its children's.
    shown.subagents(2, &children(vec![child(1, Some(0.1))]));
    assert_eq!(spent(&shown).as_deref(), Some("$0.185+?"));
    // The call's result is in the session's tokens, once.
    let ended = Tokens {
        cost: 0.185,
        ..tokens
    };
    shown.usage(ended, Some(53_000), None);
    assert_eq!(spent(&shown).as_deref(), Some("$0.185"));
    shown.subagents(0, &children(vec![child(1, Some(0.01))]));
    shown.show(Shown { tokens, ..opus() });
    assert_eq!(spent(&shown).as_deref(), Some("$0.015"));
}

#[test]
fn an_unknown_context_shows_question_marks_only_with_a_window() {
    let unknown = Shown {
        context: None,
        ..opus()
    };
    let stats = plain(&footer(unknown.clone()).lines(80)[1]);
    assert!(
        stats.starts_with("↑12k ↓3.4k R104k ?/1.0M (?%, auto) "),
        "{stats}"
    );
    let no_card = Shown {
        window: None,
        ..unknown
    };
    let stats = plain(&footer(no_card).lines(80)[1]);
    assert!(stats.starts_with("↑12k ↓3.4k R104k  "), "{stats}");
    assert!(stats.ends_with(" claude-opus-5-5 • high"), "{stats}");
    let nothing = Shown {
        tokens: Tokens::default(),
        context: None,
        window: None,
        ..opus()
    };
    let stats = plain(&footer(nothing).lines(40)[1]);
    assert_eq!(stats.trim_start(), "claude-opus-5-5 • high");
    let count_only = Shown {
        window: None,
        ..opus()
    };
    assert!(plain(&footer(count_only).lines(80)[1]).starts_with("↑12k ↓3.4k R104k 53k "));
}

#[test]
fn the_output_shows_the_models_rate_and_the_model_its_provider_when_both_fit() {
    let shown = Shown {
        rate: Some(52.4),
        provider: Some("anthropic".into()),
        ..opus()
    };
    let stats = |shown: &Shown, width| plain(&footer(shown.clone()).lines(width)[1]);
    assert_eq!(
        stats(&shown, 85),
        "↑12k ↓3.4k (52tok/s) R104k 53k/1.0M (5.3%, auto)  (anthropic) claude-opus-5-5 • high"
    );
    // Without room for the provider, the model shows without it before it is cut.
    assert_eq!(
        stats(&shown, 84),
        "↑12k ↓3.4k (52tok/s) R104k 53k/1.0M (5.3%, auto)             claude-opus-5-5 • high"
    );
    // Nothing written yet shows no rate.
    let unwritten = Shown {
        tokens: Tokens::default(),
        ..shown
    };
    assert!(stats(&unwritten, 85).starts_with("53k/1.0M (5.3%, auto) "));
}

#[test]
fn a_narrow_screen_cuts_the_model_then_the_counts() {
    let stats = |width| plain(&footer(opus()).lines(width)[1]);
    // The model's name is cut without a mark, two columns after the counts.
    assert_eq!(
        stats(51),
        "↑12k ↓3.4k R104k 53k/1.0M (5.3%, auto)  claude-opu"
    );
    assert_eq!(stats(41), "↑12k ↓3.4k R104k 53k/1.0M (5.3%, auto)");
    assert_eq!(stats(20), "↑12k ↓3.4k R104k 5…");
    let [place, _] = footer(opus()).lines(16).map(|line| plain(&line));
    assert_eq!(place, "~/repos/projec…");
}

#[test]
fn a_nearly_full_context_shows_in_the_warning_then_the_error_color() {
    let at = |count| {
        let shown = Shown {
            context: Some(count),
            ..opus()
        };
        footer(shown).lines(80)[1].clone()
    };
    let styled = |style: super::super::style::Style, text: &str| format!("{style}{text}{RESET}");
    assert!(at(700_000).contains(&styled(FOOTER, "700k/1.0M (70.0%, auto)")));
    let nearly = styled(FOOTER_NEARLY_FULL, "700k/1.0M (70.0%, auto)");
    assert!(at(700_001).contains(&nearly));
    assert!(at(950_000).contains(&styled(FOOTER_FULL, "950k/1.0M (95.0%, auto)")));
}

#[test]
fn names_are_shown_on_one_line_with_control_characters_escaped() {
    let named = Shown {
        name: Some("two\nlines \u{202e}reversed".into()),
        ..opus()
    };
    let place = plain(&footer(named).lines(80)[0]);
    assert_eq!(
        place,
        "~/repos/project (main) • two lines \\u{202e}reversed"
    );
}

#[test]
fn the_title_names_the_session_and_the_folder_as_scramjets() {
    assert_eq!(footer(opus()).title(), "scramjet - Refactor - project");
    let unnamed = Shown {
        name: None,
        ..opus()
    };
    assert_eq!(footer(unnamed).title(), "scramjet - project");
    // Nothing in a name ends the title's sequence or starts another.
    let named = Shown {
        name: Some("a\x07b\x1b]0;c\u{202e}".into()),
        ..opus()
    };
    assert_eq!(
        footer(named).title(),
        "scramjet - a b ]0;c\\u{202e} - project"
    );
    assert_eq!(Footer::new(Path::new("/")).folder, "/");
    assert_eq!(Footer::new(Path::new("/tmp/x y")).folder, "x y");
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_branch_is_read_from_the_repository_the_project_is_in() {
    let guard =
        Scratch(std::env::temp_dir().join(format!("scramjet-rs-footer-{}", std::process::id())));
    let scratch = &guard.0;
    let _ = std::fs::remove_dir_all(scratch);
    let project = scratch.join("repo/src/deep");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(scratch.join("repo/.git")).unwrap();
    let head_file = scratch.join("repo/.git/HEAD");
    std::fs::write(&head_file, "ref: refs/heads/feature/footer\n").unwrap();
    let branch = |root: &Path| head(root).and_then(|head| head.branch());
    assert_eq!(branch(&project).as_deref(), Some("feature/footer"));
    std::fs::write(&head_file, "0123456789abcdef0123456789abcdef01234567\n").unwrap();
    assert_eq!(branch(&project).as_deref(), Some("detached"));
    // A worktree's `.git` file names its own directory, relative or not.
    let worktree = scratch.join("worktree");
    std::fs::create_dir_all(scratch.join("repo/.git/worktrees/w")).unwrap();
    std::fs::write(
        scratch.join("repo/.git/worktrees/w/HEAD"),
        "ref: refs/heads/other\n",
    )
    .unwrap();
    std::fs::create_dir_all(&worktree).unwrap();
    std::fs::write(worktree.join(".git"), "gitdir: ../repo/.git/worktrees/w\n").unwrap();
    assert_eq!(branch(&worktree).as_deref(), Some("other"));
    // Outside a repository, or with a `.git` file that names nothing, there is none.
    std::fs::write(worktree.join(".git"), "nonsense\n").unwrap();
    assert_eq!(branch(&worktree).as_deref(), None);
    let outside = scratch.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    assert!(head(&outside).is_none_or(|head| !head.file.starts_with(scratch)));
}
