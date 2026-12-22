//! Encrypted vault contract, DDL migrations, honest 8-counter stats store, and persistent FileStore.

pub mod file_store;
pub mod schema;
pub mod store;

pub use file_store::FileStore;
pub use schema::{CHECKPOINT_TRUNCATE_SQL, INIT_PRAGMAS_SQL, MIGRATION_001_SQL};
pub use store::{estimate_reading_time_saved_sec, MemoryStore, StoreError, VaultStore};

#[cfg(test)]
mod tests {
    use super::*;
    use wi_protocol::{SummaryKind, SummaryRecord};

    #[test]
    fn unread_summary_contributes_zero_time_saved_until_opened_or_copied() {
        let mut store = MemoryStore::new();
        store
            .put_summary(SummaryRecord {
                id: "sum-1".to_owned(),
                kind: SummaryKind::FileOrSelection,
                title: "Q4 Notes".to_owned(),
                body_md: "- Key risk".to_owned(),
                source_label: "q4.pdf".to_owned(),
                route: "local".to_owned(),
                words_input: 550,
                words_output: 110,
                opened_at_unix: None,
                copied_at_unix: None,
                generated_at_unix: 100,
            })
            .expect("put");

        assert_eq!(
            store
                .stats_snapshot()
                .expect("stats")
                .est_reading_time_saved_sec,
            0
        );
        store.mark_summary_opened("sum-1", 120).expect("open");
        // (550 - 110) / 220 * 60 = 120s
        assert_eq!(
            store
                .stats_snapshot()
                .expect("stats")
                .est_reading_time_saved_sec,
            120
        );
        // Copying after opening must not double-count reading time saved.
        store.mark_summary_copied("sum-1", 130).expect("copy");
        let snap = store.stats_snapshot().expect("stats");
        assert_eq!(snap.summaries_opened, 1);
        assert_eq!(snap.summaries_copied, 1);
        assert_eq!(snap.est_reading_time_saved_sec, 120);
    }

    #[test]
    fn caps_estimated_time_saved_at_three_minutes() {
        assert_eq!(estimate_reading_time_saved_sec(10_000, 100), 180);
        assert_eq!(estimate_reading_time_saved_sec(50, 100), 0);
    }

    #[test]
    fn tracks_local_cloud_split_and_median_latency() {
        let mut store = MemoryStore::new();
        store.record_request(false, 100, 40, 200).unwrap();
        store.record_request(false, 120, 50, 400).unwrap();
        store.record_request(true, 300, 80, 900).unwrap();
        let snap = store.stats_snapshot().unwrap();
        assert_eq!(snap.requests_local, 2);
        assert_eq!(snap.requests_cloud, 1);
        assert_eq!(snap.tokens_in, 520);
        assert_eq!(snap.tokens_out, 170);
        assert_eq!(snap.median_latency_ms, 400);
    }

    #[test]
    fn file_store_persists_and_wipes_cleanly() {
        let path = std::env::temp_dir().join(format!(
            "wi-store-test-{}.json",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        {
            let mut store = FileStore::open(&path).unwrap();
            store.record_request(false, 42, 18, 12).unwrap();
            store
                .put_summary(SummaryRecord {
                    id: "s1".to_owned(),
                    kind: SummaryKind::Thread,
                    title: "T".to_owned(),
                    body_md: "B".to_owned(),
                    source_label: "local".to_owned(),
                    route: "local-t0".to_owned(),
                    words_input: 100,
                    words_output: 20,
                    opened_at_unix: None,
                    copied_at_unix: None,
                    generated_at_unix: 10,
                })
                .unwrap();
        }
        let mut reopened = FileStore::open(&path).unwrap();
        assert_eq!(reopened.list_summaries(None).unwrap().len(), 1);
        assert_eq!(reopened.stats_snapshot().unwrap().tokens_in, 42);
        reopened.delete_all_data().unwrap();
        assert!(!path.exists());
    }
}
