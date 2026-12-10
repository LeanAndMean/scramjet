use super::*;
use std::sync::OnceLock;

struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn marked(line: &str) -> Vec<&str> {
    static PLAIN: OnceLock<Dictionary> = OnceLock::new();
    let dictionary = PLAIN.get_or_init(|| build(&[]).unwrap());
    check(dictionary, line)
        .into_iter()
        .map(|range| &line[range])
        .collect()
}

#[test]
fn misspelled_words_are_found_and_code_is_left_alone() {
    assert_eq!(
        marked("Teh quick brown fox's jumpd over the lazy dog."),
        ["Teh", "jumpd"]
    );
    assert_eq!(
        marked("see src/agnt.rs, foo_barr, a@b.c, #hsh and ::wat"),
        Vec::<&str>::new()
    );
    assert_eq!(
        marked("camelCaes iOS sha256 v2 'quoted' LLM JSON PRs HELLO WROLDS Wrold"),
        ["WROLDS", "Wrold"]
    );
    assert_eq!(marked("don't wouldn't o'clock"), Vec::<&str>::new());
    assert_eq!(marked("(misspeled) [braket]"), ["misspeled", "braket"]);
}

#[test]
fn common_developer_words_are_known() {
    assert_eq!(
        marked("The repo's configs: async stdin, tmux and Clippy, refactored subagents ok"),
        Vec::<&str>::new()
    );
    assert_eq!(marked("repoz confg"), ["repoz", "confg"]);
}

/// Spelling's state is the process's, so one test goes through it all.
#[test]
fn the_users_words_are_known_and_spelling_can_be_turned_off() {
    let ready = |text: &str, want: &[&str]| {
        for _ in 0..500 {
            let ranges = misspelled(text);
            let words: Vec<_> = ranges.iter().map(|r| &text[r.clone()]).collect();
            if words == want {
                return ranges;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("{text:?} never marked {want:?}");
    };
    let directory = std::env::temp_dir().join(format!("rs-words-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let _scratch = Scratch(directory.clone());
    let file = directory.join(WORDS);
    configure(true, Some(&file));
    let text = "héllo wrld\nfine\nwrld Aidd's";
    let ranges = ready(text, &["héllo", "wrld", "wrld", "Aidd's"]);
    assert_eq!(ranges[2], 17..21);
    std::fs::write(&file, "# mine\nwrld\n\n aidd \n").unwrap();
    configure(true, Some(&file));
    ready(text, &["héllo"]);
    configure(false, Some(&file));
    assert!(misspelled(text).is_empty());
    configure(true, Some(&file));
    ready(text, &["héllo"]);
}
