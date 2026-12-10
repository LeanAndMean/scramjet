use super::*;

#[test]
fn a_quote_keeps_lists_and_fences_in_one_block_and_leaves_a_line_to_reply_on() {
    let text = "Two steps:\n\n- one\n- two\n\n```sh\ncargo test\n```\n";
    assert_eq!(
        quoted(text, true),
        "> Two steps:\n>\n> - one\n> - two\n>\n> ```sh\n> cargo test\n> ```\n\n"
    );
    assert_eq!(quoted("word", false), "\n> word\n\n");
}

#[test]
fn a_selection_into_the_dock_takes_the_conversation_as_far_as_shown() {
    // Lines 0 to 9 of the conversation, shown as far as 7, then the dock's rows from 10.
    let selected = Selected {
        start: (3, 4),
        end: (11, 2),
        length: 10,
        seam: 8,
    };
    let columns = [2, 3, 7, 8, 9, 10, 11, 12].map(|line| selected.columns(line));
    let all = Some((0, usize::MAX));
    assert_eq!(
        columns,
        [
            None,
            Some((4, usize::MAX)),
            all,
            None,
            None,
            all,
            Some((0, 2)),
            None
        ]
    );
}
