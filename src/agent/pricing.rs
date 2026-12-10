//! What a response cost, from its model's `cost` entry: Scramjet's dollars per million tokens
//! (`input`, `output`, `cacheRead`, `cacheWrite`), with two of scramjet-rs's own. `longContext`
//! gives the rates of a response whose input is over its `above` tokens. `header` names a
//! response header, such as the backend that served it, and `byHeader` the rates for each of its
//! values. A response with a value `byHeader` lacks has no known cost.

use crate::http::responses::ProviderUsage;
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Prices {
    rates: Tiered,
    header: Option<String>,
    by_header: Vec<(String, Tiered)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Tiered {
    rates: Rates,
    /// The rates above a number of input tokens.
    long: Option<(u64, Rates)>,
}

/// Dollars per million tokens; `None` where the entry gives no price.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Rates {
    input: Option<f64>,
    cache_write: Option<f64>,
    cache_read: Option<f64>,
    output: Option<f64>,
}

impl Rates {
    fn of(entry: &Value) -> Self {
        Self {
            input: entry["input"].as_f64(),
            cache_write: entry["cacheWrite"].as_f64(),
            cache_read: entry["cacheRead"].as_f64(),
            output: entry["output"].as_f64(),
        }
    }
}

impl Tiered {
    fn of(entry: &Value) -> Self {
        let long = &entry["longContext"];
        Self {
            rates: Rates::of(entry),
            long: long["above"].as_u64().map(|above| (above, Rates::of(long))),
        }
    }
}

impl Prices {
    /// From a model's `cost` entry; without one, every cost is unknown.
    pub(super) fn of(cost: &Value) -> Self {
        let by_header = (cost["byHeader"].as_object().into_iter().flatten())
            .map(|(value, rates)| (value.to_ascii_lowercase(), Tiered::of(rates)))
            .collect();
        Self {
            rates: Tiered::of(cost),
            header: cost["header"].as_str().map(str::to_ascii_lowercase),
            by_header,
        }
    }

    /// The response header whose value chooses the rates.
    pub(super) fn header(&self) -> Option<&str> {
        self.header.as_deref()
    }

    /// What a response with `usage` cost in dollars, `served_by` the value of its `header`, in
    /// lower case; `None` when no rates apply or they have no price for tokens it used.
    pub(super) fn cost(&self, usage: &ProviderUsage, served_by: Option<&str>) -> Option<f64> {
        let tiered = match served_by {
            Some(value) if self.header.is_some() => {
                &(self.by_header.iter())
                    .find(|(listed, _)| listed == value)?
                    .1
            }
            _ => &self.rates,
        };
        let input = usage.input_tokens?;
        let read = usage.cached_input_tokens.unwrap_or(0);
        let written = usage.cache_write_tokens.unwrap_or(0);
        let long = usage.cache_write_long_tokens.unwrap_or(0).min(written);
        let rates = match tiered.long {
            Some((above, rates)) if input > above => rates,
            _ => tiered.rates,
        };
        let part = |tokens: u64, rate: Option<f64>| match tokens {
            0 => Some(0.0),
            _ => Some(tokens as f64 * rate? / 1e6),
        };
        Some(
            part(input.saturating_sub(read + written), rates.input)?
                + part(written - long, rates.cache_write)?
                // Anthropic and Bedrock price an hour's cache writes at twice the input, where a
                // card's `cacheWrite` is five minutes' 1.25 times.
                + part(long, rates.input.map(|rate| rate * 2.0))?
                + part(read, rates.cache_read)?
                + part(usage.output_tokens?, rates.output)?,
        )
    }
}

#[cfg(test)]
mod tests;
