//! Tier 0 deterministic local classifier (0 ms GPU, 0 battery, zero network).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentKind {
    Json,
    UrlWithTrackers,
    Url,
    StackTrace,
    LongProse,
    ShortText,
}

pub fn classify_text(input: &str) -> ContentKind {
    let trimmed = input.trim();
    if (trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
    {
        return ContentKind::Json;
    }
    if (trimmed.starts_with("https://") || trimmed.starts_with("http://"))
        && !trimmed.contains(char::is_whitespace)
    {
        let lower = trimmed.to_ascii_lowercase();
        if lower.contains("utm_") || lower.contains("fbclid=") || lower.contains("gclid=") {
            return ContentKind::UrlWithTrackers;
        }
        return ContentKind::Url;
    }
    if trimmed.contains("Traceback (most recent call last)")
        || trimmed.contains("panicked at ")
        || (trimmed.contains("\n    at ") && trimmed.contains("Error"))
    {
        return ContentKind::StackTrace;
    }
    if trimmed.len() > 400 {
        return ContentKind::LongProse;
    }
    ContentKind::ShortText
}
