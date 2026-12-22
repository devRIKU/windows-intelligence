//! Unified, conflict-checked hotkey definitions aligned with the approved blueprint.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HotkeyAction {
    QuickPill,
    ControlCenter,
    ChatCenter,
    PanicPause,
    TabChat,
    TabSummaries,
    TabStats,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HotkeyBinding {
    pub action: HotkeyAction,
    pub chord: String,
    pub global: bool,
    pub note: String,
}

/// Default bindings verified to avoid `Ctrl+Shift+Space` (IDE/IME) and `Ctrl+Alt+*` (AltGr).
pub fn default_hotkeys() -> Vec<HotkeyBinding> {
    vec![
        HotkeyBinding {
            action: HotkeyAction::QuickPill,
            chord: "Win+Alt+Space".to_owned(),
            global: true,
            note: "Conflict-checked at startup; rebindable if Game Bar or PowerToys holds it."
                .to_owned(),
        },
        HotkeyBinding {
            action: HotkeyAction::ControlCenter,
            chord: "Win+Shift+I".to_owned(),
            global: true,
            note: "Compact anchored Control Center flyout.".to_owned(),
        },
        HotkeyBinding {
            action: HotkeyAction::ChatCenter,
            chord: "Win+Shift+C".to_owned(),
            global: true,
            note: "Rebindable if PowerToys Color Picker holds it.".to_owned(),
        },
        HotkeyBinding {
            action: HotkeyAction::PanicPause,
            chord: "Win+Shift+P".to_owned(),
            global: true,
            note: "Replaces international AltGr-conflicting Ctrl+Alt+P.".to_owned(),
        },
        HotkeyBinding {
            action: HotkeyAction::TabChat,
            chord: "Ctrl+1".to_owned(),
            global: false,
            note: "Focused Chat Center tab shortcut.".to_owned(),
        },
        HotkeyBinding {
            action: HotkeyAction::TabSummaries,
            chord: "Ctrl+2".to_owned(),
            global: false,
            note: "Focused Chat Center tab shortcut.".to_owned(),
        },
        HotkeyBinding {
            action: HotkeyAction::TabStats,
            chord: "Ctrl+3".to_owned(),
            global: false,
            note: "Focused Chat Center tab shortcut.".to_owned(),
        },
    ]
}
