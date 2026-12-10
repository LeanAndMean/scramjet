mod provider_diagnostic;
pub(crate) mod responses;
pub(crate) mod retry_after;

/// `error` with its causes after it, as hyper's own text names only the kind of failure
/// ("connection error") and keeps the cause, such as a reset connection, in its source.
pub(crate) fn described(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(error) = cause {
        let more = error.to_string();
        if !more.is_empty() && !text.ends_with(&more) {
            text = format!("{text}: {more}");
        }
        cause = error.source();
    }
    text
}

#[cfg(test)]
mod tests;
