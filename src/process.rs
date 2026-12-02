use std::{collections::HashMap, sync::Arc, time::Duration};

use bollard::{Docker, query_parameters::EventsOptionsBuilder};
use chrono::Utc;
use futures_util::StreamExt;
use tokio::{sync::mpsc, task::JoinHandle, time::MissedTickBehavior};
use tokio_util::sync::CancellationToken;
use tracing::{debug, warn};

use crate::{
    config::{Catalog, LogSelector, ProcessSelector},
    live::LiveState,
    logs::{container_matches, docker_client, list_containers},
    model::{
        LogSourceKind, ProcessInstanceView, ProcessKind, ProcessStatus, ProcessView, ServiceKey,
    },
};

struct WatchTarget {
    source_id: String,
    log_kind: LogSourceKind,
    selector: ProcessSelector,
}

struct ServiceTargets {
    key: ServiceKey,
    targets: Vec<WatchTarget>,
}

pub fn spawn_process_watchers(
    catalog: Arc<Catalog>,
    live: Arc<LiveState>,
    cancel: CancellationToken,
) -> Vec<JoinHandle<()>> {
    let mut handles = Vec::new();
    let mut docker_targets = Vec::new();
    let mut systemd_units = Vec::new();

    for service in &catalog.services {
        let mut targets = Vec::new();
        for source in &service.log_sources {
            if let Some(selector) = &source.process {
                match selector {
                    ProcessSelector::SystemdUnit(unit) => {
                        systemd_units.push((service.key.clone(), unit.clone()));
                    }
                    ProcessSelector::DockerContainer(_) | ProcessSelector::DockerCompose { .. } => {
                        targets.push(WatchTarget {
                            source_id: source.source_id.clone(),
                            log_kind: source.kind,
                            selector: selector.clone(),
                        });
                    }
                }
            }
        }
        if !targets.is_empty() {
            docker_targets.push(ServiceTargets {
                key: service.key.clone(),
                targets,
            });
        }
    }

    if !docker_targets.is_empty() {
        handles.push(tokio::spawn(docker_watch(
            docker_targets,
            live.clone(),
            cancel.clone(),
        )));
    }
    for (key, unit) in systemd_units {
        handles.push(tokio::spawn(systemd_watch(
            key,
            unit,
            live.clone(),
            cancel.clone(),
        )));
    }
    handles
}

async fn docker_watch(
    targets: Vec<ServiceTargets>,
    live: Arc<LiveState>,
    cancel: CancellationToken,
) {
    let (notify, mut notifications) = mpsc::channel::<()>(1);
    if let Ok(docker) = docker_client().await {
        tokio::spawn(docker_events(docker, notify));
    }
    let mut interval = tokio::time::interval(Duration::from_secs(3));
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = cancel.cancelled() => break,
            _ = interval.tick() => refresh_docker(&targets, &live).await,
            _ = notifications.recv() => refresh_docker(&targets, &live).await,
        }
    }
}

async fn docker_events(docker: Docker, notify: mpsc::Sender<()>) {
    loop {
        let filters: HashMap<&str, Vec<&str>> = HashMap::from([("type", vec!["container"])]);
        let options = EventsOptionsBuilder::default().filters(&filters).build();
        let mut stream = docker.events(Some(options));
        while let Some(event) = stream.next().await {
            match event {
                Ok(_) => {
                    let _ = notify.try_send(());
                }
                Err(error) => {
                    debug!(error = %error, "stream event Docker terputus");
                    break;
                }
            }
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

async fn refresh_docker(targets: &[ServiceTargets], live: &LiveState) {
    let containers = match docker_client().await {
        Ok(docker) => match list_containers(&docker).await {
            Ok(containers) => containers,
            Err(error) => {
                mark_all_unavailable(targets, live, error.to_string());
                return;
            }
        },
        Err(error) => {
            mark_all_unavailable(targets, live, error.to_string());
            return;
        }
    };

    for target in targets {
        let mut instances = Vec::new();
        let mut sources = Vec::new();
        for watch in &target.targets {
            let log_selector = match &watch.selector {
                ProcessSelector::DockerContainer(name) => {
                    LogSelector::DockerContainer(name.clone())
                }
                ProcessSelector::DockerCompose { project, service } => LogSelector::DockerCompose {
                    project: project.clone(),
                    service: service.clone(),
                },
                ProcessSelector::SystemdUnit(_) => continue,
            };
            let matched: Vec<_> = containers
                .iter()
                .filter(|container| container_matches(container, &log_selector))
                .collect();
            for container in &matched {
                let name = crate::logs::container_name(container)
                    .unwrap_or_else(|| container.id.clone().unwrap_or_else(|| "container".into()));
                instances.push(ProcessInstanceView {
                    name,
                    kind: ProcessKind::Docker,
                    status: container_status(container),
                    reason: container.status.clone(),
                });
            }
            if watch.log_kind == LogSourceKind::Docker {
                sources.push((
                    watch.source_id.clone(),
                    !matched.is_empty(),
                    if !matched.is_empty() {
                        None
                    } else {
                        Some("container tidak ditemukan".into())
                    },
                ));
            }
        }
        apply_update(
            live,
            &target.key,
            ProcessKind::Docker,
            instances,
            sources,
            None,
        );
    }
}

fn mark_all_unavailable(targets: &[ServiceTargets], live: &LiveState, reason: String) {
    warn!(reason = %reason, "Docker Engine tidak tersedia");
    for target in targets {
        let sources = target
            .targets
            .iter()
            .filter(|watch| watch.log_kind == LogSourceKind::Docker)
            .map(|watch| (watch.source_id.clone(), false, Some(reason.clone())))
            .collect();
        apply_update(
            live,
            &target.key,
            ProcessKind::Docker,
            Vec::new(),
            sources,
            Some(reason.clone()),
        );
    }
}

fn container_status(container: &bollard::models::ContainerSummary) -> ProcessStatus {
    match container
        .state
        .as_ref()
        .map(|state| format!("{state:?}").to_ascii_lowercase())
        .as_deref()
    {
        Some("running") | Some("paused") | Some("restarting") => ProcessStatus::Running,
        Some("exited") | Some("dead") | Some("created") | Some("removing") => {
            ProcessStatus::Stopped
        }
        _ => ProcessStatus::Unknown,
    }
}

fn apply_update(
    live: &LiveState,
    key: &ServiceKey,
    kind: ProcessKind,
    new_instances: Vec<ProcessInstanceView>,
    sources: Vec<(String, bool, Option<String>)>,
    reason: Option<String>,
) {
    let snapshot = live.current();
    let Some(current) = snapshot
        .services
        .iter()
        .find(|service| &service.key() == key)
    else {
        return;
    };
    let mut instances: Vec<ProcessInstanceView> = current
        .process
        .instances
        .iter()
        .filter(|instance| instance.kind != kind)
        .cloned()
        .collect();
    instances.extend(new_instances);
    let status = if instances
        .iter()
        .any(|instance| instance.status == ProcessStatus::Running)
    {
        ProcessStatus::Running
    } else if !instances.is_empty()
        && instances
            .iter()
            .all(|instance| instance.status == ProcessStatus::Stopped)
    {
        ProcessStatus::Stopped
    } else {
        ProcessStatus::Unknown
    };
    let process = ProcessView {
        status,
        instances: instances.clone(),
        updated_at: Some(Utc::now()),
        reason: if status == ProcessStatus::Unknown {
            reason.or_else(|| Some("Status proses belum tersedia".into()))
        } else {
            None
        },
    };
    if process.status != current.process.status
        || process.instances != current.process.instances
        || process.reason != current.process.reason
    {
        live.update_process(key, process);
    }
    for (source_id, available, reason) in sources {
        if let Some(source) = current
            .log_sources
            .iter()
            .find(|source| source.source_id == source_id)
            && (source.available != available || source.reason != reason)
        {
            live.update_source(key, &source_id, available, reason);
        }
    }
}

#[cfg(target_os = "linux")]
async fn systemd_watch(
    key: ServiceKey,
    unit: String,
    live: Arc<LiveState>,
    cancel: CancellationToken,
) {
    use zbus::Proxy;

    loop {
        if cancel.is_cancelled() {
            break;
        }
        let result = systemd_session(&key, &unit, &live, &cancel).await;
        if let Err(reason) = result {
            if cancel.is_cancelled() {
                break;
            }
            let process = ProcessView {
                status: ProcessStatus::Unknown,
                instances: vec![ProcessInstanceView {
                    name: unit.clone(),
                    kind: ProcessKind::Systemd,
                    status: ProcessStatus::Unknown,
                    reason: Some(reason.clone()),
                }],
                updated_at: Some(Utc::now()),
                reason: Some(reason.clone()),
            };
            live.update_process(&key, process);
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    }

    async fn systemd_session(
        key: &ServiceKey,
        unit: &str,
        live: &LiveState,
        cancel: &CancellationToken,
    ) -> Result<(), String> {
        let connection = zbus::Connection::system()
            .await
            .map_err(|error| format!("system bus tidak tersedia: {error}"))?;
        let manager = Proxy::new(
            &connection,
            "org.freedesktop.systemd1",
            "/org/freedesktop/systemd1",
            "org.freedesktop.systemd1.Manager",
        )
        .await
        .map_err(|error| format!("proxy systemd gagal dibuat: {error}"))?;
        let path: zbus::OwnedObjectPath = manager
            .call("GetUnit", &(unit,))
            .await
            .map_err(|error| format!("unit {unit} tidak ditemukan: {error}"))?;
        let unit_proxy = Proxy::new(
            &connection,
            "org.freedesktop.systemd1",
            path.as_str(),
            "org.freedesktop.systemd1.Unit",
        )
        .await
        .map_err(|error| format!("proxy unit gagal dibuat: {error}"))?;
        let mut signals = unit_proxy
            .receive_signal("PropertiesChanged")
            .await
            .map_err(|error| format!("subscription status unit gagal: {error}"))?;

        loop {
            let active = unit_proxy
                .get_property::<String>("ActiveState")
                .await
                .map_err(|error| format!("membaca ActiveState gagal: {error}"))?;
            let status = match active.as_str() {
                "active" | "reloading" => ProcessStatus::Running,
                "inactive" | "failed" => ProcessStatus::Stopped,
                _ => ProcessStatus::Unknown,
            };
            live.update_process(
                key,
                ProcessView {
                    status,
                    instances: vec![ProcessInstanceView {
                        name: unit.into(),
                        kind: ProcessKind::Systemd,
                        status,
                        reason: Some(active.clone()),
                    }],
                    updated_at: Some(Utc::now()),
                    reason: (status == ProcessStatus::Unknown)
                        .then(|| format!("unit berstatus {active}")),
                },
            );
            tokio::select! {
                _ = cancel.cancelled() => return Ok(()),
                signal = signals.next() => {
                    if signal.is_none() {
                        return Err("stream signal systemd berhenti".into());
                    }
                }
            }
        }
    }
}

#[cfg(not(target_os = "linux"))]
async fn systemd_watch(
    key: ServiceKey,
    unit: String,
    live: Arc<LiveState>,
    cancel: CancellationToken,
) {
    let _ = &cancel;
    warn!(unit = %unit, "adapter systemd hanya tersedia di Linux");
    live.update_process(
        &key,
        ProcessView {
            status: ProcessStatus::Unknown,
            instances: vec![ProcessInstanceView {
                name: unit,
                kind: ProcessKind::Systemd,
                status: ProcessStatus::Unknown,
                reason: Some("systemd hanya tersedia di Linux".into()),
            }],
            updated_at: Some(Utc::now()),
            reason: Some("systemd hanya tersedia di Linux".into()),
        },
    );
}
