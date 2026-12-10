use super::*;

#[test]
fn a_record_whose_lock_is_free_is_removed_and_a_held_one_listed() {
    let directory = std::env::temp_dir().join(format!("scramjet-live-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir(&directory).unwrap();
    let held = directory.join("1-1.lock");
    let lock = File::create(&held).unwrap();
    lock.lock().unwrap();
    std::fs::write(directory.join("1-1.json"), r#"{"pid":1,"state":"running"}"#).unwrap();
    std::fs::write(directory.join("2-2.json"), r#"{"pid":2}"#).unwrap();
    File::create(directory.join("2-2.lock")).unwrap();
    std::fs::write(directory.join("3-3.json"), r#"{"pid":3}"#).unwrap();
    let listed = list_in(&directory);
    assert_eq!(listed, vec![json!({"pid": 1, "state": "running"})]);
    let mut left: Vec<_> = std::fs::read_dir(&directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, ["1-1.json", "1-1.lock"]);
    drop(lock);
    std::fs::remove_dir_all(&directory).unwrap();
}
