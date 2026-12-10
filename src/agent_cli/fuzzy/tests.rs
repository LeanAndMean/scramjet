use super::*;

fn score_of(query: &str, text: &str) -> Option<i64> {
    let [token] = &parse(query)[..] else {
        panic!("one token expected in {query:?}");
    };
    score(token, &Haystack::new(text))
}

#[test]
fn fuzzy_scores_are_scramjets() {
    // From Scramjet's `fuzzyMatch` (packages/tui/src/fuzzy.ts), times ten.
    for (query, text, expected) in [
        ("parser", "Fix the parser then run the tests", Some(-787)),
        ("ftp", "Fix the parser", Some(-218)),
        ("luna", "gpt-6-luna", Some(-370)),
        ("GPT", "gpt", Some(-1397)),
        ("6gpt", "gpt-6-luna", Some(-423)),
        ("gpt6", "gpt-6", Some(-473)),
        ("xyz", "gpt-6-luna", None),
        ("ab", "a-b", Some(-228)),
        ("sol", "gpt-6.1-sol", Some(-223)),
        ("longertext", "text", None),
    ] {
        assert_eq!(score_of(query, text), expected, "{query} in {text}");
    }
}

#[test]
fn queries_split_into_words_and_quoted_phrases() {
    let fuzzy = |word: &str| Token::Fuzzy(word.chars().collect());
    assert_eq!(parse("  Foo bar "), [fuzzy("foo"), fuzzy("bar")]);
    assert_eq!(
        parse(r#"foo "Node   CVE" bar"#),
        [fuzzy("foo"), Token::Phrase("node cve".into()), fuzzy("bar")]
    );
    assert_eq!(
        parse(r#"a"b c"d"#),
        [fuzzy("a"), Token::Phrase("b c".into()), fuzzy("d")]
    );
    assert_eq!(
        parse(r#"foo "bar baz"#),
        [fuzzy("foo"), fuzzy("\"bar"), fuzzy("baz")]
    );
    assert_eq!(parse(r#""" x"#), [fuzzy("x")]);
    assert!(parse("   ").is_empty());
}

#[test]
fn rows_matching_every_token_come_best_first() {
    let rows: Vec<_> = [
        "Fix the parser and its tests",
        "Write the haiku",
        "Plan a release: parse args",
        "Run the parser tests again",
    ]
    .iter()
    .map(|text| Haystack::new(text))
    .collect();
    assert_eq!(filter(&parse("parser"), &rows), [3, 0, 2]);
    assert_eq!(filter(&parse(" "), &rows), [0, 1, 2, 3]);
    assert_eq!(filter(&parse("parser again"), &rows), [3]);
    assert_eq!(filter(&parse(r#""the   PARSER""#), &rows), [3, 0]);
    assert_eq!(filter(&parse(r#""parser and""#), &rows), [0]);
    assert!(filter(&parse("zzz"), &rows).is_empty());
    // Equal scores put the shorter text first, as Scramjet's `fuzzyFilter`, or the lower
    // rank, then keep the rows' order.
    let same: Vec<_> = ["same", "same"]
        .iter()
        .map(|text| Haystack::new(text))
        .collect();
    assert_eq!(filter(&parse("same"), &same), [0, 1]);
    let names: Vec<_> = ["rs:review-all", "rs:review", "rs:loop"]
        .iter()
        .map(|text| Haystack::new(text))
        .collect();
    assert_eq!(filter(&parse("rs:"), &names), [2, 1, 0]);
    assert_eq!(filter(&parse("review"), &names), [1, 0]);
    let ranked: Vec<_> = [("fix it", 2), ("fix the parser", 0), ("fix", 1)]
        .iter()
        .map(|&(text, rank)| Haystack::ranked(text, rank))
        .collect();
    assert_eq!(filter(&parse("fix"), &ranked), [2, 1, 0]);
    assert_eq!(filter(&parse(r#""fix""#), &ranked), [1, 2, 0]);
}

#[test]
fn a_query_starting_re_is_a_case_insensitive_regular_expression() {
    let rows: Vec<_> = [
        "Fix the parser and its tests",
        "Write the haiku",
        "Now run all the PARSER tests",
        "release v0.99.3",
    ]
    .iter()
    .map(|text| Haystack::new(text))
    .collect();
    // Earlier matches come first, as Scramjet scores a match by where it starts.
    assert_eq!(filter(&parse("re:Parser\\s+(and|tests)"), &rows), [0, 2]);
    assert_eq!(filter(&parse("  re: ^write  "), &rows), [1]);
    assert_eq!(filter(&parse(r"re:v\d+\.\d+"), &rows), [3]);
    // Empty or invalid, it matches nothing; `RE:` is not the prefix.
    assert!(filter(&parse("re:"), &rows).is_empty());
    assert!(filter(&parse("re:(parser"), &rows).is_empty());
    assert_eq!(parse("RE:x"), [Token::Fuzzy("re:x".chars().collect())]);
}

#[test]
fn words_match_as_substrings_only() {
    let rows = [
        Haystack::new("Theme  scramjet-dark"),
        Haystack::new("The Model's levels"),
    ];
    assert_eq!(filter(&words("THEME"), &rows), [0]);
    assert_eq!(filter(&words("the  levels"), &rows), [1]);
    assert_eq!(filter(&words("tm"), &rows), [] as [usize; 0]);
    assert_eq!(filter(&parse("tm"), &rows).len(), 2);
}
