//! App denylist, clipboard privacy flags, terminal guard, and process-wide Local-Only kill switch.

use crate::secrets::contains_secret;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use wi_protocol::AppRuleMode;

/// Built-in sensitive apps that default to `Off` (never captured silently).
const DEFAULT_DENYLIST_EXES: &[&str] = &[
    "keepass.exe",
    "keepassxc.exe",
    "1password.exe",
    "bitwarden.exe",
    "lastpass.exe",
    "authy.exe",
    "securityhealthui.exe",
    "credentialuibroker.exe",
    "consent.exe",
    "taskmgr.exe",
    "regedit.exe",
];

/// Terminals where synthesizing `Ctrl+C` for UIA fallback would send SIGINT.
const TERMINAL_EXES: &[&str] = &[
    "windowsterminal.exe",
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "conhost.exe",
    "mintty.exe",
    "wezterm-gui.exe",
    "alacritty.exe",
];

/// Windows clipboard exclusion flags inspected *before* reading text payload.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardFlags {
    pub exclude_from_monitor: bool,
    pub can_include_in_history: bool,
    pub viewer_ignore: bool,
    pub can_upload_to_cloud: bool,
    pub is_self_generated: bool,
}

impl ClipboardFlags {
    /// Safe default for ordinary desktop copies where history & cloud are allowed.
    pub fn ordinary_copy() -> Self {
        Self {
            exclude_from_monitor: false,
            can_include_in_history: true,
            viewer_ignore: false,
            can_upload_to_cloud: true,
            is_self_generated: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrivacyDecision {
    Allow,
    AllowLocalOnly,
    DropSilent(&'static str),
}

/// Shared atomic switch checked before any cloud DNS lookup or outbound HTTP call.
#[derive(Debug, Clone)]
pub struct LocalOnlyKillSwitch {
    local_only: Arc<AtomicBool>,
}

impl LocalOnlyKillSwitch {
    pub fn new(initial_local_only: bool) -> Self {
        Self {
            local_only: Arc::new(AtomicBool::new(initial_local_only)),
        }
    }

    pub fn is_local_only(&self) -> bool {
        self.local_only.load(Ordering::SeqCst)
    }

    pub fn set_local_only(&self, enabled: bool) {
        self.local_only.store(enabled, Ordering::SeqCst);
    }

    pub fn allow_cloud_egress(&self) -> bool {
        !self.is_local_only()
    }
}

impl Default for LocalOnlyKillSwitch {
    fn default() -> Self {
        // Local-only by default until the user explicitly enables cloud access.
        Self::new(true)
    }
}

#[derive(Debug, Clone)]
pub struct PolicyEngine {
    rules: HashMap<String, AppRuleMode>,
    kill_switch: LocalOnlyKillSwitch,
}

impl PolicyEngine {
    pub fn new(kill_switch: LocalOnlyKillSwitch) -> Self {
        let mut rules = HashMap::new();
        for exe in DEFAULT_DENYLIST_EXES {
            rules.insert((*exe).to_owned(), AppRuleMode::Off);
        }
        Self { rules, kill_switch }
    }

    pub fn kill_switch(&self) -> &LocalOnlyKillSwitch {
        &self.kill_switch
    }

    pub fn set_app_rule(&mut self, exe_name: &str, mode: AppRuleMode) {
        self.rules.insert(exe_name.to_ascii_lowercase(), mode);
    }

    pub fn is_protected_default(exe_name: &str) -> bool {
        let lower = exe_name.to_ascii_lowercase();
        DEFAULT_DENYLIST_EXES.contains(&lower.as_str())
    }

    /// True if synthesizing `Ctrl+C` selection fallback would risk killing a running process.
    pub fn is_terminal_exe(exe_name: &str) -> bool {
        let lower = exe_name.to_ascii_lowercase();
        TERMINAL_EXES.contains(&lower.as_str())
    }

    pub fn app_rule(&self, exe_name: &str) -> AppRuleMode {
        self.rules
            .get(&exe_name.to_ascii_lowercase())
            .copied()
            .unwrap_or(AppRuleMode::On)
    }

    /// Evaluate whether a clipboard copy may be kept in the silent last-item slot.
    /// Secrets are ALWAYS dropped silently — never pop a UI warning (screen-share safe).
    pub fn evaluate_clipboard(
        &self,
        owner_exe: &str,
        flags: ClipboardFlags,
        text: &str,
    ) -> PrivacyDecision {
        if flags.is_self_generated {
            return PrivacyDecision::DropSilent("self_generated");
        }
        if flags.exclude_from_monitor || !flags.can_include_in_history || flags.viewer_ignore {
            return PrivacyDecision::DropSilent("os_clipboard_exclusion");
        }
        if self.app_rule(owner_exe) == AppRuleMode::Off {
            return PrivacyDecision::DropSilent("app_denylist");
        }
        if contains_secret(text) {
            return PrivacyDecision::DropSilent("secret_detected");
        }
        if !flags.can_upload_to_cloud || self.kill_switch.is_local_only() {
            PrivacyDecision::AllowLocalOnly
        } else {
            PrivacyDecision::Allow
        }
    }

    /// Returns false if UIA selection fallback (`Ctrl+C`) must NOT be attempted.
    pub fn can_use_clipboard_fallback(
        &self,
        exe_name: &str,
        is_password_field: bool,
        is_elevated_target: bool,
    ) -> bool {
        if is_password_field || is_elevated_target || Self::is_terminal_exe(exe_name) {
            return false;
        }
        self.app_rule(exe_name) != AppRuleMode::Off
    }
}
