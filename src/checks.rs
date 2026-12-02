use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use chrono::Utc;
use reqwest::{Client, redirect::Policy};
use tokio::{sync::Semaphore, task::JoinHandle, time::MissedTickBehavior};
use tokio_util::sync::CancellationToken;
use tracing::{debug, warn};

use crate::{
    alerts::AlertService,
    config::{Catalog, CheckSpec},
    live::LiveState,
    model::{CheckResultRow, CheckView, HealthStatus, ServiceKey, TransitionRow},
    storage::{HistoryCmd, HistoryQueue},
};

pub fn client() -> reqwest::Result<Client> {
    Client::builder()
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .pool_max_idle_per_host(4)
        .user_agent(concat!("observust/", env!("CARGO_PKG_VERSION")))
        .build()
}

pub fn advance(previous: HealthStatus, failures: u32, ok: bool) -> (HealthStatus, u32) {
    if ok {
        return (HealthStatus::Up, 0);
    }
    let failures = failures.saturating_add(1);
    let status = if failures >= 2 {
        HealthStatus::Down
    } else if previous == HealthStatus::Unknown {
        HealthStatus::Unknown
    } else {
        previous
    };
    (status, failures)
}

pub fn spawn_checks(
    catalog: Arc<Catalog>,
    live: Arc<LiveState>,
    history: HistoryQueue,
    alerts: Arc<AlertService>,
    client: Client,
    cancel: CancellationToken,
) -> Vec<JoinHandle<()>> {
    let semaphore = Arc::new(Semaphore::new(8));
    let mut handles = Vec::new();
    for service in &catalog.services {
        let Some(spec) = service.check.clone() else {
            continue;
        };
        let target_id = spec.target_id.clone();
        handles.push(tokio::spawn(run_check(
            service.key.clone(),
            target_id,
            spec,
            live.clone(),
            history.clone(),
            alerts.clone(),
            client.clone(),
            semaphore.clone(),
            cancel.clone(),
        )));
    }
    handles
}

#[allow(clippy::too_many_arguments)]
async fn run_check(
    key: ServiceKey,
    target_id: String,
    spec: CheckSpec,
    live: Arc<LiveState>,
    history: HistoryQueue,
    alerts: Arc<AlertService>,
    client: Client,
    semaphore: Arc<Semaphore>,
    cancel: CancellationToken,
) {
    let snapshot = live.current();
    let current = snapshot
        .services
        .iter()
        .find(|service| service.key() == key)
        .and_then(|service| service.check.clone());
    let mut status = current
        .as_ref()
        .map(|check| check.status)
        .unwrap_or(HealthStatus::Unknown);
    let mut failures = current
        .as_ref()
        .map(|check| check.consecutive_failures)
        .unwrap_or(0);
    let mut last_ok = current.as_ref().and_then(|check| check.last_ok_at);

    let mut interval = tokio::time::interval(spec.interval);
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = cancel.cancelled() => break,
            _ = interval.tick() => {
                let Ok(permit) = semaphore.clone().try_acquire_owned() else {
                    debug!(service = %key.service_id, "probe dilewati: batas paralel tercapai");
                    continue;
                };
                let started = Instant::now();
                let result = client
                    .get(spec.url.clone())
                    .timeout(spec.timeout)
                    .send()
                    .await;
                drop(permit);
                let latency_ms = started.elapsed().as_secs_f64() * 1000.0;
                let checked_at = Utc::now();
                let (ok, reason) = match result {
                    Ok(response) => {
                        let status_code = response.status();
                        (status_code.is_success(), format!("HTTP {}", status_code.as_u16()))
                    }
                    Err(error) if error.is_timeout() => (false, "timeout".to_string()),
                    Err(error) => (false, format!("gagal terhubung: {}", classify(&error))),
                };
                let (next, next_failures) = advance(status, failures, ok);
                let previous = status;
                let changed = next != status;
                status = next;
                failures = next_failures;
                if ok {
                    last_ok = Some(checked_at);
                }
                let view = CheckView {
                    target_id: target_id.clone(),
                    url: crate::config::redact_url(&spec.url),
                    status,
                    consecutive_failures: failures,
                    last_checked_at: Some(checked_at),
                    last_ok_at: last_ok,
                    latency_ms: Some(latency_ms),
                    reason: reason.clone(),
                    stale: false,
                };
                live.update_check(&key, view);
                history.submit(HistoryCmd::Check(CheckResultRow {
                    scope: key.as_scope(),
                    target_id: target_id.clone(),
                    checked_at,
                    ok,
                    latency_ms: Some(latency_ms),
                    reason: reason.clone(),
                }));
                if changed {
                    if next == HealthStatus::Down {
                        alerts.service_down(&key, &reason);
                    } else if previous == HealthStatus::Down && next == HealthStatus::Up {
                        alerts.service_up(&key);
                    }
                    history.submit(HistoryCmd::Transition(TransitionRow {
                        scope: key.as_scope(),
                        target_id: target_id.clone(),
                        from: previous,
                        to: next,
                        reason: reason.clone(),
                        observed_at: checked_at,
                    }));
                }
                if !ok {
                    warn!(service = %key.service_id, reason = %reason, "health check gagal");
                }
            }
        }
    }
}

fn classify(error: &reqwest::Error) -> &'static str {
    if error.is_connect() {
        "koneksi ditolak atau DNS gagal"
    } else if error.is_request() {
        "permintaan tidak valid"
    } else if error.is_body() {
        "body respons gagal dibaca"
    } else {
        "kesalahan HTTP"
    }
}

#[cfg(test)]
mod tests {
    use super::advance;
    use crate::model::HealthStatus;

    #[test]
    fn two_failures_mark_down_and_success_recovers() {
        assert_eq!(advance(HealthStatus::Up, 0, true), (HealthStatus::Up, 0));
        assert_eq!(advance(HealthStatus::Up, 0, false), (HealthStatus::Up, 1));
        assert_eq!(advance(HealthStatus::Up, 1, false), (HealthStatus::Down, 2));
        assert_eq!(advance(HealthStatus::Down, 2, true), (HealthStatus::Up, 0));
    }

    #[test]
    fn first_failure_from_unknown_stays_unknown() {
        assert_eq!(
            advance(HealthStatus::Unknown, 0, false),
            (HealthStatus::Unknown, 1)
        );
        assert_eq!(
            advance(HealthStatus::Unknown, 1, false),
            (HealthStatus::Down, 2)
        );
    }
}
