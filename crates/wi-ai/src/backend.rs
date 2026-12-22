//! SlmBackend abstraction (`llama.cpp` sidecar first) and hard Local-Only cloud egress guard.

use serde::{Deserialize, Serialize};
use thiserror::Error;
use wi_privacy::LocalOnlyKillSwitch;

#[derive(Debug, Error)]
pub enum AiError {
    #[error("cloud request blocked: Local-Only mode is active")]
    LocalOnlyBlocked,
    #[error("destination host {0} rejected: local sidecar must bind loopback only")]
    NonLoopbackSidecar(String),
    #[error("backend unavailable: {0}")]
    BackendUnavailable(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompletionRequest {
    pub system_prompt: String,
    pub user_prompt: String,
    pub max_tokens: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompletionResponse {
    pub text: String,
    pub route: String,
    pub model_id: String,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub latency_ms: u32,
}

/// Configuration for the lazy `wi-infer.exe` (`llama.cpp` server) loopback sidecar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalSidecarConfig {
    pub host: String,
    pub port: u16,
    pub bearer_token: String,
    pub model_id: String,
    pub unload_idle_ac_sec: u32,
    pub unload_idle_battery_sec: u32,
}

impl LocalSidecarConfig {
    pub fn validate_loopback(&self) -> Result<(), AiError> {
        let h = self.host.trim();
        if h == "127.0.0.1" || h == "::1" || h == "localhost" {
            Ok(())
        } else {
            Err(AiError::NonLoopbackSidecar(self.host.clone()))
        }
    }
}

impl Default for LocalSidecarConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_owned(),
            port: 0, // ephemeral OS-assigned port at runtime
            bearer_token: String::new(),
            model_id: "unloaded".to_owned(),
            unload_idle_ac_sec: 300,
            unload_idle_battery_sec: 90,
        }
    }
}

/// Trait implemented by `llama.cpp` sidecar first, and optionally ONNX Runtime GenAI later.
pub trait SlmBackend: Send + Sync {
    fn model_id(&self) -> &str;
    fn is_loaded(&self) -> bool;
    fn resident_mib(&self) -> Option<u32>;
    fn complete(&self, req: &CompletionRequest) -> Result<CompletionResponse, AiError>;
    fn unload(&mut self);
}

/// Hard transport-level gate checked *before* any DNS lookup or outbound HTTP call.
#[derive(Debug, Clone)]
pub struct CloudEgressGuard {
    kill_switch: LocalOnlyKillSwitch,
}

impl CloudEgressGuard {
    pub fn new(kill_switch: LocalOnlyKillSwitch) -> Self {
        Self { kill_switch }
    }

    pub fn check_outbound_allowed(&self, destination_domain: &str) -> Result<(), AiError> {
        if self.kill_switch.allow_cloud_egress() {
            Ok(())
        } else {
            let _ = destination_domain;
            Err(AiError::LocalOnlyBlocked)
        }
    }
}
