use std::{path::Path, sync::Arc, time::Duration};

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use rusqlite::OptionalExtension;
use serde::Serialize;
use tokio::sync::{broadcast, mpsc};
use tokio_rusqlite::{Connection, rusqlite};
use tracing::{error, warn};

use crate::model::{
    CheckResultRow, ErrorEventRequest, ErrorEventView, HealthStatus, IssueDetail, IssueView,
    MetricBucket, Scope, ServerEvent, StreamStateEvent, TransitionRow,
};

use crate::errors::ERROR_RETENTION_DAYS;

const MIGRATION_V1: &str = include_str!("../migrations/0001_init.sql");
const MIGRATION_V2: &str = include_str!("../migrations/0002_errors_and_tokens.sql");

#[derive(Clone)]
pub struct Storage {
    connection: Connection,
}

#[derive(Clone, Debug, Serialize)]
pub struct MetricQueryRow {
    pub at: DateTime<Utc>,
    pub value: f64,
    pub peak: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct CheckHistoryData {
    pub results: Vec<CheckResultRowView>,
    pub transitions: Vec<TransitionRowView>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CheckResultRowView {
    pub checked_at: DateTime<Utc>,
    pub ok: bool,
    pub latency_ms: Option<f64>,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct TransitionRowView {
    pub from: HealthStatus,
    pub to: HealthStatus,
    pub reason: String,
    pub observed_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize)]
pub struct TokenRecord {
    pub id: i64,
    pub name: String,
    pub project_id: String,
    pub environment: String,
    pub service_id: String,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub revoked: bool,
}

#[derive(Clone, Debug)]
pub struct IngestOutcome {
    pub issue: IssueView,
    pub duplicate: bool,
    pub created: bool,
    pub reopened: bool,
}

#[derive(Clone, Debug, Default)]
pub struct IssueFilter {
    pub project_id: Option<String>,
    pub environment: Option<String>,
    pub service_id: Option<String>,
    pub status: Option<String>,
    pub limit: usize,
}

impl Storage {
    pub async fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("membuat direktori data {}", parent.display()))?;
        }
        let connection = Connection::open(path)
            .await
            .with_context(|| format!("membuka SQLite {}", path.display()))?;
        connection
            .call(|connection| -> rusqlite::Result<()> {
                connection.busy_timeout(Duration::from_secs(2))?;
                connection
                    .execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
                let mut version: i64 =
                    connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
                if version < 1 {
                    connection.execute_batch(MIGRATION_V1)?;
                    connection.execute_batch("PRAGMA user_version = 1;")?;
                    version = 1;
                }
                if version < 2 {
                    connection.execute_batch(MIGRATION_V2)?;
                    connection.execute_batch("PRAGMA user_version = 2;")?;
                }
                Ok(())
            })
            .await
            .context("menjalankan migrasi SQLite")?;
        Ok(Self { connection })
    }

    pub fn sqlite_version() -> &'static str {
        rusqlite::version()
    }

    pub async fn insert_metrics(&self, buckets: Vec<MetricBucket>) -> Result<()> {
        self.connection
            .call(move |connection| -> rusqlite::Result<()> {
                let transaction = connection.transaction()?;
                {
                    let mut statement = transaction.prepare(
                        "INSERT INTO metric_buckets
                         (host_id, metric, series, bucket_start, sample_count, last_value, max_value)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                         ON CONFLICT (host_id, metric, series, bucket_start) DO UPDATE SET
                           sample_count = sample_count + excluded.sample_count,
                           last_value = excluded.last_value,
                           max_value = MAX(max_value, excluded.max_value)",
                    )?;
                    for bucket in buckets {
                        statement.execute(rusqlite::params![
                            bucket.host_id,
                            bucket.metric,
                            bucket.series,
                            bucket.bucket_start,
                            bucket.sample_count as i64,
                            bucket.last_value,
                            bucket.max_value,
                        ])?;
                    }
                }
                transaction.commit()?;
                Ok(())
            })
            .await
            .context("menulis metric bucket")
    }

    pub async fn insert_check(&self, row: CheckResultRow) -> Result<()> {
        self.connection
            .call(move |connection| -> rusqlite::Result<()> {
                connection.execute(
                    "INSERT INTO check_results
                     (project_id, environment, service_id, target_id, checked_at, ok, latency_ms, reason)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    rusqlite::params![
                        row.scope.project_id,
                        row.scope.environment,
                        row.scope.service_id,
                        row.target_id,
                        row.checked_at.timestamp(),
                        i64::from(row.ok),
                        row.latency_ms,
                        row.reason,
                    ],
                )?;
                Ok(())
            })
            .await
            .context("menulis hasil check")
    }

    pub async fn insert_transition(&self, row: TransitionRow) -> Result<()> {
        self.connection
            .call(move |connection| -> rusqlite::Result<()> {
                connection.execute(
                    "INSERT INTO status_transitions
                     (project_id, environment, service_id, target_id, from_status, to_status, reason, observed_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    rusqlite::params![
                        row.scope.project_id,
                        row.scope.environment,
                        row.scope.service_id,
                        row.target_id,
                        row.from.as_str(),
                        row.to.as_str(),
                        row.reason,
                        row.observed_at.timestamp(),
                    ],
                )?;
                Ok(())
            })
            .await
            .context("menulis transisi status")
    }

    pub async fn query_metrics(
        &self,
        host_id: String,
        metric: String,
        series: String,
        from: i64,
        to: i64,
        max_points: usize,
    ) -> Result<Vec<MetricQueryRow>> {
        let rows = self
            .connection
            .call(
                move |connection| -> rusqlite::Result<Vec<(i64, f64, f64)>> {
                    let mut statement = connection.prepare(
                        "SELECT bucket_start, last_value, max_value
                     FROM metric_buckets
                     WHERE host_id = ?1 AND metric = ?2 AND series = ?3
                       AND bucket_start >= ?4 AND bucket_start <= ?5
                     ORDER BY bucket_start ASC",
                    )?;
                    let rows = statement
                        .query_map(
                            rusqlite::params![host_id, metric, series, from, to],
                            |row| {
                                Ok((
                                    row.get::<_, i64>(0)?,
                                    row.get::<_, f64>(1)?,
                                    row.get::<_, f64>(2)?,
                                ))
                            },
                        )?
                        .collect::<std::result::Result<Vec<_>, _>>()?;
                    Ok(rows)
                },
            )
            .await
            .context("membaca metric bucket")?;

        let stride = rows.len().div_ceil(max_points.max(1));
        Ok(rows
            .into_iter()
            .enumerate()
            .filter(|(index, _)| stride <= 1 || index % stride == 0)
            .map(|(_, (timestamp, value, peak))| MetricQueryRow {
                at: DateTime::from_timestamp(timestamp, 0).unwrap_or_else(Utc::now),
                value,
                peak,
            })
            .collect())
    }

    pub async fn check_history(
        &self,
        scope: Scope,
        from: i64,
        to: i64,
    ) -> Result<CheckHistoryData> {
        let rows =
            self.connection
                .call(
                    move |connection| -> rusqlite::Result<(
                        Vec<CheckResultRowView>,
                        Vec<TransitionRowView>,
                    )> {
                        let mut result_statement = connection.prepare(
                            "SELECT checked_at, ok, latency_ms, reason
                     FROM check_results
                     WHERE project_id = ?1 AND environment = ?2 AND service_id = ?3
                       AND checked_at >= ?4 AND checked_at <= ?5
                     ORDER BY checked_at DESC LIMIT 200",
                        )?;
                        let results = result_statement
                            .query_map(
                                rusqlite::params![
                                    scope.project_id,
                                    scope.environment,
                                    scope.service_id,
                                    from,
                                    to
                                ],
                                |row| {
                                    Ok(CheckResultRowView {
                                        checked_at: DateTime::from_timestamp(
                                            row.get::<_, i64>(0)?,
                                            0,
                                        )
                                        .unwrap_or_else(Utc::now),
                                        ok: row.get::<_, i64>(1)? != 0,
                                        latency_ms: row.get(2)?,
                                        reason: row
                                            .get::<_, Option<String>>(3)?
                                            .unwrap_or_default(),
                                    })
                                },
                            )?
                            .collect::<std::result::Result<Vec<_>, _>>()?;
                        let mut transition_statement = connection.prepare(
                            "SELECT from_status, to_status, reason, observed_at
                     FROM status_transitions
                     WHERE project_id = ?1 AND environment = ?2 AND service_id = ?3
                       AND observed_at >= ?4 AND observed_at <= ?5
                     ORDER BY observed_at DESC LIMIT 100",
                        )?;
                        let transitions = transition_statement
                            .query_map(
                                rusqlite::params![
                                    scope.project_id,
                                    scope.environment,
                                    scope.service_id,
                                    from,
                                    to
                                ],
                                |row| {
                                    let from_status: String = row.get(0)?;
                                    let to_status: String = row.get(1)?;
                                    Ok(TransitionRowView {
                                        from: parse_status(&from_status),
                                        to: parse_status(&to_status),
                                        reason: row.get(2)?,
                                        observed_at: DateTime::from_timestamp(
                                            row.get::<_, i64>(3)?,
                                            0,
                                        )
                                        .unwrap_or_else(Utc::now),
                                    })
                                },
                            )?
                            .collect::<std::result::Result<Vec<_>, _>>()?;
                        Ok((results, transitions))
                    },
                )
                .await
                .context("membaca riwayat check")?;
        Ok(CheckHistoryData {
            results: rows.0,
            transitions: rows.1,
        })
    }

    pub async fn latest_check(
        &self,
        scope: Scope,
        target_id: String,
    ) -> Result<Option<(DateTime<Utc>, bool)>> {
        self.connection
            .call(move |connection| -> rusqlite::Result<Option<(DateTime<Utc>, bool)>> {
                let mut statement = connection.prepare(
                    "SELECT checked_at, ok FROM check_results
                     WHERE project_id = ?1 AND environment = ?2 AND service_id = ?3 AND target_id = ?4
                     ORDER BY checked_at DESC LIMIT 1",
                )?;
                let mut rows = statement.query(rusqlite::params![
                    scope.project_id,
                    scope.environment,
                    scope.service_id,
                    target_id
                ])?;
                if let Some(row) = rows.next()? {
                    Ok(Some((
                        DateTime::from_timestamp(row.get::<_, i64>(0)?, 0).unwrap_or_else(Utc::now),
                        row.get::<_, i64>(1)? != 0,
                    )))
                } else {
                    Ok(None)
                }
            })
            .await
            .context("membaca check terakhir")
    }

    pub async fn create_token(
        &self,
        scope: Scope,
        name: String,
        token_hash: String,
    ) -> Result<i64> {
        self.connection
            .call(move |connection| -> rusqlite::Result<i64> {
                connection.execute(
                    "INSERT INTO service_tokens
                     (token_hash, project_id, environment, service_id, name, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    rusqlite::params![
                        token_hash,
                        scope.project_id,
                        scope.environment,
                        scope.service_id,
                        name,
                        Utc::now().timestamp(),
                    ],
                )?;
                Ok(connection.last_insert_rowid())
            })
            .await
            .context("membuat token service")
    }

    pub async fn authenticate_token(&self, token_hash: String) -> Result<Option<Scope>> {
        self.connection
            .call(move |connection| -> rusqlite::Result<Option<Scope>> {
                let scope = connection
                    .query_row(
                        "SELECT project_id, environment, service_id
                         FROM service_tokens
                         WHERE token_hash = ?1 AND revoked_at IS NULL",
                        [&token_hash],
                        |row| {
                            Ok(Scope {
                                project_id: row.get(0)?,
                                environment: row.get(1)?,
                                service_id: row.get(2)?,
                            })
                        },
                    )
                    .optional()?;
                if scope.is_some() {
                    connection.execute(
                        "UPDATE service_tokens SET last_used_at = ?1 WHERE token_hash = ?2",
                        rusqlite::params![Utc::now().timestamp(), token_hash],
                    )?;
                }
                Ok(scope)
            })
            .await
            .context("memvalidasi token service")
    }

    pub async fn list_tokens(&self) -> Result<Vec<TokenRecord>> {
        self.connection
            .call(|connection| -> rusqlite::Result<Vec<TokenRecord>> {
                let mut statement = connection.prepare(
                    "SELECT id, name, project_id, environment, service_id,
                            created_at, last_used_at, revoked_at
                     FROM service_tokens ORDER BY id DESC",
                )?;
                let rows = statement
                    .query_map([], |row| {
                        Ok(TokenRecord {
                            id: row.get(0)?,
                            name: row.get(1)?,
                            project_id: row.get(2)?,
                            environment: row.get(3)?,
                            service_id: row.get(4)?,
                            created_at: DateTime::from_timestamp(row.get::<_, i64>(5)?, 0)
                                .unwrap_or_else(Utc::now),
                            last_used_at: row
                                .get::<_, Option<i64>>(6)?
                                .and_then(|value| DateTime::from_timestamp(value, 0)),
                            revoked: row.get::<_, Option<i64>>(7)?.is_some(),
                        })
                    })?
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                Ok(rows)
            })
            .await
            .context("membaca daftar token")
    }

    pub async fn revoke_token(&self, id: i64) -> Result<bool> {
        self.connection
            .call(move |connection| -> rusqlite::Result<bool> {
                let changed = connection.execute(
                    "UPDATE service_tokens SET revoked_at = ?1
                     WHERE id = ?2 AND revoked_at IS NULL",
                    rusqlite::params![Utc::now().timestamp(), id],
                )?;
                Ok(changed > 0)
            })
            .await
            .context("mencabut token")
    }

    pub async fn ingest_error(
        &self,
        scope: Scope,
        fingerprint: String,
        request: ErrorEventRequest,
    ) -> Result<IngestOutcome> {
        let occurred_at = request.occurred_at.timestamp();
        let received_at = Utc::now().timestamp();
        let event_id = request.event_id;
        let error_type = request.error_type;
        let message = request.message;
        let stacktrace = request.stacktrace;
        let release = request.release;
        let trace_id = request.trace_id;
        let request_id = request.request_id;
        let context = request
            .context
            .and_then(|value| serde_json::to_string(&value).ok());
        let breadcrumbs = request
            .breadcrumbs
            .and_then(|value| serde_json::to_string(&value).ok());
        self.connection
            .call(move |connection| -> rusqlite::Result<IngestOutcome> {
                let transaction = connection.transaction()?;
                let duplicate_issue: Option<i64> = transaction
                    .query_row(
                        "SELECT issue_id FROM error_events
                         WHERE project_id = ?1 AND environment = ?2
                           AND service_id = ?3 AND event_id = ?4",
                        rusqlite::params![
                            scope.project_id,
                            scope.environment,
                            scope.service_id,
                            event_id,
                        ],
                        |row| row.get(0),
                    )
                    .optional()?;
                if let Some(issue_id) = duplicate_issue {
                    let issue = query_issue(&transaction, issue_id)?;
                    transaction.commit()?;
                    return Ok(IngestOutcome {
                        issue,
                        duplicate: true,
                        created: false,
                        reopened: false,
                    });
                }

                let existing = transaction
                    .query_row(
                        "SELECT id, status FROM issues WHERE fingerprint = ?1",
                        [&fingerprint],
                        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
                    )
                    .optional()?;
                let (issue_id, created, reopened) = if let Some((issue_id, status)) = existing {
                    let reopened = status == "resolved";
                    transaction.execute(
                        "UPDATE issues SET
                           status = 'open',
                           event_count = event_count + 1,
                           first_seen = MIN(first_seen, ?1),
                           last_seen = MAX(last_seen, ?1),
                           last_message = CASE WHEN ?1 >= last_seen THEN ?2 ELSE last_message END,
                           last_release = CASE WHEN ?1 >= last_seen
                             THEN COALESCE(?3, last_release) ELSE last_release END,
                           last_trace_id = CASE WHEN ?1 >= last_seen
                             THEN COALESCE(?4, last_trace_id) ELSE last_trace_id END,
                           last_request_id = CASE WHEN ?1 >= last_seen
                             THEN COALESCE(?5, last_request_id) ELSE last_request_id END
                         WHERE id = ?6",
                        rusqlite::params![
                            occurred_at,
                            message,
                            release,
                            trace_id,
                            request_id,
                            issue_id,
                        ],
                    )?;
                    (issue_id, false, reopened)
                } else {
                    transaction.execute(
                        "INSERT INTO issues
                         (fingerprint, project_id, environment, service_id, error_type,
                          status, event_count, first_seen, last_seen, last_message,
                          last_release, last_trace_id, last_request_id)
                         VALUES (?1, ?2, ?3, ?4, ?5, 'open', 1, ?6, ?7, ?8, ?9, ?10, ?11)",
                        rusqlite::params![
                            fingerprint,
                            scope.project_id,
                            scope.environment,
                            scope.service_id,
                            error_type,
                            occurred_at,
                            occurred_at,
                            message,
                            release,
                            trace_id,
                            request_id,
                        ],
                    )?;
                    (transaction.last_insert_rowid(), true, false)
                };

                transaction.execute(
                    "INSERT INTO error_events
                     (issue_id, event_id, project_id, environment, service_id,
                      occurred_at, received_at, message, stacktrace, release,
                      trace_id, request_id, context, breadcrumbs)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                    rusqlite::params![
                        issue_id,
                        event_id,
                        scope.project_id,
                        scope.environment,
                        scope.service_id,
                        occurred_at,
                        received_at,
                        message,
                        stacktrace,
                        release,
                        trace_id,
                        request_id,
                        context,
                        breadcrumbs,
                    ],
                )?;

                let issue = query_issue(&transaction, issue_id)?;
                transaction.commit()?;
                Ok(IngestOutcome {
                    issue,
                    duplicate: false,
                    created,
                    reopened,
                })
            })
            .await
            .context("menyimpan error event")
    }

    pub async fn list_issues(&self, filter: IssueFilter) -> Result<Vec<IssueView>> {
        let limit = filter.limit.clamp(1, 500) as i64;
        self.connection
            .call(move |connection| -> rusqlite::Result<Vec<IssueView>> {
                let mut statement = connection.prepare(
                    "SELECT id, project_id, environment, service_id, error_type, status,
                            event_count, first_seen, last_seen, last_message,
                            last_release, last_trace_id, last_request_id
                     FROM issues
                     WHERE (?1 IS NULL OR project_id = ?1)
                       AND (?2 IS NULL OR environment = ?2)
                       AND (?3 IS NULL OR service_id = ?3)
                       AND (?4 IS NULL OR status = ?4)
                     ORDER BY last_seen DESC LIMIT ?5",
                )?;
                let rows = statement
                    .query_map(
                        rusqlite::params![
                            filter.project_id,
                            filter.environment,
                            filter.service_id,
                            filter.status,
                            limit,
                        ],
                        issue_from_row,
                    )?
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                Ok(rows)
            })
            .await
            .context("membaca daftar issue")
    }

    pub async fn get_issue(&self, id: i64) -> Result<Option<IssueDetail>> {
        self.connection
            .call(move |connection| -> rusqlite::Result<Option<IssueDetail>> {
                let issue = connection
                    .query_row(
                        "SELECT id, project_id, environment, service_id, error_type, status,
                                event_count, first_seen, last_seen, last_message,
                                last_release, last_trace_id, last_request_id
                         FROM issues WHERE id = ?1",
                        [id],
                        issue_from_row,
                    )
                    .optional()?;
                let Some(issue) = issue else {
                    return Ok(None);
                };
                let mut statement = connection.prepare(
                    "SELECT id, event_id, occurred_at, received_at, message, stacktrace,
                            release, trace_id, request_id, context, breadcrumbs
                     FROM error_events WHERE issue_id = ?1
                     ORDER BY occurred_at DESC LIMIT 50",
                )?;
                let events = statement
                    .query_map([id], error_event_from_row)?
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                Ok(Some(IssueDetail { issue, events }))
            })
            .await
            .context("membaca detail issue")
    }

    pub async fn resolve_issue(&self, id: i64) -> Result<Option<IssueView>> {
        self.connection
            .call(move |connection| -> rusqlite::Result<Option<IssueView>> {
                connection.execute("UPDATE issues SET status = 'resolved' WHERE id = ?1", [id])?;
                connection
                    .query_row(
                        "SELECT id, project_id, environment, service_id, error_type, status,
                                event_count, first_seen, last_seen, last_message,
                                last_release, last_trace_id, last_request_id
                         FROM issues WHERE id = ?1",
                        [id],
                        issue_from_row,
                    )
                    .optional()
            })
            .await
            .context("menandai issue selesai")
    }

    pub async fn checkpoint(&self) -> Result<()> {
        self.connection
            .call(|connection| -> rusqlite::Result<()> {
                connection.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
                Ok(())
            })
            .await
            .context("checkpoint SQLite")?;
        Ok(())
    }

    pub async fn prune(&self, before: i64) -> Result<usize> {
        self.connection
            .call(move |connection| -> rusqlite::Result<usize> {
                let metrics = connection.execute(
                    "DELETE FROM metric_buckets WHERE bucket_start < ?1",
                    [before],
                )?;
                let checks = connection
                    .execute("DELETE FROM check_results WHERE checked_at < ?1", [before])?;
                let transitions = connection.execute(
                    "DELETE FROM status_transitions WHERE observed_at < ?1",
                    [before],
                )?;
                let error_before = Utc::now().timestamp() - ERROR_RETENTION_DAYS * 86_400;
                let errors = connection.execute(
                    "DELETE FROM error_events WHERE occurred_at < ?1",
                    [error_before],
                )?;
                Ok(metrics + checks + transitions + errors)
            })
            .await
            .context("menghapus data kedaluwarsa")
    }
}

fn issue_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<IssueView> {
    Ok(IssueView {
        id: row.get(0)?,
        project_id: row.get(1)?,
        environment: row.get(2)?,
        service_id: row.get(3)?,
        error_type: row.get(4)?,
        status: row.get(5)?,
        event_count: row.get(6)?,
        first_seen: DateTime::from_timestamp(row.get::<_, i64>(7)?, 0).unwrap_or_else(Utc::now),
        last_seen: DateTime::from_timestamp(row.get::<_, i64>(8)?, 0).unwrap_or_else(Utc::now),
        last_message: row.get(9)?,
        last_release: row.get(10)?,
        last_trace_id: row.get(11)?,
        last_request_id: row.get(12)?,
    })
}

fn query_issue(connection: &rusqlite::Connection, id: i64) -> rusqlite::Result<IssueView> {
    connection.query_row(
        "SELECT id, project_id, environment, service_id, error_type, status,
                event_count, first_seen, last_seen, last_message,
                last_release, last_trace_id, last_request_id
         FROM issues WHERE id = ?1",
        [id],
        issue_from_row,
    )
}

fn error_event_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ErrorEventView> {
    let context: Option<String> = row.get(9)?;
    let breadcrumbs: Option<String> = row.get(10)?;
    Ok(ErrorEventView {
        id: row.get(0)?,
        event_id: row.get(1)?,
        occurred_at: DateTime::from_timestamp(row.get::<_, i64>(2)?, 0).unwrap_or_else(Utc::now),
        received_at: DateTime::from_timestamp(row.get::<_, i64>(3)?, 0).unwrap_or_else(Utc::now),
        message: row.get(4)?,
        stacktrace: row.get(5)?,
        release: row.get(6)?,
        trace_id: row.get(7)?,
        request_id: row.get(8)?,
        context: context.and_then(|value| serde_json::from_str(&value).ok()),
        breadcrumbs: breadcrumbs.and_then(|value| serde_json::from_str(&value).ok()),
    })
}

fn parse_status(value: &str) -> HealthStatus {
    match value {
        "up" => HealthStatus::Up,
        "down" => HealthStatus::Down,
        _ => HealthStatus::Unknown,
    }
}

pub enum HistoryCmd {
    Metrics(Vec<MetricBucket>),
    Check(CheckResultRow),
    Transition(TransitionRow),
    Prune { before: i64 },
    Shutdown,
}

#[derive(Clone)]
pub struct HistoryQueue {
    sender: mpsc::Sender<HistoryCmd>,
    events: broadcast::Sender<ServerEvent>,
    worker: Arc<tokio::sync::Mutex<Option<tokio::task::JoinHandle<()>>>>,
}

impl HistoryQueue {
    pub fn spawn(storage: Storage, events: broadcast::Sender<ServerEvent>) -> Self {
        let (sender, mut receiver) = mpsc::channel(256);
        let worker_events = events.clone();
        let worker = tokio::spawn(async move {
            while let Some(command) = receiver.recv().await {
                if matches!(command, HistoryCmd::Shutdown) {
                    if let Err(cause) = storage.checkpoint().await {
                        warn!(error = %cause, "checkpoint SQLite saat shutdown gagal");
                    }
                    break;
                }
                let result = match command {
                    HistoryCmd::Metrics(buckets) => storage.insert_metrics(buckets).await,
                    HistoryCmd::Check(row) => storage.insert_check(row).await,
                    HistoryCmd::Transition(row) => storage.insert_transition(row).await,
                    HistoryCmd::Prune { before } => storage.prune(before).await.map(|_| ()),
                    HistoryCmd::Shutdown => unreachable!(),
                };
                if let Err(cause) = result {
                    error!(error = %cause, "penulisan histori gagal");
                    let _ = worker_events.send(ServerEvent::StreamState(StreamStateEvent {
                        source_id: None,
                        state: "history_error".into(),
                        message: Some("Penulisan histori gagal; data live tetap berjalan".into()),
                    }));
                }
            }
        });
        Self {
            sender,
            events,
            worker: Arc::new(tokio::sync::Mutex::new(Some(worker))),
        }
    }

    pub fn submit(&self, command: HistoryCmd) {
        if let Err(error) = self.sender.try_send(command) {
            warn!(error = %error, "antrean histori penuh");
            let _ = self.events.send(ServerEvent::StreamState(StreamStateEvent {
                source_id: None,
                state: "history_lag".into(),
                message: Some("Antrean histori penuh; sebagian data histori terlewat".into()),
            }));
        }
    }

    pub async fn shutdown(&self) {
        let _ = self.sender.send(HistoryCmd::Shutdown).await;
        let worker = self.worker.lock().await.take();
        if let Some(worker) = worker {
            match tokio::time::timeout(std::time::Duration::from_secs(5), worker).await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => error!(error = %error, "worker histori berhenti dengan error"),
                Err(_) => error!("worker histori tidak berhenti dalam 5 detik"),
            }
        }
    }
}

// Keep the module's public surface explicit for the HTTP layer.

#[cfg(test)]
mod tests {
    use super::*;
    use crate::errors::{fingerprint, hash_token};
    use crate::model::{CheckResultRow, ErrorEventRequest, MetricBucket};

    fn bucket(metric: &str, series: &str, start: i64, value: f64) -> MetricBucket {
        MetricBucket {
            host_id: "host".into(),
            metric: metric.into(),
            series: series.into(),
            bucket_start: start,
            sample_count: 1,
            last_value: value,
            max_value: value,
        }
    }

    #[tokio::test]
    async fn stores_and_reads_metrics_and_checks() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(&directory.path().join("test.db"))
            .await
            .unwrap();
        storage
            .insert_metrics(vec![
                bucket("cpu", "total", 100, 10.0),
                bucket("cpu", "total", 130, 20.0),
            ])
            .await
            .unwrap();
        let rows = storage
            .query_metrics("host".into(), "cpu".into(), "total".into(), 0, 200, 100)
            .await
            .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].value, 20.0);

        let scope = Scope {
            project_id: "p".into(),
            environment: "default".into(),
            service_id: "s".into(),
        };
        storage
            .insert_check(CheckResultRow {
                scope: scope.clone(),
                target_id: "t".into(),
                checked_at: Utc::now(),
                ok: true,
                latency_ms: Some(12.0),
                reason: "HTTP 200".into(),
            })
            .await
            .unwrap();
        let history = storage
            .check_history(scope, 0, Utc::now().timestamp() + 10)
            .await
            .unwrap();
        assert_eq!(history.results.len(), 1);
        assert!(history.results[0].ok);

        storage.prune(101).await.unwrap();
        let pruned = storage
            .query_metrics("host".into(), "cpu".into(), "total".into(), 0, 200, 100)
            .await
            .unwrap();
        assert_eq!(pruned.len(), 1);
    }

    #[tokio::test]
    async fn ingests_deduplicates_and_reopens_issue() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(&directory.path().join("test.db"))
            .await
            .unwrap();
        let scope = Scope {
            project_id: "shop".into(),
            environment: "production".into(),
            service_id: "api".into(),
        };
        let token = "obs_test_token";
        let id = storage
            .create_token(scope.clone(), "test".into(), hash_token(token))
            .await
            .unwrap();
        assert!(id > 0);
        assert_eq!(
            storage.authenticate_token(hash_token(token)).await.unwrap(),
            Some(scope.clone())
        );
        let request = |event_id: &str, message: &str| ErrorEventRequest {
            event_id: event_id.into(),
            occurred_at: Utc::now(),
            error_type: "DatabaseTimeout".into(),
            message: message.into(),
            stacktrace: Some("at db (src/db.rs:10:2)".into()),
            release: Some("api@1".into()),
            trace_id: Some("trace".into()),
            request_id: None,
            context: None,
            breadcrumbs: None,
        };
        let fp = fingerprint(
            &scope,
            "DatabaseTimeout",
            Some("at db (src/db.rs:10:2)"),
            "timeout",
        );
        let first = storage
            .ingest_error(scope.clone(), fp.clone(), request("e1", "timeout"))
            .await
            .unwrap();
        assert!(first.created);
        assert!(!first.duplicate);
        assert_eq!(first.issue.event_count, 1);

        let duplicate = storage
            .ingest_error(scope.clone(), fp.clone(), request("e1", "timeout"))
            .await
            .unwrap();
        assert!(duplicate.duplicate);
        assert_eq!(duplicate.issue.event_count, 1);

        storage.resolve_issue(first.issue.id).await.unwrap();
        let reopened = storage
            .ingest_error(scope, fp, request("e2", "timeout lagi"))
            .await
            .unwrap();
        assert!(!reopened.created);
        assert!(reopened.reopened);
        assert_eq!(reopened.issue.status, "open");
        assert_eq!(reopened.issue.event_count, 2);
        let detail = storage.get_issue(first.issue.id).await.unwrap().unwrap();
        assert_eq!(detail.events.len(), 2);
    }
}
