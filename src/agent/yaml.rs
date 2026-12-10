//! YAML documents loaded with their aliases bounded. `yaml-rust2` copies an anchored value at
//! each alias, so a few nested aliases in a small file would expand into billions of nodes;
//! Scramjet's `yaml` refuses such documents too ("Excessive alias count").

use std::collections::HashMap;
use yaml_rust2::parser::{Event, MarkedEventReceiver, Parser};
use yaml_rust2::scanner::Marker;
use yaml_rust2::{Yaml, YamlLoader};

/// The most nodes aliases may add to a document, counted as copied.
const ALIASED_NODES: usize = 100_000;

/// The first document of `text`, `Null` when there is none.
pub(super) fn first(text: &str) -> Result<Yaml, String> {
    let mut size = Size::default();
    Parser::new_from_str(text)
        .load(&mut size, true)
        .map_err(|error| error.to_string())?;
    if size.aliased > ALIASED_NODES {
        return Err(format!(
            "its aliases expand to over {ALIASED_NODES} nodes, which suggests a resource exhaustion attack"
        ));
    }
    let documents = YamlLoader::load_from_str(text).map_err(|error| error.to_string())?;
    Ok(documents.into_iter().next().unwrap_or(Yaml::Null))
}

/// A Claude Code file's frontmatter, as Claude Code 2.1.259 reads it: when it does not parse, again
/// with each `key: value` line's unquoted value that holds one of `{}[]*&#!|>%@` and backquote,
/// or `: `, put in double quotes, and leading tabs made two spaces each; the first error when
/// that fails too.
pub(super) fn frontmatter(text: &str) -> Result<Yaml, String> {
    let error = match first(text) {
        Ok(yaml) => return Ok(yaml),
        Err(error) => error,
    };
    let special =
        |value: &str| value.contains(": ") || value.contains(|c| "{}[]*&#!|>%@`".contains(c));
    let quoted: Vec<String> = (text.split('\n'))
        .map(|line| {
            let key_end = line.find(|c: char| !(c.is_ascii_alphabetic() || c == '_' || c == '-'));
            let Some(end) = key_end.filter(|&end| end > 0 && line[end..].starts_with(':')) else {
                return line.to_owned();
            };
            let after = &line[end + 1..];
            let value = after.trim_start();
            let quoted = |mark: char| value.starts_with(mark) && value.ends_with(mark);
            let list = value.starts_with('[')
                && value.ends_with(']')
                && matches!(first(value), Ok(Yaml::Array(_)));
            if value.is_empty()
                || after.len() == value.len()
                || quoted('"')
                || quoted('\'')
                || list
                || !special(value)
            {
                return line.to_owned();
            }
            let value = value.replace('\\', "\\\\").replace('"', "\\\"");
            format!("{}: \"{value}\"", &line[..end])
        })
        .map(|line| {
            let tabs = line.len() - line.trim_start_matches('\t').len();
            format!("{}{}", "  ".repeat(tabs), &line[tabs..])
        })
        .collect();
    first(&quoted.join("\n")).map_err(|_| error)
}

/// Counts the nodes each anchor holds and those its aliases copy.
#[derive(Default)]
struct Size {
    open: Vec<(usize, usize)>,
    anchors: HashMap<usize, usize>,
    aliased: usize,
}

impl MarkedEventReceiver for Size {
    fn on_event(&mut self, event: Event, _: Marker) {
        let (anchor, nodes) = match event {
            Event::SequenceStart(anchor, _) | Event::MappingStart(anchor, _) => {
                self.open.push((anchor, 1));
                return;
            }
            Event::SequenceEnd | Event::MappingEnd => self.open.pop().unwrap_or_default(),
            Event::Scalar(_, _, anchor, _) => (anchor, 1),
            Event::Alias(id) => {
                let nodes = self.anchors.get(&id).copied().unwrap_or(1);
                self.aliased = self.aliased.saturating_add(nodes);
                (0, nodes)
            }
            _ => return,
        };
        if anchor > 0 {
            self.anchors.insert(anchor, nodes);
        }
        if let Some(parent) = self.open.last_mut() {
            parent.1 = parent.1.saturating_add(nodes);
        }
    }
}

#[cfg(test)]
mod tests;
