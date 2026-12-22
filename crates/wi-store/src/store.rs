//! Storage trait, honest reading-time calculation, and pure-Rust MemoryStore for Phase 0 tests.

use std::collections::HashMap;
use thiserror::Error;
use wi_protocol::{StatsSnapshot, SummaryKind, SummaryRecord};

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("summary not found: {0}")]
    SummaryNotFound(String),
    #[error("storage backend error: {0}")]
    Backend(String),
}

/// Honest reading-time estimate: `min(180, max(0, (words_in - words_out) / 220 * 60))`.
/// Counted strictly when a user actually opens or copies a summary.
pub fn estimate_reading_time_saved_sec(words_input: u32, words_output: u32) -> u64 {
    if words_input <= words_output {
        return 0;
    }
    let delta = (words_input - words_output) as f64;
    let seconds = (delta / 220.0 * 60.0).floor() as u64;
    seconds.min(180)
}

/// Abstract vault contract implemented by `MemoryStore` (Phase 0) and `Sqlite3McStore` (Phase 1).
pub trait VaultStore: Send + Sync {
    fn put_summary(&mut self, summary: SummaryRecord) -> Result<(), StoreError>;
    fn list_summaries(&self, kind: Option<SummaryKind>) -> Result<Vec<SummaryRecord>, StoreError>;
    fn mark_summary_opened(&mut self, id: &str, now_unix: i64)
        -> Result<SummaryRecord, StoreError>;
    fn mark_summary_copied(&mut self, id: &str, now_unix: i64)
        -> Result<SummaryRecord, StoreError>;
    fn record_request(
        &mut self,
        is_cloud: bool,
        tokens_in: u64,
        tokens_out: u64,
        latency_ms: u32,
    ) -> Result<(), StoreError>;
    fn stats_snapshot(&self) -> Result<StatsSnapshot, StoreError>;
    fn reset_stats(&mut self) -> Result<(), StoreError>;
}

#[derive(Debug, Default)]
pub struct MemoryStore {
    summaries: HashMap<String, SummaryRecord>,
    latencies: Vec<u32>,
    stats: StatsSnapshot,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    fn median_latency(&self) -> u32 {
        if self.latencies.is_empty() {
            return 0;
        }
        let mut sorted = self.latencies.clone();
        sorted.sort_unstable();
        sorted[sorted.len() / 2]
    }
}

impl VaultStore for MemoryStore {
    fn put_summary(&mut self, summary: SummaryRecord) -> Result<(), StoreError> {
        self.summaries.insert(summary.id.clone(), summary);
        Ok(())
    }

    fn list_summaries(&self, kind: Option<SummaryKind>) -> Result<Vec<SummaryRecord>, StoreError> {
        let mut items: Vec<SummaryRecord> = self
            .summaries
            .values()
            .filter(|s| kind.map_or(true, |k| s.kind == k))
            .cloned()
            .collect();
        items.sort_by_key(|a| std::cmp::Reverse(a.generated_at_unix));
        Ok(items)
    }

    fn mark_summary_opened(
        &mut self,
        id: &str,
        now_unix: i64,
    ) -> Result<SummaryRecord, StoreError> {
        let rec = self
            .summaries
            .get_mut(id)
            .ok_or_else(|| StoreError::SummaryNotFound(id.to_owned()))?;
        let first_engagement = rec.opened_at_unix.is_none() && rec.copied_at_unix.is_none();
        if rec.opened_at_unix.is_none() {
            rec.opened_at_unix = Some(now_unix);
            self.stats.summaries_opened += 1;
        }
        if first_engagement {
            self.stats.est_reading_time_saved_sec +=
                estimate_reading_time_saved_sec(rec.words_input, rec.words_output);
        }
        Ok(rec.clone())
    }

    fn mark_summary_copied(
        &mut self,
        id: &str,
        now_unix: i64,
    ) -> Result<SummaryRecord, StoreError> {
        let rec = self
            .summaries
            .get_mut(id)
            .ok_or_else(|| StoreError::SummaryNotFound(id.to_owned()))?;
        let first_engagement = rec.opened_at_unix.is_none() && rec.copied_at_unix.is_none();
        if rec.copied_at_unix.is_none() {
            rec.copied_at_unix = Some(now_unix);
            self.stats.summaries_copied += 1;
        }
        if first_engagement {
            self.stats.est_reading_time_saved_sec +=
                estimate_reading_time_saved_sec(rec.words_input, rec.words_output);
        }
        Ok(rec.clone())
    }

    fn record_request(
        &mut self,
        is_cloud: bool,
        tokens_in: u64,
        tokens_out: u64,
        latency_ms: u32,
    ) -> Result<(), StoreError> {
        if is_cloud {
            self.stats.requests_cloud += 1;
        } else {
            self.stats.requests_local += 1;
        }
        self.stats.tokens_in += tokens_in;
        self.stats.tokens_out += tokens_out;
        self.latencies.push(latency_ms);
        self.stats.median_latency_ms = self.median_latency();
        Ok(())
    }

    fn stats_snapshot(&self) -> Result<StatsSnapshot, StoreError> {
        Ok(self.stats.clone())
    }

    fn reset_stats(&mut self) -> Result<(), StoreError> {
        self.stats = StatsSnapshot::default();
        self.latencies.clear();
        Ok(())
    }
}
