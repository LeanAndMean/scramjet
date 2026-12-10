#[test]
fn a_projects_sessions_directory_is_named_by_its_path_in_one_component() {
    assert_eq!(super::slug("/home/a/repos/x"), "home-a-repos-x");
    assert_eq!(super::slug("/"), "");
    let windows = super::slug(r"C:\Users\a\repo");
    assert_eq!(windows == "C--Users-a-repo", cfg!(windows));
}
