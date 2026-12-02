PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS metric_buckets (
    host_id      TEXT    NOT NULL,
    metric       TEXT    NOT NULL,
    series       TEXT    NOT NULL,
    bucket_start INTEGER NOT NULL,
    sample_count INTEGER NOT NULL,
    last_value   REAL    NOT NULL,
    max_value    REAL    NOT NULL,
    PRIMARY KEY (host_id, metric, series, bucket_start)
);

CREATE INDEX IF NOT EXISTS idx_metric_buckets_metric_time
    ON metric_buckets (host_id, metric, series, bucket_start);

CREATE TABLE IF NOT EXISTS check_results (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id  TEXT    NOT NULL,
    environment TEXT    NOT NULL,
    service_id  TEXT    NOT NULL,
    target_id   TEXT    NOT NULL,
    checked_at  INTEGER NOT NULL,
    ok          INTEGER NOT NULL,
    latency_ms  REAL,
    reason      TEXT
);

CREATE INDEX IF NOT EXISTS idx_check_results_target_time
    ON check_results (target_id, checked_at);

CREATE INDEX IF NOT EXISTS idx_check_results_scope_time
    ON check_results (project_id, environment, service_id, checked_at);

CREATE TABLE IF NOT EXISTS status_transitions (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id  TEXT    NOT NULL,
    environment TEXT    NOT NULL,
    service_id  TEXT    NOT NULL,
    target_id   TEXT    NOT NULL,
    from_status TEXT    NOT NULL,
    to_status   TEXT    NOT NULL,
    reason      TEXT    NOT NULL,
    observed_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_status_transitions_scope_time
    ON status_transitions (project_id, environment, service_id, observed_at);
