//! Input Unicode stripping and model-output Markdown/URI sanitization.

use regex::Regex;
use std::sync::OnceLock;

/// Strip invisible zero-width chars, BiDi overrides, and Unicode tag characters (`U+E0000..=U+E007F`).
pub fn strip_hidden_unicode(input: &str) -> String {
    input
        .chars()
        .filter(|&c| {
            let cp = c as u32;
            !matches!(
                cp,
                0x200B..=0x200F // zero-width space/joiners/marks
                | 0x202A..=0x202E // BiDi embedding/overrides
                | 0x2060..=0x2064 // word joiner / invisible operators
                | 0x2066..=0x2069 // BiDi isolates
                | 0xFEFF          // BOM / ZWNBSP
                | 0xE0000..=0xE007F // Unicode tag block (prompt-injection channel)
            )
        })
        .collect()
}

/// Remove external Markdown image beacons (`![alt](https://...)`) and neutralize dangerous URI schemes.
pub fn sanitize_markdown_output(md: &str) -> String {
    static MD_IMG: OnceLock<Regex> = OnceLock::new();
    static MD_LINK: OnceLock<Regex> = OnceLock::new();

    let img_re = MD_IMG
        .get_or_init(|| Regex::new(r"!\[[^\]]*\]\([^)]+\)").expect("valid markdown image regex"));
    let link_re = MD_LINK.get_or_init(|| {
        Regex::new(r"\[([^\]]+)\]\(([^)\s]+)\)").expect("valid markdown link regex")
    });

    // Drop all embedded markdown images so untrusted outputs cannot trigger HTTP tracking beacons.
    let no_images = img_re.replace_all(md, "[image removed]");

    link_re
        .replace_all(&no_images, |caps: &regex::Captures<'_>| {
            let label = &caps[1];
            let url = caps[2].trim();
            if is_safe_link_scheme(url) {
                caps[0].to_owned()
            } else {
                format!("{label} (blocked link)")
            }
        })
        .into_owned()
}

/// Allow only benign external links (`https:`, `http:`, `mailto:`); block `cmd:`, `file:`, `powershell:`, `ms-settings:`.
pub fn is_safe_link_scheme(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("mailto:")
}
