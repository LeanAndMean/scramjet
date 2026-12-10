use super::*;

#[test]
fn frontmatter_that_does_not_parse_is_read_again_with_its_values_quoted() {
    let text = "name: review\ndescription: Use it: when (1) a PR \"lands\" #3\n\
tools: [Read, Grep]\nmodel: 'x: y'";
    assert!(first(text).is_err());
    let read = frontmatter(text).unwrap();
    let description = "Use it: when (1) a PR \"lands\" #3";
    assert_eq!(read["description"].as_str(), Some(description));
    assert_eq!(read["tools"][1].as_str(), Some("Grep"));
    assert_eq!(read["model"].as_str(), Some("x: y"));
    assert_eq!(read["name"].as_str(), Some("review"));
    let broken = "description: a: b\n<example>\nuser: x";
    assert_eq!(frontmatter(broken), first(broken));
    assert_eq!(frontmatter("a: 1").unwrap()["a"].as_i64(), Some(1));
}

#[test]
fn aliases_load_as_copies_until_they_would_expand_too_far() {
    let document = first("base: &b {x: 1}\nuse: *b\nlist: [*b, *b]\n").unwrap();
    assert_eq!(document["use"]["x"].as_i64(), Some(1));
    assert_eq!(document["list"][1]["x"].as_i64(), Some(1));
    assert_eq!(first("").unwrap(), Yaml::Null);
    assert!(first("a: [").is_err());

    let mut bomb = String::from("a0: &a0 [x, x, x, x, x, x, x, x, x, x]\n");
    for level in 1..30 {
        let previous = format!("*a{}", level - 1);
        let items = [previous.as_str(); 10].join(", ");
        bomb.push_str(&format!("a{level}: &a{level} [{items}]\n"));
    }
    let started = std::time::Instant::now();
    let error = first(&bomb).unwrap_err();
    assert!(error.contains("resource exhaustion"), "{error}");
    assert!(started.elapsed().as_secs() < 2);

    let mut wide = String::from("base: &b [1, 2, 3, 4, 5, 6, 7, 8, 9]\nuses:\n");
    for _ in 0..1000 {
        wide.push_str("  - *b\n");
    }
    assert_eq!(first(&wide).unwrap()["uses"][999][8].as_i64(), Some(9));
}
