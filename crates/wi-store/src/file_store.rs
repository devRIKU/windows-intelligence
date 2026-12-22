//! Atomic JSON-file VaultStore implementation so state persists across restarts on Windows & Linux.
//!
//! Only post-privacy-filter, secret-redacted data is ever passed here.
//! Phase 1b replaces the backing file with whole-DB SQLite3MC (ChaCha20-Poly1305) + DPAPI.

use crate::store::{estimate_reading_time_saved_sec, StoreError, VaultStore};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use wi_protocol::{ActivityEntry, ChatMessage, StatsSnapshot, SummaryKind, SummaryRecord};

const MAX_SUMMARIES: usize = 200;
const MAX_CHAT_MESSAGES: usize = 200;
const MAX_ACTIVITY_ENTRIES: usize = 200;
const MAX_LATENCY_SAMPLES: usize = 256;

#[derive(Debug, Default, Serialize, Deserialize)]
struct PersistedVault {
    summaries: Vec<SummaryRecord>,
    chat: Vec<ChatMessage>,
    activity: Vec<ActivityEntry>,
    latencies: Vec<u32>,
    stats: StatsSnapshot,
}

#[derive(Debug)]
pub struct FileStore {
    path: PathBuf,
    data: PersistedVault,
}

impl FileStore {
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let path = path.into();
        let data = if path.exists() {
            let raw = fs::read_to_string(&path).map_err(|e| StoreError::Backend(e.to_string()))?;
            serde_json::from_str(&raw).unwrap_or_default()
        } else {
            PersistedVault::default()
        };
        Ok(Self { path, data })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn flush(&self) -> Result<(), StoreError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| StoreError::Backend(e.to_string()))?;
        }
        let tmp = self.path.with_extension("json.tmp");
        let bytes = serde_json::to_vec_pretty(&self.data)
            .map_err(|e| StoreError::Backend(e.to_string()))?;
        fs::write(&tmp, bytes).map_err(|e| StoreError::Backend(e.to_string()))?;
        fs::rename(&tmp, &self.path).map_err(|e| StoreError::Backend(e.to_string()))?;
        Ok(())
    }

    fn median_latency(&self) -> u32 {
        if self.data.latencies.is_empty() {
            return 0;
        }
        let mut sorted = self.data.latencies.clone();
        sorted.sort_unstable();
        sorted[sorted.len() / 2]
    }
}

impl VaultStore for FileStore {
    fn put_summary(&mut self, summary: SummaryRecord) -> Result<(), StoreError> {
        self.data.summaries.retain(|s| s.id != summary.id);
        self.data.summaries.push(summary);
        self.data
            .summaries
            .sort_by_key(|a| std::cmp::Reverse(a.generated_at_unix));
        self.data.summaries.truncate(MAX_SUMMARIES);
        self.flush()
    }

    fn list_summaries(&self, kind: Option<SummaryKind>) -> Result<Vec<SummaryRecord>, StoreError> {
        Ok(self
            .data
            .summaries
            .iter()
            .filter(|s| kind.is_none_or(|k| s.kind == k))
            .cloned()
            .collect())
    }

    fn delete_summary(&mut self, id: &str) -> Result<(), StoreError> {
        let before = self.data.summaries.len();
        self.data.summaries.retain(|s| s.id != id);
        if self.data.summaries.len() == before {
            return Err(StoreError::SummaryNotFound(id.to_owned()));
        }
        self.flush()
    }

    fn mark_summary_opened(
        &mut self,
        id: &str,
        now_unix: i64,
    ) -> Result<SummaryRecord, StoreError> {
        let rec = self
            .data
            .summaries
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| StoreError::SummaryNotFound(id.to_owned()))?;
        let first_engagement = rec.opened_at_unix.is_none() && rec.copied_at_unix.is_none();
        let words_in = rec.words_input;
        let words_out = rec.words_output;
        if rec.opened_at_unix.is_none() {
            rec.opened_at_unix = Some(now_unix);
            self.data.stats.summaries_opened += 1;
        }
        let cloned = rec.clone();
        if first_engagement {
            self.data.stats.est_reading_time_saved_sec +=
                estimate_reading_time_saved_sec(words_in, words_out);
        }
        self.flush()?;
        Ok(cloned)
    }

    fn mark_summary_copied(
        &mut self,
        id: &str,
        now_unix: i64,
    ) -> Result<SummaryRecord, StoreError> {
        let rec = self
            .data
            .summaries
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| StoreError::SummaryNotFound(id.to_owned()))?;
        let first_engagement = rec.opened_at_unix.is_none() && rec.copied_at_unix.is_none();
        let words_in = rec.words_input;
        let words_out = rec.words_output;
        if rec.copied_at_unix.is_none() {
            rec.copied_at_unix = Some(now_unix);
            self.data.stats.summaries_copied += 1;
        }
        let cloned = rec.clone();
        if first_engagement {
            self.data.stats.est_reading_time_saved_sec +=
                estimate_reading_time_saved_sec(words_in, words_out);
        }
        self.flush()?;
        Ok(cloned)
    }

    fn append_chat(&mut self, msg: ChatMessage) -> Result<(), StoreError> {
        self.data.chat.push(msg);
        if self.data.chat.len() > MAX_CHAT_MESSAGES {
            let overflow = self.data.chat.len() - MAX_CHAT_MESSAGES;
            self.data.chat.drain(0..overflow);
        }
        self.flush()
    }

    fn list_chat(&self) -> Result<Vec<ChatMessage>, StoreError> {
        Ok(self.data.chat.clone())
    }

    fn clear_chat(&mut self) -> Result<(), StoreError> {
        self.data.chat.clear();
        self.flush()
    }

    fn log_activity(&mut self, entry: ActivityEntry) -> Result<(), StoreError> {
        self.data.activity.push(entry);
        if self.data.activity.len() > MAX_ACTIVITY_ENTRIES {
            let overflow = self.data.activity.len() - MAX_ACTIVITY_ENTRIES;
            self.data.activity.drain(0..overflow);
        }
        self.flush()
    }

    fn list_activity(&self) -> Result<Vec<ActivityEntry>, StoreError> {
        let mut out = self.data.activity.clone();
        out.reverse();
        Ok(out)
    }

    fn record_request(
        &mut self,
        is_cloud: bool,
        tokens_in: u64,
        tokens_out: u64,
        latency_ms: u32,
    ) -> Result<(), StoreError> {
        if is_cloud {
            self.data.stats.requests_cloud += 1;
        } else {
            self.data.stats.requests_local += 1;
        }
        self.data.stats.tokens_in += tokens_in;
        self.data.stats.tokens_out += tokens_out;
        self.data.latencies.push(latency_ms);
        if self.data.latencies.len() > MAX_LATENCY_SAMPLES {
            let overflow = self.data.latencies.len() - MAX_LATENCY_SAMPLES;
            self.data.latencies.drain(0..overflow);
        }
        self.data.stats.median_latency_ms = self.median_latency();
        self.flush()
    }

    fn stats_snapshot(&self) -> Result<StatsSnapshot, StoreError> {
        Ok(self.data.stats.clone())
    }

    fn reset_stats(&mut self) -> Result<(), StoreError> {
        self.data.stats = StatsSnapshot::default();
        self.data.latencies.clear();
        self.flush()
    }

    fn delete_all_data(&mut self) -> Result<(), StoreError> {
        self.data = PersistedVault::default();
        if self.path.exists() {
            fs::remove_file(&self.path).map_err(|e| StoreError::Backend(e.to_string()))?;
        }
        Ok(())
    }
}
