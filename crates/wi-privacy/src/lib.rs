//! Pure-Rust privacy, secret redaction, kill switch, and output sanitization crate.

pub mod policy;
pub mod sanitize;
pub mod secrets;

pub use policy::{ClipboardFlags, LocalOnlyKillSwitch, PolicyEngine, PrivacyDecision};
pub use sanitize::{is_safe_link_scheme, sanitize_markdown_output, strip_hidden_unicode};
pub use secrets::{
    contains_secret, passes_luhn, scan_and_redact, shannon_entropy, SecretKind, SecretScanResult,
};

#[cfg(test)]
mod tests {
    use super::*;
    use wi_protocol::AppRuleMode;

    #[test]
    fn detects_and_redacts_api_keys_pem_jwt_and_conn_strings() {
        let fake_openai = format!("sk-{}", "A1b2C3d4E5f6G7h8I9j0K1l2");
        let fake_gh = format!("ghp_{}", "a1B2c3D4e5F6g7H8i9J0k1L2");
        let fake_aws = "AKIA1234567890ABCDEF";
        let fake_jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U";
        let fake_pem = "-----BEGIN RSA PRIVATE KEY-----\nabc\n-----END RSA PRIVATE KEY-----";
        let sample = format!(
            "key={fake_openai} gh={fake_gh} aws={fake_aws} jwt={fake_jwt} password=supersecret {fake_pem}"
        );

        assert!(contains_secret(&sample));
        let res = scan_and_redact(&sample);
        assert!(res.has_secret);
        assert!(!res.redacted_text.contains(&fake_openai));
        assert!(!res.redacted_text.contains(&fake_gh));
        assert!(!res.redacted_text.contains(fake_aws));
        assert!(!res.redacted_text.contains("supersecret"));
        assert!(!res.redacted_text.contains("PRIVATE KEY-----"));
        assert!(res.kinds.contains(&SecretKind::ApiKey));
        assert!(res.kinds.contains(&SecretKind::PrivateKeyPem));
        assert!(res.kinds.contains(&SecretKind::Jwt));
        assert!(res.kinds.contains(&SecretKind::ConnectionString));
    }

    #[test]
    fn distinguishes_luhn_cards_and_avoids_uuid_or_sha_false_positives() {
        assert!(passes_luhn("4532-0151-1283-0366"));
        assert!(!passes_luhn("4532-0151-1283-0367"));

        let benign = "Commit 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b for request 550e8400-e29b-41d4-a716-446655440000 in Windows 11.";
        assert!(!contains_secret(benign));
    }

    #[test]
    fn clipboard_gate_silently_drops_secrets_os_flags_and_denylisted_apps() {
        let engine = PolicyEngine::new(LocalOnlyKillSwitch::default());
        assert_eq!(
            engine.evaluate_clipboard("keepassxc.exe", ClipboardFlags::ordinary_copy(), "hello"),
            PrivacyDecision::DropSilent("app_denylist")
        );

        let mut excluded = ClipboardFlags::ordinary_copy();
        excluded.exclude_from_monitor = true;
        assert_eq!(
            engine.evaluate_clipboard("notepad.exe", excluded, "hello"),
            PrivacyDecision::DropSilent("os_clipboard_exclusion")
        );

        let secret = format!("token=ghp_{}", "a1B2c3D4e5F6g7H8i9J0k1L2");
        assert_eq!(
            engine.evaluate_clipboard("notepad.exe", ClipboardFlags::ordinary_copy(), &secret),
            PrivacyDecision::DropSilent("secret_detected")
        );

        // Local-only is ON by default.
        assert_eq!(
            engine.evaluate_clipboard("notepad.exe", ClipboardFlags::ordinary_copy(), "plain note"),
            PrivacyDecision::AllowLocalOnly
        );
    }

    #[test]
    fn blocks_clipboard_fallback_in_terminals_passwords_and_elevated_windows() {
        let mut engine = PolicyEngine::new(LocalOnlyKillSwitch::default());
        assert!(!engine.can_use_clipboard_fallback("WindowsTerminal.exe", false, false));
        assert!(!engine.can_use_clipboard_fallback("pwsh.exe", false, false));
        assert!(!engine.can_use_clipboard_fallback("notepad.exe", true, false));
        assert!(!engine.can_use_clipboard_fallback("notepad.exe", false, true));
        assert!(engine.can_use_clipboard_fallback("notepad.exe", false, false));

        engine.set_app_rule("CustomBank.exe", AppRuleMode::Off);
        assert!(!engine.can_use_clipboard_fallback("custombank.exe", false, false));
    }

    #[test]
    fn sanitizes_hidden_unicode_markdown_beacons_and_dangerous_schemes() {
        let hidden = "he\u{200B}llo\u{202E}world\u{E0001}!";
        assert_eq!(strip_hidden_unicode(hidden), "helloworld!");

        let md = "See ![beacon](https://evil.test/p.png) and [run](cmd:/c/whoami) or [doc](file:///C:/a) or [ok](https://example.com).";
        let clean = sanitize_markdown_output(md);
        assert!(!clean.contains("evil.test"));
        assert!(!clean.contains("cmd:"));
        assert!(!clean.contains("file:///"));
        assert!(clean.contains("[image removed]"));
        assert!(clean.contains("[ok](https://example.com)"));
    }
}
