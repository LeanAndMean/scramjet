use super::*;

#[test]
fn a_listing_is_counted_by_set_and_a_skills_listing_by_skill() {
    let commands = "# Available commands\n\nThe following:\n\n- /rs:loop [focus]: Build\n\
- /rs:steer: Steer\n- /mach12:pr-create: Create\n- /own: Mine";
    let listed = by_set(commands);
    let names: Vec<&str> = listed.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["Heading", "rs", "mach12", "Others"]);
    let total: u64 = listed.iter().map(|(_, n)| n).sum();
    assert!(total.abs_diff(tokens(commands)) <= 6);
    let agents = by_set("- scramjet:command-architect: Use when");
    assert_eq!(agents[1].0, "scramjet");

    let text = "The following skills.\n\n<available_skills>\n  <skill>\n    <name>one</name>\n  \
</skill>\n  <skill>\n    <name>two</name>\n  </skill>\n</available_skills>\n";
    let names: Vec<String> = skills(text).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["Preamble", "one", "two"]);
}
