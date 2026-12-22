//! Shared domain DTOs for Control Center, Chat Center, Summaries, Stats, Settings, and Explorer verbs.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SystemStatus {
    Ready,
    Working,
    LocalOnly,
    Paused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AppRuleMode {
    On,
    Ask,
    Off,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AmbientToggles {
    pub clipboard_assist: bool,
    pub explorer_menu: bool,
    pub auto_summarize: bool,
    pub cloud_allowed: bool,
    /// Warm resident UI by default; opt-in Low-RAM mode trades ~1s cold launch for 0 MB idle UI.
    pub low_ram_ui_mode: bool,
}

impl Default for AmbientToggles {
    fn default() -> Self {
        Self {
            clipboard_assist: true,
            explorer_menu: true,
            auto_summarize: false,
            cloud_allowed: false,
            low_ram_ui_mode: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ComputeStatus {
    pub route_label: String,
    pub model_id: Option<String>,
    pub loaded: bool,
    /// Honest runtime memory in MiB (`None` when unloaded; never fabricate placeholder numbers).
    pub resident_mib: Option<u32>,
}

impl Default for ComputeStatus {
    fn default() -> Self {
        Self {
            route_label: "Local · Tier 0".to_owned(),
            model_id: None,
            loaded: false,
            resident_mib: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ActiveAppInfo {
    pub process_name: String,
    pub rule: AppRuleMode,
    pub protected_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ClipboardPreview {
    pub kind: String,
    pub preview_text: String,
    pub captured_at_unix: i64,
}

/// Complete payload driving the minimalist `380 x ~520` Control Center flyout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ControlCenterState {
    pub status: SystemStatus,
    pub toggles: AmbientToggles,
    pub compute: ComputeStatus,
    pub active_app: Option<ActiveAppInfo>,
    pub last_clipboard: Option<ClipboardPreview>,
    pub hotkey_conflicts: Vec<String>,
}

/// v1 keeps strictly 3 summary kinds (weekly & notification digests deferred).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SummaryKind {
    DailyDigest,
    FileOrSelection,
    Thread,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SummaryRecord {
    pub id: String,
    pub kind: SummaryKind,
    pub title: String,
    pub body_md: String,
    pub source_label: String,
    pub route: String,
    pub words_input: u32,
    pub words_output: u32,
    pub opened_at_unix: Option<i64>,
    pub copied_at_unix: Option<i64>,
    pub generated_at_unix: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StatsWindow {
    Days7,
    Days30,
    AllTime,
}

/// Strictly 8 honest counters for Chat Center's Stats tab (no fake kWh, hard $ cap, or TOP APPS).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StatsSnapshot {
    pub requests_local: u64,
    pub requests_cloud: u64,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub summaries_opened: u64,
    pub summaries_copied: u64,
    pub median_latency_ms: u32,
    /// Counted ONLY when a summary is actually opened or copied.
    pub est_reading_time_saved_sec: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChatRole {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChatMessage {
    pub id: String,
    pub role: ChatRole,
    pub content_md: String,
    pub route: String,
    pub latency_ms: Option<u32>,
    pub created_at_unix: i64,
}

/// Plain rotating activity metadata entry (never contains raw clipboard/file/chat text).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ActivityEntry {
    pub ts_unix: i64,
    pub action: String,
    pub target_category: String,
    pub route: String,
    pub bytes_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CloudProvider {
    OpenAiCompatible,
    Anthropic,
}

/// User-facing settings snapshot (never exposes stored plaintext API key back to UI).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SettingsView {
    pub ollama_url: String,
    pub ollama_model: String,
    pub ollama_models_detected: Vec<String>,
    pub cloud_provider: CloudProvider,
    pub cloud_base_url: String,
    pub cloud_model: String,
    pub cloud_api_key_set: bool,
    pub low_ram_ui_mode: bool,
    pub vault_path: String,
}

impl Default for SettingsView {
    fn default() -> Self {
        Self {
            ollama_url: "http://127.0.0.1:11434".to_owned(),
            ollama_model: String::new(),
            ollama_models_detected: Vec::new(),
            cloud_provider: CloudProvider::OpenAiCompatible,
            cloud_base_url: "https://api.openai.com".to_owned(),
            cloud_model: "gpt-4o-mini".to_owned(),
            cloud_api_key_set: false,
            low_ram_ui_mode: false,
            vault_path: String::new(),
        }
    }
}

/// Maximum 4 safe File Explorer context-menu verbs for v1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExplorerVerb {
    Summarize,
    RedactAndCopy,
    AskInChat,
    SummarizeSelected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExplorerInvokeParams {
    pub verb: ExplorerVerb,
    pub paths: Vec<String>,
}
