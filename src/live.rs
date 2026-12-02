use std::{collections::BTreeMap, sync::Arc, time::Duration};

use chrono::{DateTime, Utc};
use parking_lot::RwLock;
use tokio::sync::{broadcast, watch};

use crate::{
    config::{Catalog, ServiceEntry, redact_url},
    metrics::HostSample,
    model::{
        CheckView, HealthStatus, HostView, LogSourceView, MetricBuffer, MetricPoint, ProcessView,
        SCHEMA_VERSION, ServerEvent, ServiceKey, ServiceView, Snapshot,
    },
    storage::Storage,
};

#[derive(Clone)]
struct CheckState {
    view: CheckView,
    interval: Duration,
    timeout: Duration,
}

#[derive(Clone)]
struct ServiceLive {
    key: ServiceKey,
    name: String,
    check: Option<CheckState>,
    process: ProcessView,
    log_sources: Vec<LogSourceView>,
}

struct Inner {
    revision: u64,
    host: HostView,
    services: BTreeMap<ServiceKey, ServiceLive>,
    buffer: Vec<MetricPoint>,
}

pub struct LiveState {
    host_id: String,
    inner: RwLock<Inner>,
    watch: watch::Sender<Arc<Snapshot>>,
    events: broadcast::Sender<ServerEvent>,
}

impl LiveState {
    pub fn new(catalog: &Catalog, events: broadcast::Sender<ServerEvent>) -> Arc<Self> {
        let mut services = BTreeMap::new();
        for service in &catalog.services {
            services.insert(service.key.clone(), initial_service(service));
        }
        let inner = Inner {
            revision: 1,
            host: HostView {
                id: catalog.host_id.clone(),
                cpu_percent: None,
                memory: None,
                disks: Vec::new(),
                networks: Vec::new(),
                last_sample_at: None,
                stale: true,
            },
            services,
            buffer: Vec::new(),
        };
        let snapshot = Arc::new(build_snapshot(&inner));
        let (watch, _) = watch::channel(snapshot);
        Arc::new(Self {
            host_id: catalog.host_id.clone(),
            inner: RwLock::new(inner),
            watch,
            events,
        })
    }

    pub fn current(&self) -> Arc<Snapshot> {
        let inner = self.inner.read();
        Arc::new(build_snapshot(&inner))
    }

    pub fn subscribe(&self) -> watch::Receiver<Arc<Snapshot>> {
        self.watch.subscribe()
    }

    pub fn events(&self) -> broadcast::Sender<ServerEvent> {
        self.events.clone()
    }

    pub async fn restore_checks(&self, storage: &Storage, catalog: &Catalog) {
        for service in &catalog.services {
            let Some(check) = &service.check else {
                continue;
            };
            let Ok(Some((checked_at, ok))) = storage
                .latest_check(service.key.as_scope(), check.target_id.clone())
                .await
            else {
                continue;
            };
            let mut guard = self.inner.write();
            if let Some(live) = guard.services.get_mut(&service.key)
                && let Some(state) = live.check.as_mut()
            {
                state.view.status = if ok {
                    HealthStatus::Up
                } else {
                    HealthStatus::Down
                };
                state.view.last_checked_at = Some(checked_at);
                state.view.last_ok_at = ok.then_some(checked_at);
                state.view.reason = "Status dipulihkan dari histori".into();
            }
        }
        self.publish();
    }

    pub fn push_sample(&self, sample: HostSample) {
        let mut guard = self.inner.write();
        guard.host.cpu_percent = sample.point.cpu_percent;
        guard.host.memory = sample.memory;
        guard.host.disks = sample.disks;
        guard.host.networks = sample.networks;
        guard.host.last_sample_at = Some(sample.point.at);
        guard.buffer.push(sample.point.clone());
        if guard.buffer.len() > 300 {
            guard.buffer.remove(0);
        }
        self.publish_locked(&mut guard);
        drop(guard);
        let _ = self.events.send(ServerEvent::MetricSample(sample.point));
    }

    pub fn update_check(&self, key: &ServiceKey, check: CheckView) {
        let mut guard = self.inner.write();
        if let Some(service) = guard.services.get_mut(key)
            && let Some(state) = service.check.as_mut()
        {
            state.view = check;
        }
        self.publish_locked(&mut guard);
        let view = guard.services.get(key).map(service_view);
        drop(guard);
        if let Some(view) = view {
            let _ = self.events.send(ServerEvent::ServiceState(Box::new(view)));
        }
    }

    pub fn update_process(&self, key: &ServiceKey, process: ProcessView) {
        let mut guard = self.inner.write();
        if let Some(service) = guard.services.get_mut(key) {
            service.process = process;
        }
        self.publish_locked(&mut guard);
        let view = guard.services.get(key).map(service_view);
        drop(guard);
        if let Some(view) = view {
            let _ = self.events.send(ServerEvent::ServiceState(Box::new(view)));
        }
    }

    pub fn update_source(
        &self,
        key: &ServiceKey,
        source_id: &str,
        available: bool,
        reason: Option<String>,
    ) {
        let mut guard = self.inner.write();
        if let Some(service) = guard.services.get_mut(key)
            && let Some(source) = service
                .log_sources
                .iter_mut()
                .find(|source| source.source_id == source_id)
        {
            source.available = available;
            source.reason = reason;
        }
        self.publish_locked(&mut guard);
        let view = guard.services.get(key).map(service_view);
        drop(guard);
        if let Some(view) = view {
            let _ = self.events.send(ServerEvent::ServiceState(Box::new(view)));
        }
    }

    pub fn host_id(&self) -> &str {
        &self.host_id
    }

    fn publish(&self) {
        let mut guard = self.inner.write();
        self.publish_locked(&mut guard);
    }

    fn publish_locked(&self, inner: &mut Inner) {
        inner.revision += 1;
        let snapshot = Arc::new(build_snapshot(inner));
        self.watch.send_replace(snapshot);
    }
}

fn initial_service(service: &ServiceEntry) -> ServiceLive {
    let check = service.check.as_ref().map(|spec| CheckState {
        view: CheckView {
            target_id: spec.target_id.clone(),
            url: redact_url(&spec.url),
            status: HealthStatus::Unknown,
            consecutive_failures: 0,
            last_checked_at: None,
            last_ok_at: None,
            latency_ms: None,
            reason: "Belum ada hasil check".into(),
            stale: true,
        },
        interval: spec.interval,
        timeout: spec.timeout,
    });
    let log_sources = service
        .log_sources
        .iter()
        .map(|source| LogSourceView {
            source_id: source.source_id.clone(),
            kind: source.kind,
            available: false,
            reason: Some("Belum diperiksa".into()),
        })
        .collect();
    ServiceLive {
        key: service.key.clone(),
        name: service.name.clone(),
        check,
        process: ProcessView::default(),
        log_sources,
    }
}

fn build_snapshot(inner: &Inner) -> Snapshot {
    let now = Utc::now();
    let stale_host = inner
        .host
        .last_sample_at
        .map(|at| now.signed_duration_since(at) > chrono::Duration::seconds(3))
        .unwrap_or(true);
    Snapshot {
        schema_version: SCHEMA_VERSION,
        revision: inner.revision,
        generated_at: now,
        host: HostView {
            stale: stale_host,
            ..inner.host.clone()
        },
        services: inner.services.values().map(service_view).collect(),
        metric_buffer: MetricBuffer {
            step_seconds: 1,
            samples: inner.buffer.clone(),
        },
    }
}

fn service_view(service: &ServiceLive) -> ServiceView {
    let now = Utc::now();
    let mut process = service.process.clone();
    if process
        .updated_at
        .map(|at| now.signed_duration_since(at) > chrono::Duration::seconds(15))
        .unwrap_or(true)
        && process.status == crate::model::ProcessStatus::Unknown
    {
        process.reason = process
            .reason
            .or_else(|| Some("Status proses belum tersedia".into()));
    }
    ServiceView {
        project_id: service.key.project_id.clone(),
        environment: service.key.environment.clone(),
        service_id: service.key.service_id.clone(),
        name: service.name.clone(),
        check: service
            .check
            .as_ref()
            .map(|state| fresh_check(&state.view, state.interval, state.timeout, now)),
        process,
        log_sources: service.log_sources.clone(),
    }
}

fn fresh_check(
    check: &CheckView,
    interval: Duration,
    timeout: Duration,
    now: DateTime<Utc>,
) -> CheckView {
    let freshness = chrono::Duration::from_std(interval * 3 + timeout).unwrap_or_default();
    let stale = check
        .last_checked_at
        .map(|at| now.signed_duration_since(at) > freshness)
        .unwrap_or(true);
    CheckView {
        stale,
        ..check.clone()
    }
}
