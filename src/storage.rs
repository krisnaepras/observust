use std::{path::Path, sync::Arc, time::Duration};

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::Serialize;
use tokio::sync::{broadcast, mpsc};
use tokio_rusqlite::{Connection, rusqlite};
use tracing::{error, warn};

use crate::model::{
    CheckResultRow, HealthStatus, MetricBucket, Scope, ServerEvent, StreamStateEvent, TransitionRow,
};

const MIGRATION_V1: &str = include_str!("../migrations/0001_init.sql");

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
                let version: i64 =
                    connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
                if version < 1 {
                    connection.execute_batch(MIGRATION_V1)?;
                    connection.execute_batch("PRAGMA user_version = 1;")?;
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
                Ok(metrics + checks + transitions)
            })
            .await
            .context("menghapus data kedaluwarsa")
    }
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
    use crate::model::{CheckResultRow, MetricBucket};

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
}
