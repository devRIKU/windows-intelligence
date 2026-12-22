//! Platform integration trait boundaries.
//!
//! Phase 1 implements Windows Win32/WinRT bindings behind `#[cfg(windows)]`
//! (tray icon, RegisterHotKey, WM_CLIPBOARDUPDATE, UIA, DPAPI, SQLite3MC, COM ExeServer).

use wi_protocol::HotkeyBinding;

pub trait HotkeyRegistrar {
    /// Attempts to register global bindings and returns human-readable conflict labels.
    fn register_global(&mut self, bindings: &[HotkeyBinding]) -> Vec<String>;
}

pub struct StubHotkeyRegistrar;

impl HotkeyRegistrar for StubHotkeyRegistrar {
    fn register_global(&mut self, _bindings: &[HotkeyBinding]) -> Vec<String> {
        Vec::new()
    }
}
