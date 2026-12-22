//! JSON-RPC 2.0 dispatcher wiring `wi-privacy`, `wi-store`, and `wi-ai`.

use serde::Deserialize;
use wi_privacy::{ClipboardFlags, LocalOnlyKillSwitch, PolicyEngine, PrivacyDecision};
use wi_protocol::{
    error_codes, methods, ActiveAppInfo, AmbientToggles, AppRuleMode, ClipboardPreview,
    ComputeStatus, ControlCenterState, JsonRpcError, JsonRpcRequest, JsonRpcResponse, SummaryKind,
    SystemStatus,
};
use wi_store::VaultStore;

pub struct DaemonState<S: VaultStore> {
    pub paused: bool,
    pub toggles: AmbientToggles,
    pub compute: ComputeStatus,
    pub active_app_exe: Option<String>,
    pub last_clipboard: Option<ClipboardPreview>,
    pub hotkey_conflicts: Vec<String>,
    pub policy: PolicyEngine,
    pub store: S,
}

impl<S: VaultStore> DaemonState<S> {
    pub fn new(store: S) -> Self {
        let kill_switch = LocalOnlyKillSwitch::new(true); // Local-Only by default
        Self {
            paused: false,
            toggles: AmbientToggles::default(),
            compute: ComputeStatus::default(),
            active_app_exe: None,
            last_clipboard: None,
            hotkey_conflicts: Vec::new(),
            policy: PolicyEngine::new(kill_switch),
            store,
        }
    }

    pub fn current_status(&self) -> SystemStatus {
        if self.paused {
            SystemStatus::Paused
        } else if self.policy.kill_switch().is_local_only() {
            SystemStatus::LocalOnly
        } else {
            SystemStatus::Ready
        }
    }

    pub fn control_center_state(&self) -> ControlCenterState {
        let active_app = self.active_app_exe.as_ref().map(|exe| ActiveAppInfo {
            process_name: exe.clone(),
            rule: self.policy.app_rule(exe),
            protected_default: PolicyEngine::is_protected_default(exe),
        });
        ControlCenterState {
            status: self.current_status(),
            toggles: self.toggles.clone(),
            compute: self.compute.clone(),
            active_app,
            last_clipboard: self.last_clipboard.clone(),
            hotkey_conflicts: self.hotkey_conflicts.clone(),
        }
    }

    /// Silent clipboard ingestion: drops secrets/excluded items with zero UI notification.
    pub fn ingest_clipboard(
        &mut self,
        owner_exe: &str,
        flags: ClipboardFlags,
        text: &str,
        now_unix: i64,
    ) -> PrivacyDecision {
        if self.paused || !self.toggles.clipboard_assist {
            return PrivacyDecision::DropSilent("paused_or_disabled");
        }
        let decision = self.policy.evaluate_clipboard(owner_exe, flags, text);
        if matches!(
            decision,
            PrivacyDecision::Allow | PrivacyDecision::AllowLocalOnly
        ) {
            let kind = format!("{:?}", wi_ai::classify_text(text));
            let preview_text: String = text.trim().chars().take(120).collect();
            self.last_clipboard = Some(ClipboardPreview {
                kind,
                preview_text,
                captured_at_unix: now_unix,
            });
        }
        decision
    }

    pub fn handle_request(&mut self, req: JsonRpcRequest) -> JsonRpcResponse {
        match req.method.as_str() {
            methods::GET_STATE => {
                let state = self.control_center_state();
                JsonRpcResponse::ok(
                    req.id,
                    serde_json::to_value(state).unwrap_or(serde_json::Value::Null),
                )
            }
            methods::SET_PAUSED => {
                #[derive(Deserialize)]
                struct Params {
                    paused: bool,
                }
                match serde_json::from_value::<Params>(req.params) {
                    Ok(p) => {
                        self.paused = p.paused;
                        if p.paused {
                            self.last_clipboard = None;
                        }
                        JsonRpcResponse::ok(
                            req.id,
                            serde_json::to_value(self.control_center_state())
                                .unwrap_or(serde_json::Value::Null),
                        )
                    }
                    Err(e) => JsonRpcResponse::err(
                        Some(req.id),
                        JsonRpcError::new(error_codes::INVALID_PARAMS, e.to_string()),
                    ),
                }
            }
            methods::SET_TOGGLE => {
                #[derive(Deserialize)]
                struct Params {
                    key: String,
                    value: bool,
                }
                match serde_json::from_value::<Params>(req.params) {
                    Ok(p) => {
                        match p.key.as_str() {
                            "clipboard_assist" => self.toggles.clipboard_assist = p.value,
                            "explorer_menu" => self.toggles.explorer_menu = p.value,
                            "auto_summarize" => self.toggles.auto_summarize = p.value,
                            "cloud_allowed" => {
                                self.toggles.cloud_allowed = p.value;
                                self.policy.kill_switch().set_local_only(!p.value);
                                self.compute.route_label = if p.value {
                                    "Cloud Allowed".to_owned()
                                } else {
                                    "Local".to_owned()
                                };
                            }
                            "low_ram_ui_mode" => self.toggles.low_ram_ui_mode = p.value,
                            other => {
                                return JsonRpcResponse::err(
                                    Some(req.id),
                                    JsonRpcError::new(
                                        error_codes::INVALID_PARAMS,
                                        format!("unknown toggle key: {other}"),
                                    ),
                                );
                            }
                        }
                        JsonRpcResponse::ok(
                            req.id,
                            serde_json::to_value(self.control_center_state())
                                .unwrap_or(serde_json::Value::Null),
                        )
                    }
                    Err(e) => JsonRpcResponse::err(
                        Some(req.id),
                        JsonRpcError::new(error_codes::INVALID_PARAMS, e.to_string()),
                    ),
                }
            }
            methods::SET_APP_RULE => {
                #[derive(Deserialize)]
                struct Params {
                    process_name: String,
                    mode: AppRuleMode,
                }
                match serde_json::from_value::<Params>(req.params) {
                    Ok(p) => {
                        self.policy.set_app_rule(&p.process_name, p.mode);
                        JsonRpcResponse::ok(
                            req.id,
                            serde_json::to_value(self.control_center_state())
                                .unwrap_or(serde_json::Value::Null),
                        )
                    }
                    Err(e) => JsonRpcResponse::err(
                        Some(req.id),
                        JsonRpcError::new(error_codes::INVALID_PARAMS, e.to_string()),
                    ),
                }
            }
            methods::LIST_SUMMARIES => {
                #[derive(Deserialize, Default)]
                struct Params {
                    kind: Option<SummaryKind>,
                }
                let kind = serde_json::from_value::<Params>(req.params)
                    .unwrap_or_default()
                    .kind;
                match self.store.list_summaries(kind) {
                    Ok(list) => JsonRpcResponse::ok(
                        req.id,
                        serde_json::to_value(list).unwrap_or(serde_json::Value::Null),
                    ),
                    Err(e) => JsonRpcResponse::err(
                        Some(req.id),
                        JsonRpcError::new(error_codes::INTERNAL_ERROR, e.to_string()),
                    ),
                }
            }
            methods::GET_STATS => match self.store.stats_snapshot() {
                Ok(snap) => JsonRpcResponse::ok(
                    req.id,
                    serde_json::to_value(snap).unwrap_or(serde_json::Value::Null),
                ),
                Err(e) => JsonRpcResponse::err(
                    Some(req.id),
                    JsonRpcError::new(error_codes::INTERNAL_ERROR, e.to_string()),
                ),
            },
            methods::RESET_STATS => match self.store.reset_stats() {
                Ok(()) => JsonRpcResponse::ok(req.id, serde_json::json!({ "ok": true })),
                Err(e) => JsonRpcResponse::err(
                    Some(req.id),
                    JsonRpcError::new(error_codes::INTERNAL_ERROR, e.to_string()),
                ),
            },
            unknown => JsonRpcResponse::err(
                Some(req.id),
                JsonRpcError::new(
                    error_codes::METHOD_NOT_FOUND,
                    format!("method not found: {unknown}"),
                ),
            ),
        }
    }
}
