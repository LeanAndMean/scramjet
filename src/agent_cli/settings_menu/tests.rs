use super::*;

#[test]
fn claude_codes_files_found_and_off_are_told_of_once() {
    let scratch =
        std::env::temp_dir().join(format!("scramjet-claude-offer-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    let said = scratch.join("state/offered");
    let none = ClaudeCodeFound::default();
    assert_eq!(claude_offer_in(&none, |_| false, &said), None);
    assert!(!said.exists());
    let found = ClaudeCodeFound {
        skills: 3,
        instructions: 1,
        memory: 1,
        ..none
    };
    assert_eq!(claude_offer_in(&found, |_| true, &said), None);
    let skills_on = |row| row == Row::ClaudeSkills;
    let offer = claude_offer_in(&found, skills_on, &said).unwrap();
    assert_eq!(
        offer,
        "Claude Code's files are here but not read (1 instructions file, 1 memory file): \
             /settings → Claude Code's files turns each kind on."
    );
    assert_eq!(claude_offer_in(&found, |_| false, &said), None);
    assert_eq!(
        claude_value(true, Row::ClaudeInstructions, &found),
        "on, 1 file found"
    );
    let _ = std::fs::remove_dir_all(&scratch);
}
