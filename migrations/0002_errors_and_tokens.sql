CREATE TABLE IF NOT EXISTS service_tokens (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    token_hash  TEXT    NOT NULL UNIQUE,
    project_id  TEXT    NOT NULL,
    environment TEXT    NOT NULL,
    service_id  TEXT    NOT NULL,
    name        TEXT    NOT NULL,
    created_at  INTEGER NOT NULL,
    last_used_at INTEGER,
    revoked_at  INTEGER
);

CREATE INDEX IF NOT EXISTS idx_service_tokens_scope
    ON service_tokens (project_id, environment, service_id);

CREATE TABLE IF NOT EXISTS issues (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    fingerprint    TEXT    NOT NULL UNIQUE,
    project_id     TEXT    NOT NULL,
    environment    TEXT    NOT NULL,
    service_id     TEXT    NOT NULL,
    error_type     TEXT    NOT NULL,
    status         TEXT    NOT NULL DEFAULT 'open',
    event_count    INTEGER NOT NULL DEFAULT 0,
    first_seen     INTEGER NOT NULL,
    last_seen      INTEGER NOT NULL,
    last_message   TEXT    NOT NULL,
    last_release   TEXT,
    last_trace_id  TEXT,
    last_request_id TEXT,
    last_alert_at  INTEGER
);

CREATE INDEX IF NOT EXISTS idx_issues_scope_last
    ON issues (project_id, environment, service_id, last_seen);

CREATE TABLE IF NOT EXISTS error_events (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    issue_id     INTEGER NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    event_id     TEXT    NOT NULL,
    project_id   TEXT    NOT NULL,
    environment  TEXT    NOT NULL,
    service_id   TEXT    NOT NULL,
    occurred_at  INTEGER NOT NULL,
    received_at  INTEGER NOT NULL,
    message      TEXT    NOT NULL,
    stacktrace   TEXT,
    release      TEXT,
    trace_id     TEXT,
    request_id   TEXT,
    context      TEXT,
    breadcrumbs  TEXT,
    UNIQUE (project_id, environment, service_id, event_id)
);

CREATE INDEX IF NOT EXISTS idx_error_events_issue_time
    ON error_events (issue_id, occurred_at);

CREATE INDEX IF NOT EXISTS idx_error_events_time
    ON error_events (occurred_at);
