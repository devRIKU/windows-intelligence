//! Shared IPC protocol crate for `windows-intelligence`.

pub mod hotkeys;
pub mod rpc;
pub mod types;

pub use hotkeys::{default_hotkeys, HotkeyAction, HotkeyBinding};
pub use rpc::{
    decode_frame, encode_frame, error_codes, methods, FrameError, JsonRpcError, JsonRpcRequest,
    JsonRpcResponse, RequestId, JSONRPC_VERSION, MAX_FRAME_BYTES,
};
pub use types::{
    ActiveAppInfo, ActivityEntry, AmbientToggles, AppRuleMode, ChatMessage, ChatRole,
    ClipboardPreview, CloudProvider, ComputeStatus, ControlCenterState, ExplorerInvokeParams,
    ExplorerVerb, SettingsView, StatsSnapshot, StatsWindow, SummaryKind, SummaryRecord,
    SystemStatus,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn roundtrips_framed_json_rpc_request() {
        let req = JsonRpcRequest::new(
            RequestId::Number(7),
            methods::SET_APP_RULE,
            serde_json::json!({ "process_name": "Code.exe", "mode": "on" }),
        );
        let bytes = encode_frame(&req).expect("encode frame");
        let decoded: JsonRpcRequest = decode_frame(&bytes).expect("decode frame");
        assert_eq!(req, decoded);
    }

    #[test]
    fn rejects_truncated_and_oversized_frames() {
        assert!(matches!(
            decode_frame::<JsonRpcRequest>(&[1, 2]),
            Err(FrameError::Truncated { .. })
        ));
        let mut fake = (MAX_FRAME_BYTES as u32 + 1).to_le_bytes().to_vec();
        fake.extend_from_slice(b"{}");
        assert!(matches!(
            decode_frame::<JsonRpcRequest>(&fake),
            Err(FrameError::FrameTooLarge(_))
        ));
    }

    #[test]
    fn default_hotkeys_are_unique_and_avoid_altgr_and_ide_clashes() {
        let bindings = default_hotkeys();
        let mut seen = HashSet::new();
        for binding in &bindings {
            assert!(
                seen.insert(&binding.chord),
                "duplicate chord: {}",
                binding.chord
            );
            if binding.global {
                assert!(
                    !binding.chord.starts_with("Ctrl+Alt+"),
                    "global chord must not use AltGr-conflicting Ctrl+Alt: {}",
                    binding.chord
                );
                assert_ne!(binding.chord, "Ctrl+Shift+Space");
            }
        }
    }
}
