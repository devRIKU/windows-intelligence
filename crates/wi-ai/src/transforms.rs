//! Real zero-network Tier 0 transforms that work instantly out of the box.

use crate::tier0::{classify_text, ContentKind};
use std::collections::{HashMap, HashSet};
use wi_privacy::scan_and_redact;

const STOP_WORDS: &[&str] = &[
    "the", "and", "for", "that", "this", "with", "from", "have", "are", "was", "were", "will",
    "would", "could", "should", "about", "into", "your", "their", "there", "been", "being", "than",
    "then", "them", "they", "what", "when", "where", "which", "while", "also", "just", "more",
    "some", "such", "only", "over", "after", "before", "not", "but", "you", "our", "can", "all",
];

const TRACKER_PARAMS: &[&str] = &[
    "fbclid", "gclid", "dclid", "msclkid", "mc_cid", "mc_eid", "yclid", "igshid", "si", "ref",
    "ref_src", "spm",
];

/// Rough honest token estimate (~4 chars per token).
pub fn estimate_tokens(text: &str) -> u64 {
    text.chars().count().div_ceil(4) as u64
}

pub fn count_words(text: &str) -> u32 {
    text.split_whitespace().count() as u32
}

pub fn format_json(input: &str) -> Result<String, String> {
    let val: serde_json::Value =
        serde_json::from_str(input.trim()).map_err(|e| format!("Invalid JSON: {e}"))?;
    serde_json::to_string_pretty(&val).map_err(|e| e.to_string())
}

pub fn minify_json(input: &str) -> Result<String, String> {
    let val: serde_json::Value =
        serde_json::from_str(input.trim()).map_err(|e| format!("Invalid JSON: {e}"))?;
    serde_json::to_string(&val).map_err(|e| e.to_string())
}

/// Remove common marketing/tracking query parameters from URLs. Returns `(clean_url, removed_count)`.
pub fn strip_url_trackers(input: &str) -> (String, usize) {
    let trimmed = input.trim();
    let (base_and_query, fragment) = match trimmed.split_once('#') {
        Some((before, frag)) => (before, Some(frag)),
        None => (trimmed, None),
    };
    let Some((base, query)) = base_and_query.split_once('?') else {
        return (trimmed.to_owned(), 0);
    };
    let mut kept = Vec::new();
    let mut removed = 0usize;
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let key = pair
            .split_once('=')
            .map_or(pair, |(k, _)| k)
            .to_ascii_lowercase();
        if key.starts_with("utm_") || TRACKER_PARAMS.contains(&key.as_str()) {
            removed += 1;
        } else {
            kept.push(pair);
        }
    }
    let mut out = if kept.is_empty() {
        base.to_owned()
    } else {
        format!("{base}?{}", kept.join("&"))
    };
    if let Some(frag) = fragment {
        out.push('#');
        out.push_str(frag);
    }
    (out, removed)
}

/// Extractive sentence ranker producing concise Markdown bullet summary offline.
pub fn summarize_extractive(text: &str, max_bullets: usize) -> String {
    let sanitized = scan_and_redact(text).redacted_text;
    let sentences: Vec<String> = sanitized
        .split(['\n', '.', '!', '?'])
        .map(str::trim)
        .filter(|s| s.split_whitespace().count() >= 4)
        .map(|s| s.chars().take(220).collect::<String>())
        .collect();

    if sentences.is_empty() {
        let preview: String = sanitized.trim().chars().take(240).collect();
        if preview.is_empty() {
            return "- (No readable text found)".to_owned();
        }
        return format!("- {preview}");
    }

    let stop: HashSet<&str> = STOP_WORDS.iter().copied().collect();
    let mut freq: HashMap<String, usize> = HashMap::new();
    for s in &sentences {
        for raw in s.split(|c: char| !c.is_alphanumeric()) {
            let w = raw.to_ascii_lowercase();
            if w.len() >= 3 && !stop.contains(w.as_str()) {
                *freq.entry(w).or_insert(0) += 1;
            }
        }
    }

    let mut scored: Vec<(usize, usize, &str)> = sentences
        .iter()
        .enumerate()
        .map(|(idx, s)| {
            let mut score = 0usize;
            for raw in s.split(|c: char| !c.is_alphanumeric()) {
                let w = raw.to_ascii_lowercase();
                if let Some(&f) = freq.get(&w) {
                    score += f;
                }
            }
            if idx == 0 {
                score += 4;
            }
            (score, idx, s.as_str())
        })
        .collect();

    scored.sort_by_key(|a| std::cmp::Reverse(a.0));
    let mut picked: Vec<(usize, &str)> = scored
        .into_iter()
        .take(max_bullets.max(1))
        .map(|(_, idx, s)| (idx, s))
        .collect();
    picked.sort_by_key(|&(idx, _)| idx);

    picked
        .into_iter()
        .map(|(_, s)| format!("- {s}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Highlight the error header and top frames of a Python/Rust/JS stack trace.
pub fn explain_stack_trace(input: &str) -> String {
    let redacted = scan_and_redact(input).redacted_text;
    let lines: Vec<&str> = redacted
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let header = lines
        .iter()
        .find(|l| {
            l.contains("panicked at")
                || l.contains("Error:")
                || l.contains("Exception:")
                || l.contains("Traceback")
        })
        .copied()
        .unwrap_or_else(|| lines.first().copied().unwrap_or("Error"));
    let root = lines.last().copied().unwrap_or(header);
    let frames: Vec<String> = lines
        .iter()
        .filter(|l| l.starts_with("at ") || l.starts_with("File ") || l.contains(".rs:"))
        .take(4)
        .map(|l| format!("  - `{l}`"))
        .collect();

    let mut out =
        format!("**Detected stack trace**\n- Entry: `{header}`\n- Likely failure: `{root}`");
    if !frames.is_empty() {
        out.push_str("\n- Key frames:\n");
        out.push_str(&frames.join("\n"));
    }
    out
}

/// Local rewrite helper used by Quick Pill when no LLM backend is configured.
pub fn rewrite_local(input: &str, mode: &str) -> String {
    let redacted = scan_and_redact(input).redacted_text;
    match mode {
        "bullets" => summarize_extractive(&redacted, 5),
        "redact" => redacted,
        "tighten" => redacted
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .replace("very ", "")
            .replace("really ", "")
            .replace("basically ", "")
            .replace("actually ", ""),
        _ => summarize_extractive(&redacted, 4),
    }
}

/// Honest offline reply when neither Ollama nor Cloud BYOK is active.
pub fn local_tier0_reply(prompt: &str, context: Option<&str>) -> String {
    let lower = prompt.to_ascii_lowercase();
    let target = context.filter(|c| !c.trim().is_empty()).unwrap_or(prompt);
    let kind = classify_text(target);

    if lower.contains("format") && kind == ContentKind::Json {
        return match format_json(target) {
            Ok(pretty) => format!("```json\n{pretty}\n```"),
            Err(e) => e,
        };
    }
    if lower.contains("minify") && kind == ContentKind::Json {
        return match minify_json(target) {
            Ok(min) => format!("```json\n{min}\n```"),
            Err(e) => e,
        };
    }
    if kind == ContentKind::UrlWithTrackers || lower.contains("strip") {
        let (clean, count) = strip_url_trackers(target);
        if count > 0 {
            return format!("Stripped {count} tracking parameter(s):\n`{clean}`");
        }
    }
    if kind == ContentKind::StackTrace {
        return explain_stack_trace(target);
    }
    if lower.contains("redact") {
        let scan = scan_and_redact(target);
        return format!(
            "Redacted {} secret(s):\n{}",
            scan.redactions_applied, scan.redacted_text
        );
    }
    if lower.contains("summar") || context.is_some() || target.len() > 140 {
        return format!(
            "**Local Tier 0 summary**\n{}\n\n_Tip: Start Ollama on `127.0.0.1:11434` or enable Cloud BYOK in Settings for full LLM replies._",
            summarize_extractive(target, 4)
        );
    }
    format!(
        "Running in **Local · Tier 0** mode (zero network, no LLM loaded).\n\nWhat works immediately offline:\n- **Summarize** long text, clipboard items, or files\n- **Format / minify JSON** and **strip URL trackers**\n- **Explain stack traces** and **redact secrets**\n\nFor open-ended AI chat, run **Ollama** locally (`127.0.0.1:11434`) or enable **Cloud Allowed** with a BYOK key in Settings.\n\nInput received ({} words).",
        count_words(prompt)
    )
}
