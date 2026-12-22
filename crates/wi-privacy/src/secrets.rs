//! In-memory secret and PII detection with zero-retention drop or redaction modes.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SecretKind {
    PrivateKeyPem,
    ApiKey,
    Jwt,
    ConnectionString,
    CreditCard,
    Ssn,
    HighEntropyToken,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretScanResult {
    pub has_secret: bool,
    pub kinds: Vec<SecretKind>,
    pub redactions_applied: usize,
    pub redacted_text: String,
}

struct CompiledRules {
    pem: Regex,
    api_key: Regex,
    jwt: Regex,
    conn_str: Regex,
    card_candidate: Regex,
    ssn: Regex,
    token_candidate: Regex,
    uuid: Regex,
    hex_sha: Regex,
}

fn rules() -> &'static CompiledRules {
    static RULES: OnceLock<CompiledRules> = OnceLock::new();
    RULES.get_or_init(|| CompiledRules {
        pem: Regex::new(
            r"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----.*?-----END [A-Z0-9 ]*PRIVATE KEY-----",
        )
        .expect("valid pem regex"),
        api_key: Regex::new(
            r"\b(?:sk-(?:proj-|ant-)?[A-Za-z0-9_\-]{20,}|gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_\-]{35}|xox[baprs]-[0-9A-Za-z\-]{10,}|pk_live_[0-9A-Za-z]{20,}|sk_live_[0-9A-Za-z]{20,})\b",
        )
        .expect("valid api_key regex"),
        jwt: Regex::new(r"\beyJ[A-Za-z0-9_\-]{8,}\.eyJ[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}\b")
            .expect("valid jwt regex"),
        conn_str: Regex::new(r"(?i)\b(?:password|pwd|secret|api_key|apikey)\s*=\s*[^;\s&'\x22]{4,}")
            .expect("valid conn_str regex"),
        card_candidate: Regex::new(r"\b(?:\d[ -]?){13,19}\b").expect("valid card regex"),
        ssn: Regex::new(r"\b(\d{3})-(\d{2})-(\d{4})\b").expect("valid ssn regex"),
        token_candidate: Regex::new(r"\b[A-Za-z0-9_\-+/=]{24,}\b").expect("valid token regex"),
        uuid: Regex::new(
            r"(?i)^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$",
        )
        .expect("valid uuid regex"),
        hex_sha: Regex::new(r"(?i)^[0-9a-f]{32,128}$").expect("valid hex sha regex"),
    })
}

fn is_valid_ssn(area: &str, group: &str, serial: &str) -> bool {
    area != "000" && area != "666" && !area.starts_with('9') && group != "00" && serial != "0000"
}

/// Standard Luhn check to reject random long digit strings.
pub fn passes_luhn(raw: &str) -> bool {
    let digits: Vec<u32> = raw
        .chars()
        .filter(|c| c.is_ascii_digit())
        .filter_map(|c| c.to_digit(10))
        .collect();
    if !(13..=19).contains(&digits.len()) {
        return false;
    }
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(i, &d)| {
            if i % 2 == 1 {
                let doubled = d * 2;
                if doubled > 9 {
                    doubled - 9
                } else {
                    doubled
                }
            } else {
                d
            }
        })
        .sum();
    sum.is_multiple_of(10)
}

/// Shannon entropy in bits per character.
pub fn shannon_entropy(s: &str) -> f64 {
    if s.is_empty() {
        return 0.0;
    }
    let mut counts: HashMap<char, usize> = HashMap::new();
    let mut total = 0usize;
    for ch in s.chars() {
        *counts.entry(ch).or_insert(0) += 1;
        total += 1;
    }
    let len = total as f64;
    counts.values().fold(0.0, |acc, &count| {
        let p = count as f64 / len;
        acc - p * p.log2()
    })
}

fn is_probable_secret_token(candidate: &str, r: &CompiledRules) -> bool {
    if r.uuid.is_match(candidate) || r.hex_sha.is_match(candidate) {
        return false;
    }
    // Require mixed character classes (reduces false positives on URLs/identifiers/prose).
    let has_upper = candidate.chars().any(|c| c.is_ascii_uppercase());
    let has_lower = candidate.chars().any(|c| c.is_ascii_lowercase());
    let has_digit = candidate.chars().any(|c| c.is_ascii_digit());
    if !(has_upper && has_lower && has_digit) {
        return false;
    }
    shannon_entropy(candidate) >= 4.2
}

fn record_kind(kinds: &mut Vec<SecretKind>, kind: SecretKind) {
    if !kinds.contains(&kind) {
        kinds.push(kind);
    }
}

/// Fast check used for silent clipboard zero-retention drop (never pops UI).
pub fn contains_secret(input: &str) -> bool {
    let r = rules();
    if r.pem.is_match(input)
        || r.api_key.is_match(input)
        || r.jwt.is_match(input)
        || r.conn_str.is_match(input)
    {
        return true;
    }
    if r.ssn
        .captures_iter(input)
        .any(|c| is_valid_ssn(&c[1], &c[2], &c[3]))
    {
        return true;
    }
    if r.card_candidate.find_iter(input).any(|m| {
        let s = m.as_str().trim();
        passes_luhn(s)
    }) {
        return true;
    }
    r.token_candidate
        .find_iter(input)
        .any(|m| is_probable_secret_token(m.as_str(), r))
}

/// Redact all detected secrets in place, returning counts and distinct kinds.
pub fn scan_and_redact(input: &str) -> SecretScanResult {
    let r = rules();
    let mut kinds = Vec::new();
    let mut count = 0usize;

    let step = r.pem.replace_all(input, |_: &regex::Captures<'_>| {
        count += 1;
        record_kind(&mut kinds, SecretKind::PrivateKeyPem);
        "[REDACTED:PRIVATE_KEY]"
    });
    let step = r.api_key.replace_all(&step, |_: &regex::Captures<'_>| {
        count += 1;
        record_kind(&mut kinds, SecretKind::ApiKey);
        "[REDACTED:API_KEY]"
    });
    let step = r.jwt.replace_all(&step, |_: &regex::Captures<'_>| {
        count += 1;
        record_kind(&mut kinds, SecretKind::Jwt);
        "[REDACTED:JWT]"
    });
    let step = r.conn_str.replace_all(&step, |_: &regex::Captures<'_>| {
        count += 1;
        record_kind(&mut kinds, SecretKind::ConnectionString);
        "[REDACTED:CREDENTIAL]"
    });
    let step = r.ssn.replace_all(&step, |caps: &regex::Captures<'_>| {
        if is_valid_ssn(&caps[1], &caps[2], &caps[3]) {
            count += 1;
            record_kind(&mut kinds, SecretKind::Ssn);
            "[REDACTED:SSN]".to_owned()
        } else {
            caps[0].to_owned()
        }
    });
    let step = r
        .card_candidate
        .replace_all(&step, |caps: &regex::Captures<'_>| {
            let matched = &caps[0];
            if passes_luhn(matched) {
                count += 1;
                record_kind(&mut kinds, SecretKind::CreditCard);
                "[REDACTED:CARD]".to_owned()
            } else {
                matched.to_owned()
            }
        });
    let step = r
        .token_candidate
        .replace_all(&step, |caps: &regex::Captures<'_>| {
            let matched = &caps[0];
            if is_probable_secret_token(matched, r) {
                count += 1;
                record_kind(&mut kinds, SecretKind::HighEntropyToken);
                "[REDACTED:SECRET]".to_owned()
            } else {
                matched.to_owned()
            }
        });

    SecretScanResult {
        has_secret: count > 0,
        kinds,
        redactions_applied: count,
        redacted_text: step.into_owned(),
    }
}
