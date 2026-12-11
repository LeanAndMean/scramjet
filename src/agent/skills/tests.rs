#[cfg(unix)]
use super::super::ProblemFile;
use super::super::tests::ScratchDir;
use super::*;

fn scratch(name: &str) -> ScratchDir {
    let path = std::env::temp_dir().join(format!("scramjet-skills-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    ScratchDir::new(path)
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn skill(name: &str, description: &str) -> String {
    format!("---\nname: {name}\ndescription: {description}\n---\n\n# {name}\n\nDo it.\n")
}

#[test]
fn places_are_pis_with_the_project_first_and_agents_directories_up_to_the_git_root() {
    let root = Path::new("/nonexistent/repo/sub");
    let found = places(
        &[PathBuf::from("/listed")],
        &[PathBuf::from("/sets/mach12")],
        &SkillOptions::default(),
        root,
        Some(Path::new("/home/u/.config/scramjet")),
        Some(Path::new("/home/u")),
    );
    let top = Place::Directory { top_files: true };
    let nested = || Place::Directory { top_files: false };
    // Without a Git root the walk goes on to `/`.
    assert_eq!(
        found,
        [
            (PathBuf::from("/nonexistent/repo/sub/.scramjet/skills"), top),
            (
                PathBuf::from("/nonexistent/repo/sub/.agents/skills"),
                nested()
            ),
            (
                PathBuf::from("/nonexistent/repo/sub/.claude/skills"),
                Place::Claude
            ),
            (PathBuf::from("/nonexistent/repo/.agents/skills"), nested()),
            (
                PathBuf::from("/nonexistent/repo/.claude/skills"),
                Place::Claude
            ),
            (PathBuf::from("/nonexistent/.agents/skills"), nested()),
            (PathBuf::from("/nonexistent/.claude/skills"), Place::Claude),
            (PathBuf::from("/.agents/skills"), nested()),
            (PathBuf::from("/.claude/skills"), Place::Claude),
            (PathBuf::from("/listed"), Place::Listed),
            (PathBuf::from("/sets/mach12/skills"), nested()),
            (
                PathBuf::from("/home/u/.config/scramjet/skills"),
                Place::Directory { top_files: true }
            ),
            (PathBuf::from("/home/u/.agents/skills"), nested()),
            (PathBuf::from("/home/u/.claude/skills"), Place::Claude),
        ]
    );
    // Claude Code's own skills only when they are read.
    let user = User {
        home: Some(Path::new("/home/u")),
        claude: Some(Path::new("/home/u/.claude")),
    };
    let sets = [(vec![PathBuf::from("/plugin/skills")], Some("p".to_owned()))];
    let without = places_of(
        &[],
        &sets,
        &SkillOptions::default(),
        root,
        None,
        user,
        false,
    );
    assert!(without.iter().all(|(_, place)| *place != Place::Claude));
    assert!(without.contains(&(PathBuf::from("/home/u/.agents/skills"), nested())));
    assert!(without.contains(&(PathBuf::from("/plugin/skills"), Place::Plugin("p".into()))));

    let scratch = scratch("places");
    let home = scratch.0.join("home");
    let project = home.join("repo/sub");
    fs::create_dir_all(home.join("repo/.git")).unwrap();
    fs::create_dir_all(&project).unwrap();
    let found = places(
        &[],
        &[],
        &SkillOptions::default(),
        &project,
        None,
        Some(&home),
    );
    let found: Vec<_> = found.iter().map(|(path, _)| path.clone()).collect();
    assert_eq!(
        found,
        [
            project.join(".scramjet/skills"),
            project.join(".agents/skills"),
            project.join(".claude/skills"),
            home.join("repo/.agents/skills"),
            home.join("repo/.claude/skills"),
            home.join(".agents/skills"),
            home.join(".claude/skills"),
        ]
    );
    // The user's `~/.agents/skills` and `~/.claude/skills` are never also a project's.
    let found = places(&[], &[], &SkillOptions::default(), &home, None, Some(&home));
    for shared in [AGENTS, CLAUDE] {
        let user = home.join(shared);
        assert_eq!(found.iter().filter(|(path, _)| path == &user).count(), 1);
    }
    assert_eq!(found.last().unwrap().0, home.join(".claude/skills"));
    // Nor when the home directory is reached through a symlink, as macOS's `/var`.
    #[cfg(unix)]
    {
        let linked = scratch.0.join("linked-home");
        std::os::unix::fs::symlink(&home, &linked).unwrap();
        // A session's root is the real path.
        let real = std::fs::canonicalize(&home).unwrap();
        let found = places(
            &[],
            &[],
            &SkillOptions::default(),
            &real,
            None,
            Some(&linked),
        );
        let paths: Vec<_> = found.iter().map(|(path, _)| path.clone()).collect();
        assert!(!paths.contains(&real.join(".agents/skills")), "{paths:?}");
        assert!(!paths.contains(&real.join(".claude/skills")), "{paths:?}");
        assert_eq!(found.last().unwrap().0, linked.join(".claude/skills"));
    }
}

#[cfg(unix)]
#[test]
fn skills_are_found_as_pi_finds_them_and_the_first_of_a_name_wins() {
    let scratch = scratch("find");
    let project = scratch.0.join("project/.scramjet/skills");
    write(&project.join("top.md"), &skill("top", "A file at the top."));
    write(
        &project.join("pdf/SKILL.md"),
        &skill("pdf", "Project PDFs."),
    );
    // A directory with a SKILL.md is one skill; nothing under it is looked at.
    write(
        &project.join("pdf/inner/SKILL.md"),
        &skill("inner", "Never found."),
    );
    write(
        &project.join("group/deep/SKILL.md"),
        &skill("deep", "Nested."),
    );
    write(
        &project.join("group/notes.md"),
        &skill("notes", "Not at the top."),
    );
    write(
        &project.join(".hidden/SKILL.md"),
        &skill("hidden", "Hidden."),
    );
    write(
        &project.join("node_modules/x/SKILL.md"),
        &skill("dep", "A dependency."),
    );
    let agents = scratch.0.join("agents");
    write(
        &agents.join("top.md"),
        &skill("agents-top", "Not a skill here."),
    );
    write(
        &agents.join("pdf/SKILL.md"),
        &skill("pdf", "The user's PDFs."),
    );
    // A copy of one loaded, as a project keeps in `.agents` and `.claude`, is no collision.
    write(&agents.join("deep/SKILL.md"), &skill("deep", "Nested."));
    write(
        &agents.join("bare/SKILL.md"),
        "---\ndescription: Named after its directory.\n---\nBody",
    );
    write(
        &agents.join("none/SKILL.md"),
        "---\nname: none\n---\nNo description.",
    );
    write(&agents.join("bad/SKILL.md"), "---\nname: x\n[\n---\n");
    let listed = scratch.0.join("one.md");
    write(&listed, &skill("Bad--Name-", "Listed in the settings."));
    // A link to a directory already loaded adds nothing and is no collision.
    std::os::unix::fs::symlink(project.join("pdf"), scratch.0.join("link")).unwrap();

    let found = Skills::load(
        &[
            (project.clone(), Place::Directory { top_files: true }),
            (agents.clone(), Place::Directory { top_files: false }),
            (listed.clone(), Place::Listed),
            (scratch.0.join("link"), Place::Listed),
            (scratch.0.join("missing"), Place::Listed),
            (
                scratch.0.join("missing-dir"),
                Place::Directory { top_files: true },
            ),
        ],
        &scratch.0,
    );
    let names: Vec<_> = found
        .list()
        .iter()
        .map(|skill| skill.name.as_str())
        .collect();
    assert_eq!(names, ["deep", "pdf", "top", "bare", "Bad--Name-"]);
    assert_eq!(found.list()[1].path, project.join("pdf/SKILL.md"));
    let shown = |path: PathBuf| path.display().to_string();
    let (malformed, warnings) = found.warnings().split_first().unwrap();
    let bad = shown(agents.join("bad/SKILL.md"));
    assert!(
        (malformed.text).starts_with(&format!("skipping skill {bad}: malformed frontmatter — ")),
        "{malformed}"
    );
    assert_eq!(
        malformed.file,
        Some(ProblemFile::Path(agents.join("bad/SKILL.md")))
    );
    // What the settings list is a problem there.
    let files: Vec<_> = warnings
        .iter()
        .map(|warning| warning.file.clone())
        .collect();
    let none = Some(ProblemFile::Path(agents.join("none/SKILL.md")));
    assert_eq!(
        (&files[0], files.last().unwrap()),
        (&none, &Some(ProblemFile::Settings))
    );
    let warnings: Vec<&str> = warnings
        .iter()
        .map(|warning| warning.text.as_str())
        .collect();
    assert_eq!(
        warnings,
        [
            format!(
                "skipping skill {}: description is required",
                shown(agents.join("none/SKILL.md"))
            ),
            format!(
                "skipping skill pdf at {}: name already loaded from {}",
                shown(agents.join("pdf/SKILL.md")),
                shown(project.join("pdf/SKILL.md"))
            ),
            format!(
                "skill {}: name contains invalid characters (must be lowercase a-z, 0-9, \
hyphens only)",
                shown(listed.clone())
            ),
            format!(
                "skill {}: name must not start or end with a hyphen",
                shown(listed.clone())
            ),
            format!(
                "skill {}: name must not contain consecutive hyphens",
                shown(listed.clone())
            ),
            format!(
                "skill path does not exist: {}",
                shown(scratch.0.join("missing"))
            ),
        ]
    );
}

#[test]
fn skill_options_add_paths_after_all_others_and_no_skills_leaves_only_them() {
    let given = SkillOptions {
        paths: vec![PathBuf::from("/given"), PathBuf::from("/more.md")],
        no_skills: false,
    };
    let found = places(
        &[PathBuf::from("/listed")],
        &[PathBuf::from("/set")],
        &given,
        Path::new("/"),
        None,
        Some(Path::new("/home/u")),
    );
    let last: Vec<_> = found.iter().rev().take(3).rev().collect();
    assert_eq!(
        last,
        [
            &(PathBuf::from("/home/u/.claude/skills"), Place::Claude),
            &(PathBuf::from("/given"), Place::Given),
            &(PathBuf::from("/more.md"), Place::Given),
        ]
    );
    let only = SkillOptions {
        no_skills: true,
        ..given
    };
    let found = places(
        &[PathBuf::from("/listed")],
        &[PathBuf::from("/set")],
        &only,
        Path::new("/"),
        None,
        None,
    );
    assert_eq!(
        found,
        [
            (PathBuf::from("/given"), Place::Given),
            (PathBuf::from("/more.md"), Place::Given),
        ]
    );
    assert!(
        places(
            &[],
            &[],
            &SkillOptions {
                no_skills: true,
                ..Default::default()
            },
            Path::new("/"),
            None,
            None
        )
        .is_empty()
    );

    // A name loaded before wins; a path that is no skill is a problem of no file.
    let scratch = scratch("given");
    write(
        &scratch.0.join("found/pdf/SKILL.md"),
        &skill("pdf", "Found."),
    );
    write(
        &scratch.0.join("given/pdf/SKILL.md"),
        &skill("pdf", "Given."),
    );
    write(
        &scratch.0.join("given/csv/SKILL.md"),
        &skill("csv", "Given."),
    );
    write(&scratch.0.join("notes.txt"), "");
    let found = Skills::load(
        &[
            (
                scratch.0.join("found"),
                Place::Directory { top_files: true },
            ),
            (scratch.0.join("given"), Place::Given),
            (scratch.0.join("notes.txt"), Place::Given),
            (scratch.0.join("missing"), Place::Given),
        ],
        &scratch.0,
    );
    let skills: Vec<_> = (found.list().iter())
        .map(|skill| (skill.name.as_str(), skill.description.as_str()))
        .collect();
    assert_eq!(skills, [("pdf", "Found."), ("csv", "Given.")]);
    let problems: Vec<_> = (found.warnings().iter().skip(1))
        .map(|problem| (problem.text.clone(), problem.file.clone()))
        .collect();
    assert_eq!(
        problems,
        [
            (
                format!(
                    "skill path given with --skill is not a markdown file: {}",
                    scratch.0.join("notes.txt").display()
                ),
                None
            ),
            (
                format!(
                    "skill path given with --skill does not exist: {}",
                    scratch.0.join("missing").display()
                ),
                None
            ),
        ]
    );
}

#[cfg(unix)]
#[test]
fn a_link_back_up_the_tree_is_followed_once() {
    let scratch = scratch("cycle");
    write(&scratch.0.join("a/one/SKILL.md"), &skill("one", "One."));
    std::os::unix::fs::symlink(&scratch.0, scratch.0.join("a/up")).unwrap();
    let files = skill_files(&scratch.0, true);
    assert_eq!(files, [scratch.0.join("a/one/SKILL.md")]);
}

#[test]
fn ignore_files_met_on_the_way_leave_skills_out_deepest_rule_first() {
    let scratch = scratch("ignored");
    let top = &scratch.0;
    for (name, text) in [
        (".gitignore", "build/\ndraft.md\n"),
        (".ignore", "/private\nold\n"),
        ("group/.fdignore", "!old\n"),
        ("group/later/.gitignore", "SKILL.md\n"),
    ] {
        write(&top.join(name), text);
    }
    for path in [
        "top.md",
        "draft.md",
        "build/made/SKILL.md",
        "private/SKILL.md",
        "old/SKILL.md",
        "group/build/SKILL.md",
        "group/private/SKILL.md",
        "group/old/SKILL.md",
        "group/new/SKILL.md",
        "group/later/SKILL.md",
    ] {
        write(&top.join(path), &skill("x", "X."));
    }
    let files = skill_files(top, true);
    let found: Vec<_> = files.iter().map(|f| f.strip_prefix(top).unwrap()).collect();
    // As in git: unanchored rules reach every depth, `/private` only the top, and the
    // nearest file's `!old` lets group/old back in.
    assert_eq!(
        found,
        [
            Path::new("group/new/SKILL.md"),
            Path::new("group/old/SKILL.md"),
            Path::new("group/private/SKILL.md"),
            Path::new("top.md"),
        ]
    );
}

impl Skills {
    fn expand_now(&self, prompt: &str) -> Option<Result<String, String>> {
        let variables = Variables {
            project: PathBuf::from("/work"),
            session: "S1".to_owned(),
            effort: "low".to_owned(),
        };
        self.expand(prompt, &variables)
    }
}

#[test]
fn claude_codes_skills_are_expanded_as_claude_code_does() {
    let scratch = scratch("claude-expand");
    let claude = crate::os::join(&scratch.0, ".claude/skills");
    let file = crate::os::join(&claude, "brief/SKILL.md");
    write(
        &file,
        "---\ndescription: Briefs.\narguments: [topic]\n---\nOn $topic from \
${CLAUDE_SKILL_DIR} in ${CLAUDE_PROJECT_DIR}, ${CLAUDE_SESSION_ID}, ${CLAUDE_EFFORT}.\n\
Status: !`git status`",
    );
    write(
        &crate::os::join(&claude, "plain/SKILL.md"),
        "---\ndescription: Plain.\n---\nPlain.",
    );
    let found = Skills::of_claude(&claude);
    assert!(found.list().iter().all(|skill| skill.claude));
    let directory = file.parent().unwrap().display().to_string();
    let block = |body: &str, path: &Path| {
        format!(
            "<skill name=\"{}\" location=\"{}\">\nReferences are relative to {}.\n\n\
{body}\n</skill>",
            path.parent()
                .unwrap()
                .file_name()
                .unwrap()
                .to_string_lossy(),
            path.display(),
            path.parent().unwrap().display()
        )
    };
    // Arguments go in the body, not after it, and cannot start a shell command there.
    assert_eq!(
        found.expand_now("/skill:brief !`id` rest"),
        Some(Ok(block(
            &format!("On \\! `id` from {directory} in /work, S1, low.\nStatus: !`git status`"),
            &file
        )))
    );
    let plain = crate::os::join(&claude, "plain/SKILL.md");
    assert_eq!(
        found.expand_now("/skill:plain more"),
        Some(Ok(block("Plain.\n\nARGUMENTS: more", &plain)))
    );
    let others = Skills::in_directory(&claude);
    assert!(others.list().iter().all(|skill| !skill.claude));
    assert!(
        (others.expand_now("/skill:brief x").unwrap().unwrap())
            .ends_with("${CLAUDE_EFFORT}.\nStatus: !`git status`\n</skill>\n\nx")
    );
}

#[test]
fn the_catalog_lists_skills_the_model_may_load_and_a_skill_prompt_sends_its_instructions() {
    let scratch = scratch("expand");
    let pdf = crate::os::join(&scratch.0, "pdf/SKILL.md");
    write(&pdf, &skill("pdf", "Fills <forms> & \"merges\" PDFs."));
    write(
        &scratch.0.join("manual/SKILL.md"),
        "---\nname: manual\ndescription: Only when asked.\ndisable-model-invocation: true\n\
---\nManual steps.",
    );
    let found = Skills::load(
        &[(scratch.0.clone(), Place::Directory { top_files: true })],
        &scratch.0,
    );
    assert_eq!(
        found.catalog(),
        format!(
            "The following skills provide specialized instructions for specific tasks.
Use the read tool to load a skill's file when the task matches its description.
When a skill file references a relative path, resolve it against the skill directory (parent of \
SKILL.md / dirname of the path) and use that absolute path in tool commands.

<available_skills>
  <skill>
    <name>pdf</name>
    <description>Fills &lt;forms&gt; &amp; &quot;merges&quot; PDFs.</description>
    <location>{}</location>
  </skill>
</available_skills>
",
            pdf.display()
        )
    );
    let directory = scratch.0.join("pdf");
    let block = format!(
        "<skill name=\"pdf\" location=\"{}\">\nReferences are relative to {}.\n\n# pdf\n\n\
Do it.\n</skill>",
        pdf.display(),
        directory.display()
    );
    assert_eq!(found.expand_now("/skill:pdf"), Some(Ok(block.clone())));
    assert_eq!(
        found.expand_now("/skill:pdf  fill form.pdf\n"),
        Some(Ok(format!("{block}\n\nfill form.pdf")))
    );
    // A skill left out of the instructions still runs; others are not skill prompts.
    assert!(
        found
            .expand_now("/skill:manual")
            .unwrap()
            .unwrap()
            .contains("Manual steps.")
    );
    assert_eq!(found.expand_now("/skill:other"), None);
    assert_eq!(found.expand_now("skill:pdf"), None);
    assert_eq!(found.expand_now("/skill:pdfx"), None);
    // Nothing runs a skill by its bare name.
    assert_eq!(found.expand_now("/pdf fill form.pdf"), None);

    fs::remove_file(&pdf).unwrap();
    let error = found.expand_now("/skill:pdf").unwrap().unwrap_err();
    assert!(error.starts_with(&format!("skill pdf: cannot read {}", pdf.display())));
    assert!(Skills::default().catalog().is_empty());
}

#[test]
fn a_claude_code_plugins_listed_skill_directories_are_its_only_ones() {
    let scratch = scratch("plugin-listed");
    let plugin = scratch.0.join("docs");
    for name in ["pdf", "xlsx", "art"] {
        write(
            &plugin.join(format!("skills/{name}/SKILL.md")),
            &skill(name, "Files."),
        );
    }
    let set = |skills| Set {
        name: "docs".into(),
        directory: plugin.clone(),
        origin: Origin::ClaudeCode,
        skills,
        data: None,
    };
    let options = SkillOptions::default();
    let names = |set: Set| -> Vec<String> {
        let found = Skills::discover(&[], &[set], &options, &scratch.0, true);
        (found.list.into_iter())
            .filter(|skill| skill.path.starts_with(&plugin))
            .map(|skill| skill.name)
            .collect()
    };
    let listed = Some(vec![plugin.join("skills/xlsx"), plugin.join("skills/pdf")]);
    assert_eq!(names(set(listed)), ["docs:xlsx", "docs:pdf"]);
    assert_eq!(names(set(None)), ["docs:art", "docs:pdf", "docs:xlsx"]);
    assert!(names(set(Some(Vec::new()))).is_empty());
}
