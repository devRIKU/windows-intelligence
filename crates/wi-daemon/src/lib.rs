//! Library entry point for `wi-daemon`.

pub mod pipe;
pub mod platform;
pub mod router;

pub use pipe::user_pipe_path;
pub use router::DaemonState;

#[cfg(test)]
mod tests {
    use super::*;
    use wi_privacy::{ClipboardFlags, PrivacyDecision};
    use wi_protocol::{methods, JsonRpcRequest, RequestId, SystemStatus};
    use wi_store::MemoryStore;

    #[test]
    fn generates_stable_sid_scoped_pipe_name() {
        let a = user_pipe_path("S-1-5-21-1000-2000-3000-1001");
        let b = user_pipe_path("S-1-5-21-1000-2000-3000-1001");
        let c = user_pipe_path("S-1-5-21-1000-2000-3000-1002");
        assert!(a.starts_with(r"\\.\pipe\wi-v1-"));
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    #[test]
    fn toggles_cloud_allowed_and_pause_clears_clipboard_buffer() {
        let mut daemon = DaemonState::new(MemoryStore::new());
        assert_eq!(daemon.current_status(), SystemStatus::LocalOnly);

        let dec = daemon.ingest_clipboard(
            "notepad.exe",
            ClipboardFlags::ordinary_copy(),
            "hello world",
            100,
        );
        assert_eq!(dec, PrivacyDecision::AllowLocalOnly);
        assert!(daemon.last_clipboard.is_some());

        let resp = daemon.handle_request(JsonRpcRequest::new(
            RequestId::Number(1),
            methods::SET_TOGGLE,
            serde_json::json!({ "key": "cloud_allowed", "value": true }),
        ));
        assert!(resp.error.is_none());
        assert_eq!(daemon.current_status(), SystemStatus::Ready);
        assert!(daemon.policy.kill_switch().allow_cloud_egress());

        let pause_resp = daemon.handle_request(JsonRpcRequest::new(
            RequestId::Number(2),
            methods::SET_PAUSED,
            serde_json::json!({ "paused": true }),
        ));
        assert!(pause_resp.error.is_none());
        assert_eq!(daemon.current_status(), SystemStatus::Paused);
        assert!(daemon.last_clipboard.is_none());
    }
}
