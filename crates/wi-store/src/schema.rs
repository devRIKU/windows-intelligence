//! Canonical v1 SQLite3MC (ChaCha20-Poly1305) + FTS5 DDL.
//!
//! No static `sqlite-vec` C linking in v1 (avoids MSVC amalgamation collisions).
//! DPAPI wraps the 256-bit DEK; `PRAGMA wal_checkpoint(TRUNCATE)` runs on lock/idle/exit.

pub const INIT_PRAGMAS_SQL: &str = r#"
PRAGMA cipher = 'chacha20';
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA secure_delete = ON;
PRAGMA foreign_keys = ON;
PRAGMA auto_vacuum = INCREMENTAL;
"#;

pub const CHECKPOINT_TRUNCATE_SQL: &str = "PRAGMA wal_checkpoint(TRUNCATE);";

pub const MIGRATION_001_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS app_config (
    key        TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

-- Strictly 3 summary kinds in v1: daily_digest, file_or_selection, thread.
CREATE TABLE IF NOT EXISTS summaries (
    id                TEXT PRIMARY KEY,
    kind              TEXT NOT NULL CHECK (kind IN ('daily_digest', 'file_or_selection', 'thread')),
    title             TEXT NOT NULL,
    body_md           TEXT NOT NULL,
    source_label      TEXT NOT NULL,
    route             TEXT NOT NULL,
    words_input       INTEGER NOT NULL,
    words_output      INTEGER NOT NULL,
    opened_at_unix    INTEGER,
    copied_at_unix    INTEGER,
    generated_at_unix INTEGER NOT NULL
);

CREATE VIRTUAL TABLE IF NOT EXISTS summaries_fts USING fts5(
    title,
    body_md,
    content='summaries',
    content_rowid='rowid',
    tokenize='unicode61 remove_diacritics 2'
);

CREATE TABLE IF NOT EXISTS chat_messages (
    id              TEXT PRIMARY KEY,
    role            TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
    content_md      TEXT NOT NULL,
    route           TEXT NOT NULL,
    latency_ms      INTEGER,
    created_at_unix INTEGER NOT NULL
);

-- Plain rotating activity log (zero raw user text, zero fake hash-chaining theater).
CREATE TABLE IF NOT EXISTS activity_log (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    ts_unix         INTEGER NOT NULL,
    action          TEXT NOT NULL,
    target_category TEXT NOT NULL,
    route           TEXT NOT NULL,
    bytes_count     INTEGER NOT NULL DEFAULT 0
);

-- Strictly 8 honest daily counters (no kWh, no hard $ cap, no TOP APPS profiling).
CREATE TABLE IF NOT EXISTS stats_daily (
    day_utc                    TEXT PRIMARY KEY,
    requests_local             INTEGER NOT NULL DEFAULT 0,
    requests_cloud             INTEGER NOT NULL DEFAULT 0,
    tokens_in                  INTEGER NOT NULL DEFAULT 0,
    tokens_out                 INTEGER NOT NULL DEFAULT 0,
    summaries_opened           INTEGER NOT NULL DEFAULT 0,
    summaries_copied           INTEGER NOT NULL DEFAULT 0,
    latency_ms_sum             INTEGER NOT NULL DEFAULT 0,
    latency_count              INTEGER NOT NULL DEFAULT 0,
    est_reading_time_saved_sec INTEGER NOT NULL DEFAULT 0
);
"#;
