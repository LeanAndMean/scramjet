//! Where the model changed on a branch, so the next request can say so where it happened: each
//! `model_change` record after a reply, but those the agent's own `switch_scramjet_model` made.

use serde_json::Value;
use std::collections::HashSet;

/// A change of the model before the conversation's item `at` (its length: after the last item).
#[derive(Clone, Debug, PartialEq)]
pub struct ModelChange {
    pub at: usize,
    pub from: String,
    pub to: String,
}

/// The changes on a branch, followed entry by entry as `Entries::context` reads them and as
/// `Session::append` writes them, counting the items the conversation holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ModelChanges {
    items: usize,
    replied: bool,
    /// The agent's switch calls not yet answered: a change while one runs is the agent's.
    switching: HashSet<String>,
    changes: Vec<ModelChange>,
}

impl ModelChanges {
    pub(super) fn list(&self) -> &[ModelChange] {
        &self.changes
    }

    /// Follows the entry `value`, `model` the one in effect before it.
    pub(super) fn see(&mut self, value: &Value, model: Option<&str>) {
        match value["type"].as_str() {
            Some("compaction") => {
                let cut = (value["first_kept"].as_u64())
                    .and_then(|cut| usize::try_from(cut).ok())
                    .unwrap_or(0)
                    .min(self.items);
                self.changes.retain(|change| change.at >= cut);
                for change in &mut self.changes {
                    change.at = change.at - cut + 1;
                }
                self.items = self.items - cut + 1;
            }
            Some("model_change") => self.changed(model, value["model"].as_str()),
            Some("thinking_level_change" | "command_state" | "autopilot" | "profile") => {}
            kind => {
                let call = value["call_id"].as_str().unwrap_or_default();
                if kind == Some("function_call") && value["name"] == crate::agent::switch::NAME {
                    self.switching.insert(call.to_owned());
                } else if kind == Some("function_call_output") {
                    self.switching.remove(call);
                }
                self.replied |= value[crate::agent::PRODUCER].is_string();
                self.items += 1;
            }
        }
    }

    fn changed(&mut self, from: Option<&str>, to: Option<&str>) {
        let (Some(from), Some(to)) = (from, to) else {
            return;
        };
        if from == to || !self.replied || !self.switching.is_empty() {
            return;
        }
        match self.changes.last_mut() {
            // Changes before the next item make one, or none when they come back.
            Some(last) if last.at == self.items => {
                if last.from == to {
                    self.changes.pop();
                } else {
                    last.to = to.to_owned();
                }
            }
            _ => self.changes.push(ModelChange {
                at: self.items,
                from: from.to_owned(),
                to: to.to_owned(),
            }),
        }
    }
}

#[cfg(test)]
mod tests;
