use super::super::Session;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

fn write(path: &Path, prompt: &str, modified: SystemTime) {
    let header = r#"{"type":"session","version":1}"#;
    let line = serde_json::json!({"role":"user","content":prompt});
    std::fs::write(path, format!("{header}\n{line}\n")).unwrap();
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(modified).unwrap();
}

fn prompts(directory: &Path, index: &Path) -> Vec<String> {
    let paths = (std::fs::read_dir(directory).unwrap())
        .map(|entry| entry.unwrap().path())
        .collect();
    let (infos, _) = Session::indexed_infos(paths, |_| Some(index.to_owned()), usize::MAX);
    let prompts = infos.into_iter().map(|info| info.first_prompt.unwrap());
    prompts.collect()
}

#[test]
fn unchanged_files_are_listed_from_the_index_and_changed_ones_read_again() {
    let scratch = std::env::temp_dir().join(format!("scramjet-index-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    let directory = scratch.join("project");
    std::fs::create_dir_all(&directory).unwrap();
    let index = scratch.join("cache").join("project.json");
    let now = SystemTime::now();
    let (first, second): (PathBuf, PathBuf) = (
        directory.join("1000-1.jsonl"),
        directory.join("2000-1.jsonl"),
    );
    write(&first, "first", now - Duration::from_secs(60));
    write(&second, "second", now);
    assert_eq!(prompts(&directory, &index), ["second", "first"]);
    assert!(index.exists());

    // The index's entry is used while its file's size and time are unchanged; this one's
    // says what no file says, which shows it was used.
    let text = std::fs::read_to_string(&index).unwrap();
    let altered = text.replace("\"first\"", "\"from the index\"");
    std::fs::write(&index, altered).unwrap();
    assert_eq!(prompts(&directory, &index), ["second", "from the index"]);

    // A file written since is read again, here one of the same size but a later time.
    write(&first, "again", now - Duration::from_secs(60));
    std::fs::File::options()
        .append(true)
        .open(&first)
        .unwrap()
        .set_modified(now - Duration::from_secs(30))
        .unwrap();
    assert_eq!(prompts(&directory, &index), ["second", "again"]);

    // A deleted file leaves the index; one that cannot be read is rebuilt.
    std::fs::remove_file(&second).unwrap();
    assert_eq!(prompts(&directory, &index), ["again"]);
    assert!(!std::fs::read_to_string(&index).unwrap().contains("2000-1"));
    std::fs::write(&index, "{not json").unwrap();
    assert_eq!(prompts(&directory, &index), ["again"]);
    assert!(std::fs::read_to_string(&index).unwrap().contains("1000-1"));
    std::fs::remove_dir_all(&scratch).unwrap();
}

#[test]
fn a_limited_read_takes_the_newest_unindexed_files_and_counts_the_rest() {
    let scratch = std::env::temp_dir().join(format!("scramjet-soon-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    let directory = scratch.join("project");
    std::fs::create_dir_all(&directory).unwrap();
    let index = scratch.join("cache").join("project.json");
    let now = SystemTime::now();
    for (at, prompt) in ["old", "middle", "new"].iter().enumerate() {
        let path = directory.join(format!("{at}000-1.jsonl"));
        write(
            &path,
            prompt,
            now - Duration::from_secs(60 - at as u64 * 10),
        );
    }
    let paths = || {
        (std::fs::read_dir(&directory).unwrap())
            .map(|entry| entry.unwrap().path())
            .collect::<Vec<_>>()
    };
    let read = |at_most| {
        let (infos, left) = Session::indexed_infos(paths(), |_| Some(index.clone()), at_most);
        let prompts: Vec<String> = (infos.into_iter())
            .map(|info| info.first_prompt.unwrap())
            .collect();
        (prompts, left)
    };
    assert_eq!(read(1), (vec!["new".to_owned()], 2));
    // What was read is indexed, so the next read reaches further.
    assert_eq!(read(1), (vec!["new".to_owned(), "middle".to_owned()], 1));
    assert_eq!(
        read(usize::MAX),
        (["new", "middle", "old"].map(String::from).to_vec(), 0)
    );
    std::fs::remove_dir_all(&scratch).unwrap();
}
