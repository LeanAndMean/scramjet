//! Typed-query search for the selectors, as Scramjet's session and model selectors search
//! (`fuzzy.ts`, `session-selector-search.ts`). Scores are in tenths of Scramjet's, lower first.

/// A row's text to search, lowercased once.
pub(super) struct Haystack {
    lower: String,
    chars: Vec<char>,
    /// Lowercased with whitespace runs as one space, for phrases.
    collapsed: String,
    /// Among rows of equal scores, the lower comes first.
    tie: usize,
}

impl Haystack {
    /// Equal scores put the shorter text first, as Scramjet's `fuzzyFilter` does.
    pub(super) fn new(text: &str) -> Self {
        Self::ranked(text, text.chars().count())
    }

    /// Equal scores put the lower `rank` first, as Scramjet's session search puts the newest.
    pub(super) fn ranked(text: &str, rank: usize) -> Self {
        let lower = text.to_lowercase();
        Self {
            collapsed: collapse(&lower),
            chars: lower.chars().collect(),
            lower,
            tie: rank,
        }
    }
}

#[derive(Debug)]
pub(super) enum Token {
    /// Lowercased characters that must appear in order.
    Fuzzy(Vec<char>),
    /// Lowercased with collapsed whitespace, matched as a substring.
    Phrase(String),
    /// A case-insensitive regular expression; one that is empty or invalid matches nothing.
    Regex(Option<regex::Regex>),
}

impl PartialEq for Token {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Fuzzy(a), Self::Fuzzy(b)) => a == b,
            (Self::Phrase(a), Self::Phrase(b)) => a == b,
            (Self::Regex(a), Self::Regex(b)) => {
                a.as_ref().map(regex::Regex::as_str) == b.as_ref().map(regex::Regex::as_str)
            }
            _ => false,
        }
    }
}

/// Whitespace-separated tokens, a `"quoted phrase"` being one; with an unclosed quote every
/// whitespace-separated word is a fuzzy token, quotes included. A query starting `re:` is one
/// regular expression, as in Scramjet's session search.
pub(super) fn parse(query: &str) -> Vec<Token> {
    if let Some(pattern) = query.trim().strip_prefix("re:") {
        let pattern = pattern.trim();
        let built = (!pattern.is_empty()).then(|| {
            regex::RegexBuilder::new(pattern)
                .case_insensitive(true)
                .build()
                .ok()
        });
        return vec![Token::Regex(built.flatten())];
    }
    let query = query.trim().to_lowercase();
    let fuzzy = |word: &str| Token::Fuzzy(word.chars().collect());
    let mut tokens = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let flush = |word: &mut String, phrase: bool, tokens: &mut Vec<Token>| {
        let text = word.trim();
        if !text.is_empty() {
            tokens.push(if phrase {
                Token::Phrase(collapse(text))
            } else {
                fuzzy(text)
            });
        }
        word.clear();
    };
    for ch in query.chars() {
        if ch == '"' {
            flush(&mut word, quoted, &mut tokens);
            quoted = !quoted;
        } else if ch.is_whitespace() && !quoted {
            flush(&mut word, false, &mut tokens);
        } else {
            word.push(ch);
        }
    }
    if quoted {
        return query.split_whitespace().map(fuzzy).collect();
    }
    flush(&mut word, false, &mut tokens);
    tokens
}

/// Each whitespace-separated word of `query` as a substring to find, for rows of long text in
/// which most queries' characters would appear in order.
pub(super) fn words(query: &str) -> Vec<Token> {
    (query.to_lowercase().split_whitespace())
        .map(|word| Token::Phrase(word.to_owned()))
        .collect()
}

/// The indices of the rows every token matches, best first; equal scores go by the rows' ranks,
/// then keep the rows' order. Without tokens, every row in order.
pub(super) fn filter(tokens: &[Token], rows: &[Haystack]) -> Vec<usize> {
    if tokens.is_empty() {
        return (0..rows.len()).collect();
    }
    let mut matches: Vec<(i64, usize)> = rows
        .iter()
        .enumerate()
        .filter_map(|(index, row)| {
            let mut total = 0;
            for token in tokens {
                total += score(token, row)?;
            }
            Some((total, index))
        })
        .collect();
    matches.sort_by_key(|&(score, index)| (score, rows[index].tie));
    matches.into_iter().map(|(_, index)| index).collect()
}

fn score(token: &Token, row: &Haystack) -> Option<i64> {
    match token {
        Token::Phrase(phrase) => row
            .collapsed
            .find(phrase.as_str())
            .map(|at| row.collapsed[..at].chars().count() as i64),
        Token::Regex(regex) => regex
            .as_ref()?
            .find(&row.lower)
            .map(|found| row.lower[..found.start()].chars().count() as i64),
        Token::Fuzzy(query) => fuzzy(query, &row.chars).or_else(|| {
            let swapped = swapped(query)?;
            fuzzy(&swapped, &row.chars).map(|score| score + 50)
        }),
    }
}

/// Scramjet's `fuzzyMatch`: the query's characters in order, consecutive and word-start matches
/// better, gaps and late matches worse, the whole text best.
fn fuzzy(query: &[char], text: &[char]) -> Option<i64> {
    if query.len() > text.len() {
        return None;
    }
    let mut score = 0;
    let mut matched = 0;
    // As in Scramjet, a match at the start continues the one "before" it.
    let mut last: i64 = -1;
    let mut run = 0;
    for (at, &ch) in text.iter().enumerate() {
        if matched == query.len() {
            break;
        }
        if ch != query[matched] {
            continue;
        }
        let at_i = at as i64;
        if last == at_i - 1 {
            run += 1;
            score -= run * 50;
        } else {
            run = 0;
            if last >= 0 {
                score += (at_i - last - 1) * 20;
            }
        }
        if at == 0 || text[at - 1].is_whitespace() || "-_./:".contains(text[at - 1]) {
            score -= 100;
        }
        score += at_i;
        last = at_i;
        matched += 1;
    }
    if matched < query.len() {
        return None;
    }
    Some(if query == text { score - 1000 } else { score })
}

/// `abc12` as `12abc` and `12abc` as `abc12`, as Scramjet retries such a query.
fn swapped(query: &[char]) -> Option<Vec<char>> {
    let split = query
        .iter()
        .position(|ch| ch.is_ascii_digit() != query[0].is_ascii_digit())?;
    let (head, tail) = query.split_at(split);
    let letters = |part: &[char]| part.iter().all(char::is_ascii_lowercase);
    let digits = |part: &[char]| part.iter().all(char::is_ascii_digit);
    ((letters(head) && digits(tail)) || (digits(head) && letters(tail)))
        .then(|| [tail, head].concat())
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests;
