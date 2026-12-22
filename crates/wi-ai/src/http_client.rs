//! Pure-safe HTTP inference client using `ureq` (Windows SChannel `native-tls`).
//!
//! - Ollama / local `llama.cpp` sidecar strictly requires loopback (`127.0.0.1` / `localhost` / `::1`).
//! - Cloud BYOK (OpenAI-compatible / Anthropic) is gated by `CloudEgressGuard` *before* any DNS lookup.
//! - All outputs pass through `wi_privacy::sanitize_markdown_output`.

use crate::backend::{AiError, CloudEgressGuard, CompletionResponse};
use crate::transforms::estimate_tokens;
use std::time::{Duration, Instant};
use wi_privacy::sanitize_markdown_output;
use wi_protocol::CloudProvider;

pub fn is_loopback_url(url: &str) -> bool {
    let trimmed = url.trim().to_ascii_lowercase();
    let without_scheme = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
        .unwrap_or(&trimmed);
    let host_port = without_scheme.split('/').next().unwrap_or("");
    let host = if host_port.starts_with('[') {
        host_port
            .split(']')
            .next()
            .unwrap_or("")
            .trim_start_matches('[')
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    host == "127.0.0.1" || host == "localhost" || host == "::1"
}

fn build_agent(timeout_secs: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(timeout_secs)))
        .build()
        .into()
}

/// Probe local Ollama server (`GET /api/tags`). Returns installed model names.
pub fn probe_ollama_models(base_url: &str) -> Result<Vec<String>, AiError> {
    if !is_loopback_url(base_url) {
        return Err(AiError::NonLoopbackSidecar(base_url.to_owned()));
    }
    let url = format!("{}/api/tags", base_url.trim_end_matches('/'));
    let agent = build_agent(2);
    let mut resp = agent
        .get(&url)
        .call()
        .map_err(|e| AiError::BackendUnavailable(e.to_string()))?;
    let json: serde_json::Value = resp
        .body_mut()
        .read_json()
        .map_err(|e| AiError::BackendUnavailable(e.to_string()))?;
    let models = json
        .get("models")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|m| m.get("name").and_then(|n| n.as_str()).map(str::to_owned))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Ok(models)
}

/// Send a non-streaming chat request to loopback Ollama (`POST /api/chat`).
pub fn chat_ollama(
    base_url: &str,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<CompletionResponse, AiError> {
    if !is_loopback_url(base_url) {
        return Err(AiError::NonLoopbackSidecar(base_url.to_owned()));
    }
    let started = Instant::now();
    let url = format!("{}/api/chat", base_url.trim_end_matches('/'));
    let payload = serde_json::json!({
        "model": model,
        "stream": false,
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_prompt }
        ]
    });
    let agent = build_agent(60);
    let mut resp = agent
        .post(&url)
        .send_json(&payload)
        .map_err(|e| AiError::BackendUnavailable(e.to_string()))?;
    let json: serde_json::Value = resp
        .body_mut()
        .read_json()
        .map_err(|e| AiError::BackendUnavailable(e.to_string()))?;
    let raw_text = json
        .get("message")
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())
        .ok_or_else(|| {
            AiError::BackendUnavailable("missing message.content in Ollama reply".to_owned())
        })?;
    let tokens_in = json
        .get("prompt_eval_count")
        .and_then(|v| v.as_u64())
        .unwrap_or_else(|| estimate_tokens(system_prompt) + estimate_tokens(user_prompt));
    let tokens_out = json
        .get("eval_count")
        .and_then(|v| v.as_u64())
        .unwrap_or_else(|| estimate_tokens(raw_text));
    Ok(CompletionResponse {
        text: sanitize_markdown_output(raw_text),
        route: "ollama".to_owned(),
        model_id: model.to_owned(),
        tokens_in,
        tokens_out,
        latency_ms: started.elapsed().as_millis() as u32,
    })
}

/// Send a chat request to an opt-in BYOK cloud provider, strictly gated by `CloudEgressGuard`.
pub fn chat_cloud(
    guard: &CloudEgressGuard,
    provider: CloudProvider,
    base_url: &str,
    api_key: &str,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<CompletionResponse, AiError> {
    guard.check_outbound_allowed(base_url)?;
    if api_key.trim().is_empty() {
        return Err(AiError::BackendUnavailable(
            "Cloud API key is not configured in Settings".to_owned(),
        ));
    }

    let started = Instant::now();
    let trimmed_base = base_url.trim_end_matches('/');
    let agent = build_agent(60);

    match provider {
        CloudProvider::OpenAiCompatible => {
            let url = format!("{trimmed_base}/v1/chat/completions");
            let payload = serde_json::json!({
                "model": model,
                "messages": [
                    { "role": "system", "content": system_prompt },
                    { "role": "user", "content": user_prompt }
                ]
            });
            let mut resp = agent
                .post(&url)
                .header("Authorization", &format!("Bearer {}", api_key.trim()))
                .send_json(&payload)
                .map_err(|e| AiError::BackendUnavailable(e.to_string()))?;
            let json: serde_json::Value = resp
                .body_mut()
                .read_json()
                .map_err(|e| AiError::BackendUnavailable(e.to_string()))?;
            let raw_text = json
                .get("choices")
                .and_then(|c| c.get(0))
                .and_then(|c| c.get("message"))
                .and_then(|m| m.get("content"))
                .and_then(|c| c.as_str())
                .ok_or_else(|| {
                    AiError::BackendUnavailable("missing choices[0].message.content".to_owned())
                })?;
            let tokens_in = json
                .get("usage")
                .and_then(|u| u.get("prompt_tokens"))
                .and_then(|v| v.as_u64())
                .unwrap_or_else(|| estimate_tokens(system_prompt) + estimate_tokens(user_prompt));
            let tokens_out = json
                .get("usage")
                .and_then(|u| u.get("completion_tokens"))
                .and_then(|v| v.as_u64())
                .unwrap_or_else(|| estimate_tokens(raw_text));
            Ok(CompletionResponse {
                text: sanitize_markdown_output(raw_text),
                route: "cloud".to_owned(),
                model_id: model.to_owned(),
                tokens_in,
                tokens_out,
                latency_ms: started.elapsed().as_millis() as u32,
            })
        }
        CloudProvider::Anthropic => {
            let url = format!("{trimmed_base}/v1/messages");
            let payload = serde_json::json!({
                "model": model,
                "max_tokens": 1024,
                "system": system_prompt,
                "messages": [
                    { "role": "user", "content": user_prompt }
                ]
            });
            let mut resp = agent
                .post(&url)
                .header("x-api-key", api_key.trim())
                .header("anthropic-version", "2023-06-01")
                .send_json(&payload)
                .map_err(|e| AiError::BackendUnavailable(e.to_string()))?;
            let json: serde_json::Value = resp
                .body_mut()
                .read_json()
                .map_err(|e| AiError::BackendUnavailable(e.to_string()))?;
            let raw_text = json
                .get("content")
                .and_then(|c| c.get(0))
                .and_then(|b| b.get("text"))
                .and_then(|t| t.as_str())
                .ok_or_else(|| {
                    AiError::BackendUnavailable(
                        "missing content[0].text in Anthropic reply".to_owned(),
                    )
                })?;
            let tokens_in = json
                .get("usage")
                .and_then(|u| u.get("input_tokens"))
                .and_then(|v| v.as_u64())
                .unwrap_or_else(|| estimate_tokens(system_prompt) + estimate_tokens(user_prompt));
            let tokens_out = json
                .get("usage")
                .and_then(|u| u.get("output_tokens"))
                .and_then(|v| v.as_u64())
                .unwrap_or_else(|| estimate_tokens(raw_text));
            Ok(CompletionResponse {
                text: sanitize_markdown_output(raw_text),
                route: "cloud".to_owned(),
                model_id: model.to_owned(),
                tokens_in,
                tokens_out,
                latency_ms: started.elapsed().as_millis() as u32,
            })
        }
    }
}
