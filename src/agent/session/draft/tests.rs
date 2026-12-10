use super::*;
use crate::agent::tests::ScratchDir;

fn scratch(name: &str) -> ScratchDir {
    let name = format!("scramjet-draft-{name}-{}", std::process::id());
    ScratchDir::new(std::env::temp_dir().join(name))
}

#[test]
fn a_draft_is_kept_beside_its_sessions_project_and_replaced_whole() {
    let scratch = scratch("kept");
    let (drafts, projects) = (scratch.0.join("drafts"), scratch.0.join("sessions"));
    let session = projects.join("home-me-repo").join("17-42.jsonl");
    let file = file_in(&drafts, &projects, &session).unwrap();
    assert_eq!(file, drafts.join("home-me-repo").join("17-42.json"));
    // A session elsewhere (`--session-dir`) is named by its directory's whole path.
    let elsewhere = scratch.0.join("mine").join("17-43.jsonl");
    let other = file_in(&drafts, &projects, &elsewhere).unwrap();
    assert_eq!(other.parent().unwrap().parent().unwrap(), drafts);
    assert!(other.ends_with("17-43.json"));
    assert_eq!(file_in(&drafts, &projects, Path::new("/notes.txt")), None);

    write_file(&file, Some(b"first")).unwrap();
    write_file(&file, Some(b"second")).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"second");
    let left: Vec<_> = std::fs::read_dir(file.parent().unwrap()).unwrap().collect();
    assert_eq!(left.len(), 1, "no temporary file is left");
    write_file(&file, None).unwrap();
    assert!(!file.exists());
    write_file(&file, None).unwrap();
}

#[test]
fn the_newest_draft_of_a_session_never_written_is_found() {
    let scratch = scratch("unwritten");
    let (drafts, directory) = (scratch.0.join("drafts"), scratch.0.join("project"));
    std::fs::create_dir_all(&drafts).unwrap();
    std::fs::create_dir_all(&directory).unwrap();
    assert_eq!(newest_unwritten_in(&drafts, &directory), None);
    let keep = |name: &str, at: u64| {
        let file = drafts.join(name);
        std::fs::write(&file, "{}").unwrap();
        let at = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(at);
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(at)
            .unwrap();
    };
    keep("1-1.json", 1_000);
    keep("2-1.json", 3_000);
    keep("3-1.json", 2_000);
    keep(".4-1.json.7.tmp", 4_000);
    // A session written has its draft read as it opens.
    std::fs::write(directory.join("2-1.jsonl"), "").unwrap();
    let (session, _) = newest_unwritten_in(&drafts, &directory).unwrap();
    assert_eq!(session, directory.join("3-1.jsonl"));
}
