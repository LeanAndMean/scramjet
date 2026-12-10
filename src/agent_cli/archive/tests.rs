use super::*;

#[test]
fn a_package_is_named_by_its_file_or_top_directory_without_version_or_platform() {
    assert_eq!(package_name("tool-1.2.0-x86_64-linux"), "tool");
    assert_eq!(package_name("my-tool-v0.3.0"), "my-tool");
    assert_eq!(package_name("x86_64-tools"), "x86_64-tools");
    assert_eq!(package_name("plain"), "plain");
    assert_eq!(stem("Tool-1.0.ZIP"), "Tool-1.0");
    assert_eq!(last_part("https://example.com/a/tool.tgz?x=1"), "tool.tgz");
    assert!(named("https://example.com/a/tool-1.0.tar.gz"));
    assert!(named("C:\\Downloads\\tool.zip"));
    assert!(!named("git:github.com/user/repo"));
    assert!(!named("~/repos/tool"));
}

#[test]
fn a_generic_or_set_part_top_directory_takes_the_file_s_name() {
    let zipped = |files: &[&str]| {
        let mut zip = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        for file in files {
            zip.start_file(*file, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"x\n").unwrap();
        }
        zip.finish().unwrap().into_inner()
    };
    let root = std::env::temp_dir().join(format!("scramjet-archive-{}", std::process::id()));
    let unpacked = |files: &[&str], source: &str| {
        let staged = unpack(&zipped(files), source, &root).unwrap();
        let mut held: Vec<String> = fs::read_dir(&staged.directory)
            .unwrap()
            .map(|entry| file_name(&entry.unwrap().path()))
            .filter(|name| name != MARKER)
            .collect();
        held.sort();
        (staged.name.clone(), held)
    };
    let named = |name: &str, held: &str| (name.to_owned(), vec![held.to_owned()]);
    assert_eq!(
        unpacked(&["package/models.json"], "/d/kit-1.0.tgz"),
        named("kit", "models.json")
    );
    assert_eq!(
        unpacked(&["Dist/commands/a.md"], "/d/kit-1.0.zip"),
        named("kit", "commands")
    );
    assert_eq!(
        unpacked(&["commands/a.md"], "/d/kit-1.0-x86_64.zip"),
        named("kit", "commands")
    );
    assert_eq!(
        unpacked(&["tool/commands/a.md"], "/d/kit-1.0.zip"),
        named("tool", "commands")
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_path_leading_out_of_the_archive_is_refused() {
    let into = Path::new("/x");
    assert_eq!(
        inside(into, Path::new("./a/b")).unwrap(),
        Path::new("/x/a/b")
    );
    assert_eq!(inside(into, Path::new("./")).unwrap(), into);
    for refused in ["../a", "a/../../b", "/etc/passwd"] {
        assert!(inside(into, Path::new(refused)).is_err(), "{refused}");
    }
}
