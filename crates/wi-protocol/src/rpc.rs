//! JSON-RPC 2.0 wire envelopes and 4-byte little-endian length-prefixed framing.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// JSON-RPC version string required on every envelope.
pub const JSONRPC_VERSION: &str = "2.0";

/// Hard upper bound for a single IPC message frame (16 MiB).
pub const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;

/// Protocol error codes (application codes follow JSON-RPC reserved range).
pub mod error_codes {
    pub const PARSE_ERROR: i32 = -32700;
    pub const INVALID_REQUEST: i32 = -32600;
    pub const METHOD_NOT_FOUND: i32 = -32601;
    pub const INVALID_PARAMS: i32 = -32602;
    pub const INTERNAL_ERROR: i32 = -32603;

    pub const LOCAL_ONLY_BLOCKED: i32 = -32001;
    pub const PRIVACY_BLOCKED: i32 = -32002;
    pub const PAUSED: i32 = -32003;
    pub const MODEL_UNLOADED: i32 = -32004;
    pub const UNAUTHORIZED_PEER: i32 = -32005;
}

/// Canonical IPC method names shared between `wi-daemon` and the UI shell.
pub mod methods {
    pub const GET_STATE: &str = "control.get_state";
    pub const SET_TOGGLE: &str = "control.set_toggle";
    pub const SET_PAUSED: &str = "control.set_paused";
    pub const SET_APP_RULE: &str = "control.set_app_rule";
    pub const LIST_APP_RULES: &str = "control.list_app_rules";
    pub const ASK_QUICK: &str = "ai.ask_quick";
    pub const PROBE_LOCAL_AI: &str = "ai.probe_local";
    pub const CLIPBOARD_ACTION: &str = "clipboard.action";
    pub const FILE_SUMMARIZE: &str = "file.summarize";
    pub const CHAT_LIST: &str = "chat.list";
    pub const CHAT_SEND: &str = "chat.send";
    pub const CHAT_CLEAR: &str = "chat.clear";
    pub const LIST_SUMMARIES: &str = "summaries.list";
    pub const MARK_SUMMARY_OPENED: &str = "summaries.mark_opened";
    pub const MARK_SUMMARY_COPIED: &str = "summaries.mark_copied";
    pub const DELETE_SUMMARY: &str = "summaries.delete";
    pub const GENERATE_DIGEST: &str = "summaries.generate_digest";
    pub const GET_STATS: &str = "stats.get";
    pub const RESET_STATS: &str = "stats.reset";
    pub const GET_SETTINGS: &str = "settings.get";
    pub const UPDATE_SETTINGS: &str = "settings.update";
    pub const LIST_ACTIVITY: &str = "activity.list";
    pub const DELETE_ALL_DATA: &str = "data.delete_all";
    pub const EXPLORER_INVOKE: &str = "explorer.invoke";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum RequestId {
    Number(u64),
    String(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    pub id: RequestId,
    pub method: String,
    #[serde(default)]
    pub params: serde_json::Value,
}

impl JsonRpcRequest {
    pub fn new(id: RequestId, method: impl Into<String>, params: serde_json::Value) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_owned(),
            id,
            method: method.into(),
            params,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct JsonRpcError {
    pub code: i32,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

impl JsonRpcError {
    pub fn new(code: i32, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    pub id: Option<RequestId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

impl JsonRpcResponse {
    pub fn ok(id: RequestId, result: serde_json::Value) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_owned(),
            id: Some(id),
            result: Some(result),
            error: None,
        }
    }

    pub fn err(id: Option<RequestId>, error: JsonRpcError) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_owned(),
            id,
            result: None,
            error: Some(error),
        }
    }
}

#[derive(Debug, Error)]
pub enum FrameError {
    #[error("frame size {0} exceeds maximum {MAX_FRAME_BYTES} bytes")]
    FrameTooLarge(usize),
    #[error("incomplete frame: expected {expected} bytes, got {actual}")]
    Truncated { expected: usize, actual: usize },
    #[error("invalid JSON payload: {0}")]
    Json(#[from] serde_json::Error),
}

/// Encode any JSON-serializable payload with a 4-byte LE length prefix.
pub fn encode_frame<T: Serialize>(value: &T) -> Result<Vec<u8>, FrameError> {
    let payload = serde_json::to_vec(value)?;
    if payload.len() > MAX_FRAME_BYTES {
        return Err(FrameError::FrameTooLarge(payload.len()));
    }
    let len = payload.len() as u32;
    let mut out = Vec::with_capacity(4 + payload.len());
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&payload);
    Ok(out)
}

/// Decode a single 4-byte LE length-prefixed frame from a complete buffer.
pub fn decode_frame<T: for<'de> Deserialize<'de>>(bytes: &[u8]) -> Result<T, FrameError> {
    if bytes.len() < 4 {
        return Err(FrameError::Truncated {
            expected: 4,
            actual: bytes.len(),
        });
    }
    let len = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(FrameError::FrameTooLarge(len));
    }
    let expected_total = 4 + len;
    if bytes.len() < expected_total {
        return Err(FrameError::Truncated {
            expected: expected_total,
            actual: bytes.len(),
        });
    }
    Ok(serde_json::from_slice(&bytes[4..expected_total])?)
}
