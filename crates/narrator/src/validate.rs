//! Validation of model output (architecture §5.3, GDD "Guardrails"). Over-strict checks only
//! cost a template fallback, which is safe; ticket NAR-1 adds sentiment, complaint-present,
//! proper-noun and repetition checks.

use crate::{NarrationCard, NarrationText, prompt, schema};
use serde::Deserialize;

/// Why a text was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rejection {
    /// Not the expected JSON.
    BadJson,
    /// Empty.
    Empty,
    /// Over the word limit.
    TooLong,
    /// Contains a blocked word or pattern.
    Blocked(String),
    /// Contains digits the card did not give.
    Digits,
}

#[derive(Deserialize)]
struct Raw {
    title: Option<String>,
    body: String,
}

/// Words and patterns never allowed in game text.
pub const BLOCKLIST: &[&str] = &[
    "as an ai",
    "language model",
    "http://",
    "https://",
    "www.",
    "stars",
    "★",
    "<think>",
];

/// Strip an empty `<think></think>` block some models emit (see the spike notes).
pub fn strip_think(raw: &str) -> &str {
    let t = raw.trim_start();
    if let Some(rest) = t.strip_prefix("<think>")
        && let Some(end) = rest.find("</think>")
    {
        return rest[end + "</think>".len()..].trim_start();
    }
    t
}

/// Parse raw backend output and run all checks.
pub fn parse_and_check(card: &NarrationCard, raw: &str) -> Result<NarrationText, Rejection> {
    let r: Raw = serde_json::from_str(strip_think(raw)).map_err(|_| Rejection::BadJson)?;
    let body = r.body.trim().to_string();
    if body.is_empty() {
        return Err(Rejection::Empty);
    }
    let title = if schema::has_title(card) {
        r.title.map(|t| t.trim().to_string())
    } else {
        None
    };
    let all = format!("{} {}", title.as_deref().unwrap_or(""), body);
    if body.split_whitespace().count() > prompt::word_limit(card) {
        return Err(Rejection::TooLong);
    }
    let lower = all.to_lowercase();
    if let Some(b) = BLOCKLIST.iter().find(|b| lower.contains(*b)) {
        return Err(Rejection::Blocked((*b).into()));
    }
    let digits_allowed = matches!(
        card,
        NarrationCard::Letter {
            fine_euros: Some(_),
            ..
        }
    );
    if !digits_allowed && all.chars().any(|c| c.is_ascii_digit()) {
        return Err(Rejection::Digits);
    }
    Ok(NarrationText { title, body })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_empty_think() {
        assert_eq!(strip_think("<think>\n</think>\n{\"a\":1}"), "{\"a\":1}");
    }
}
