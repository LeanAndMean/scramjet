use super::*;

fn files(root: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory).unwrap().map(Result::unwrap) {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let relative = path.strip_prefix(root).unwrap().to_string_lossy();
            let relative = relative.replace('\\', "/");
            found.push((relative, fs::read_to_string(&path).unwrap()));
        }
    }
    found.sort();
    found
}

#[test]
fn the_set_carried_is_the_checkouts_whole() {
    let mut carried: Vec<(String, String)> = (SET.iter())
        .map(|(path, content)| ((*path).to_owned(), (*content).to_owned()))
        .collect();
    carried.sort();
    // At run time, as Windows' test runs give the copy of the checkout they run in.
    let checkout = std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or(CHECKOUT.into());
    assert_eq!(carried, files(&Path::new(&checkout).join("sets/scramjet")));
}

#[test]
fn the_documents_carried_are_the_checkouts_guides_whole() {
    let checkout = std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or(CHECKOUT.into());
    let checkout = Path::new(&checkout);
    for (path, content) in DOCS {
        let known = fs::read_to_string(checkout.join(path)).unwrap();
        assert_eq!(known, *content, "{path}");
    }
    let guides: Vec<String> = files(&checkout.join("docs/guide"))
        .into_iter()
        .map(|(path, _)| format!("docs/guide/{path}"))
        .collect();
    let carried: Vec<&str> = (DOCS.iter().map(|(path, _)| *path))
        .filter(|path| path.starts_with("docs/guide/"))
        .collect();
    assert_eq!(guides, carried);
}

#[test]
fn a_release_writes_what_differs_and_removes_an_older_versions_files() {
    let root = std::env::temp_dir().join(format!("scramjet-builtin-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    write(&root, SET, true).unwrap();
    let written = |root: &Path| {
        let mut expected: Vec<(String, String)> = (SET.iter())
            .map(|(path, content)| ((*path).to_owned(), (*content).to_owned()))
            .collect();
        expected.sort();
        assert_eq!(files(root), expected);
    };
    written(&root);

    fs::write(root.join("commands/troubleshoot.md"), "changed").unwrap();
    fs::write(root.join("agents/dropped.md"), "older").unwrap();
    fs::write(root.join("agents/.other.md.1.tmp"), "being written").unwrap();
    write(&root, SET, true).unwrap();
    assert!(root.join("agents/.other.md.1.tmp").is_file());
    fs::remove_file(root.join("agents/.other.md.1.tmp")).unwrap();
    written(&root);
    let set = crate::agent::Set::at(&root, crate::agent::Origin::BuiltIn).unwrap();
    assert_eq!(set.name, "scramjet");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_release_writes_the_documents_beside_the_set_and_removes_older_guides() {
    let root = std::env::temp_dir().join(format!("scramjet-docs-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    write(&root.join("scramjet"), SET, true).unwrap();
    fs::create_dir_all(root.join("docs/guide")).unwrap();
    fs::write(root.join("docs/guide/dropped.md"), "older").unwrap();
    write_documents(&root).unwrap();
    assert!(!root.join("docs/guide/dropped.md").exists());
    let documents: Vec<String> = files(&root)
        .into_iter()
        .map(|(path, _)| path)
        .filter(|path| !path.starts_with("scramjet/"))
        .collect();
    let mut expected: Vec<&str> = DOCS.iter().map(|(path, _)| *path).collect();
    expected.sort();
    assert_eq!(documents, expected);
    assert_eq!(files(&root.join("scramjet")).len(), SET.len());
    let guide = root.join("docs/guide/providers.md");
    assert_eq!(document(&guide), None, "not this program's written copy");
    fs::remove_dir_all(&root).unwrap();
}
