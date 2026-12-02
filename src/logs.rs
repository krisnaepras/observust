use std::{collections::HashSet, sync::Arc, time::Duration};

use bollard::{
    Docker,
    query_parameters::{ListContainersOptionsBuilder, LogsOptionsBuilder},
};
use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::Command,
    sync::broadcast,
    task::JoinHandle,
    time::timeout,
};
use tracing::debug;

use crate::{
    config::{Catalog, LogSelector},
    live::LiveState,
    model::{LogEntry, LogLevel, LogSourceKind, ServiceKey},
};

const SCAN_LIMIT: usize = 10_000;
const SEARCH_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_RANGE_SECONDS: i64 = 7 * 24 * 3600;
const PAGE_LIMIT: usize = 100;
const MAX_MESSAGE_BYTES: usize = 16 * 1024;
const TRUNCATED_MARKER: &str = " … [dipotong]";

#[derive(Clone, Debug, Deserialize)]
pub struct LogQueryRequest {
    pub project_id: String,
    pub environment: String,
    pub service_id: String,
    pub source_id: String,
    pub from: i64,
    pub to: i64,
    #[serde(default)]
    pub keyword: String,
    #[serde(default)]
    pub level: Option<LogLevel>,
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct LogQueryResponse {
    pub entries: Vec<LogEntry>,
    pub next_cursor: Option<String>,
    pub partial: bool,
    pub reason: Option<String>,
    pub scanned: usize,
}

fn default_limit() -> usize {
    PAGE_LIMIT
}

#[derive(Debug, thiserror::Error)]
pub enum LogError {
    #[error("sumber log tidak dikenal")]
    UnknownSource,
    #[error("scope tidak cocok dengan sumber log")]
    ScopeMismatch,
    #[error("cursor tidak valid atau berasal dari filter lain")]
    InvalidCursor,
    #[error("rentang waktu tidak valid")]
    InvalidRange,
    #[error("permintaan tidak valid: {0}")]
    InvalidRequest(String),
    #[error("sumber tidak tersedia: {0}")]
    Unavailable(String),
    #[error("gagal membaca log: {0}")]
    Failed(String),
}

#[derive(Serialize, Deserialize)]
struct Cursor {
    before_us: i64,
    hash: String,
}

struct ScanOutcome {
    entries: Vec<LogEntry>,
    scanned: usize,
    oldest_us: Option<i64>,
    partial: bool,
    reason: Option<String>,
}

pub async fn search(
    catalog: &Catalog,
    request: &LogQueryRequest,
) -> Result<LogQueryResponse, LogError> {
    if request.from > request.to {
        return Err(LogError::InvalidRange);
    }
    if request.to - request.from > MAX_RANGE_SECONDS {
        return Err(LogError::InvalidRequest(
            "rentang log maksimal 7 hari".into(),
        ));
    }
    if request.limit == 0 || request.limit > 500 {
        return Err(LogError::InvalidRequest(
            "limit harus di antara 1 dan 500".into(),
        ));
    }
    let entry = catalog
        .sources
        .get(&request.source_id)
        .ok_or(LogError::UnknownSource)?;
    if entry.service.project_id != request.project_id
        || entry.service.environment != request.environment
        || entry.service.service_id != request.service_id
    {
        return Err(LogError::ScopeMismatch);
    }

    let hash = filter_hash(&request.source_id, &request.keyword, request.level);
    let before_us = match &request.cursor {
        Some(raw) => {
            let cursor: Cursor = serde_json::from_str(raw).map_err(|_| LogError::InvalidCursor)?;
            if cursor.hash != hash {
                return Err(LogError::InvalidCursor);
            }
            Some(cursor.before_us)
        }
        None => None,
    };
    let from_us = request.from.saturating_mul(1_000_000);
    let to_us = request.to.saturating_mul(1_000_000);
    let until_us = before_us
        .map(|before| before.saturating_sub(1))
        .unwrap_or(to_us);

    let outcome = match timeout(SEARCH_TIMEOUT, async {
        match entry.spec.kind {
            LogSourceKind::Journal => {
                journal_scan(&entry.spec.selector, &request.source_id, from_us, until_us).await
            }
            LogSourceKind::Docker => {
                docker_scan(&entry.spec.selector, &request.source_id, from_us, until_us).await
            }
        }
    })
    .await
    {
        Ok(result) => result?,
        Err(_) => {
            return Ok(LogQueryResponse {
                entries: Vec::new(),
                next_cursor: None,
                partial: true,
                reason: Some(
                    "Batas waktu pencarian 5 detik tercapai; persempit rentang waktu".into(),
                ),
                scanned: 0,
            });
        }
    };

    let mut entries: Vec<LogEntry> = outcome
        .entries
        .into_iter()
        .filter(|entry| {
            if let Some(level) = request.level
                && entry.level != level
            {
                return false;
            }
            request.keyword.is_empty()
                || entry
                    .message
                    .to_lowercase()
                    .contains(&request.keyword.to_lowercase())
        })
        .collect();
    entries.sort_by_key(|entry| std::cmp::Reverse(entry.at));
    let mut seen = HashSet::new();
    entries.retain(|entry| seen.insert(entry.id.clone()));

    let page_last_us = if entries.len() > request.limit {
        entries
            .get(request.limit - 1)
            .map(|entry| entry.at.timestamp_micros())
    } else {
        outcome.oldest_us
    };
    let more = entries.len() > request.limit || outcome.partial || outcome.scanned >= SCAN_LIMIT;
    entries.truncate(request.limit);
    let next_cursor = more.then_some(page_last_us).flatten().map(|before_us| {
        serde_json::to_string(&Cursor {
            before_us,
            hash: hash.clone(),
        })
        .unwrap_or_default()
    });
    let partial = outcome.partial || outcome.scanned >= SCAN_LIMIT;
    Ok(LogQueryResponse {
        entries,
        next_cursor,
        partial,
        reason: outcome.reason.or_else(|| {
            partial.then(|| "Batas 10.000 baris tercapai; persempit rentang waktu".into())
        }),
        scanned: outcome.scanned,
    })
}

async fn journal_scan(
    selector: &LogSelector,
    source_id: &str,
    from_us: i64,
    until_us: i64,
) -> Result<ScanOutcome, LogError> {
    let mut command = Command::new("journalctl");
    command
        .arg("--no-pager")
        .arg("--output=json")
        .arg("--reverse")
        .arg(format!("--since=@{}", format_micros(from_us)))
        .arg(format!("--until=@{}", format_micros(until_us)))
        .arg("-n")
        .arg(SCAN_LIMIT.to_string());
    match selector {
        LogSelector::JournalUnit(unit) => {
            command.arg("-u").arg(unit);
        }
        LogSelector::JournalContainer(container) => {
            command.arg(format!("CONTAINER_NAME={container}"));
        }
        LogSelector::DockerContainer(_) | LogSelector::DockerCompose { .. } => {
            return Err(LogError::InvalidRequest(
                "sumber Docker tidak bisa dibaca lewat journalctl".into(),
            ));
        }
    }
    let output = command.output().await.map_err(|error| {
        LogError::Unavailable(format!("journalctl tidak dapat dijalankan: {error}"))
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(LogError::Unavailable(format!(
            "journalctl keluar dengan {}: {}",
            output.status.code().unwrap_or(-1),
            stderr.lines().next().unwrap_or("tanpa pesan")
        )));
    }
    let mut entries = Vec::new();
    let mut scanned = 0;
    let mut oldest_us = None;
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        scanned += 1;
        if let Some(entry) = parse_journal_line(line, source_id) {
            oldest_us = Some(entry.at.timestamp_micros());
            entries.push(entry);
        }
    }
    Ok(ScanOutcome {
        entries,
        scanned,
        oldest_us,
        partial: scanned >= SCAN_LIMIT,
        reason: None,
    })
}

async fn docker_scan(
    selector: &LogSelector,
    source_id: &str,
    from_us: i64,
    until_us: i64,
) -> Result<ScanOutcome, LogError> {
    let docker = docker_client().await?;
    let containers = list_containers(&docker).await?;
    let selected: Vec<_> = containers
        .into_iter()
        .filter(|container| container_matches(container, selector))
        .collect();
    if selected.is_empty() {
        return Err(LogError::Unavailable(
            "container tidak ditemukan untuk selector ini".into(),
        ));
    }
    let mut entries = Vec::new();
    let mut scanned = 0;
    let mut oldest_us = None;
    for container in selected {
        if scanned >= SCAN_LIMIT {
            break;
        }
        let name = container
            .names
            .as_ref()
            .and_then(|names| names.first())
            .map(|name| name.trim_start_matches('/').to_string())
            .unwrap_or_else(|| container.id.clone().unwrap_or_else(|| "container".into()));
        let options = LogsOptionsBuilder::default()
            .stdout(true)
            .stderr(true)
            .timestamps(true)
            .follow(false)
            .since((from_us / 1_000_000).clamp(0, i32::MAX as i64) as i32)
            .until((until_us / 1_000_000).clamp(0, i32::MAX as i64) as i32)
            .tail(&(SCAN_LIMIT - scanned).to_string())
            .build();
        let container_id = container.id.unwrap_or_else(|| name.clone());
        let mut stream = docker.logs(&container_id, Some(options));
        while let Some(item) = stream.next().await {
            let output = item.map_err(|error| LogError::Failed(error.to_string()))?;
            let bytes = output.as_ref();
            for line in String::from_utf8_lossy(bytes).split('\n') {
                if line.is_empty() {
                    continue;
                }
                scanned += 1;
                if let Some(mut entry) = parse_docker_line(line, source_id, Some(&name)) {
                    oldest_us = Some(entry.at.timestamp_micros());
                    entry.id = format!("{}:{scanned}", entry.id);
                    entries.push(entry);
                }
                if scanned >= SCAN_LIMIT {
                    break;
                }
            }
            if scanned >= SCAN_LIMIT {
                break;
            }
        }
    }
    Ok(ScanOutcome {
        entries,
        scanned,
        oldest_us,
        partial: scanned >= SCAN_LIMIT,
        reason: None,
    })
}

pub fn parse_journal_line(line: &str, source_id: &str) -> Option<LogEntry> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    let timestamp = value
        .get("__REALTIME_TIMESTAMP")
        .and_then(|value| value.as_str())
        .and_then(|value| value.parse::<i64>().ok())?;
    let message = value.get("MESSAGE")?.as_str()?.to_string();
    let cursor = value
        .get("__CURSOR")
        .and_then(|value| value.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| format!("journal:{timestamp}:{:x}", fnv1a(&message)));
    let priority = value
        .get("PRIORITY")
        .and_then(|value| value.as_str())
        .map(str::to_string);
    let instance = value
        .get("_SYSTEMD_UNIT")
        .or_else(|| value.get("CONTAINER_NAME"))
        .or_else(|| value.get("SYSLOG_IDENTIFIER"))
        .and_then(|value| value.as_str())
        .map(str::to_string);
    Some(LogEntry {
        id: cursor,
        at: DateTime::from_timestamp_micros(timestamp).unwrap_or_else(Utc::now),
        level: LogLevel::from_priority(priority.as_deref()),
        message: truncate_message(message),
        source_id: source_id.into(),
        instance,
    })
}

fn parse_docker_line(line: &str, source_id: &str, instance: Option<&str>) -> Option<LogEntry> {
    let (timestamp, message) = line.split_once(' ')?;
    let at = DateTime::parse_from_rfc3339(timestamp)
        .ok()?
        .with_timezone(&Utc);
    let level = serde_json::from_str::<serde_json::Value>(message)
        .ok()
        .and_then(|value| {
            value
                .get("level")
                .and_then(|level| level.as_str())
                .map(|level| match level.to_ascii_lowercase().as_str() {
                    "error" | "fatal" | "panic" => LogLevel::Error,
                    "warn" | "warning" => LogLevel::Warn,
                    "info" => LogLevel::Info,
                    "debug" => LogLevel::Debug,
                    "trace" => LogLevel::Trace,
                    _ => LogLevel::Unknown,
                })
        })
        .unwrap_or_default();
    Some(LogEntry {
        id: format!("docker:{}:{:x}", at.timestamp_micros(), fnv1a(message)),
        at,
        level,
        message: truncate_message(message.to_string()),
        source_id: source_id.into(),
        instance: instance.map(str::to_string),
    })
}

fn truncate_message(mut message: String) -> String {
    if message.len() <= MAX_MESSAGE_BYTES {
        return message;
    }
    let mut end = MAX_MESSAGE_BYTES - TRUNCATED_MARKER.len();
    while !message.is_char_boundary(end) {
        end -= 1;
    }
    message.truncate(end);
    message.push_str(TRUNCATED_MARKER);
    message
}

fn filter_hash(source_id: &str, keyword: &str, level: Option<LogLevel>) -> String {
    format!(
        "{:016x}",
        fnv1a(&format!(
            "{source_id}\u{0}{keyword}\u{0}{}",
            level.map(LogLevel::as_str).unwrap_or("all")
        ))
    )
}

fn fnv1a(value: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in value.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn format_micros(value: i64) -> String {
    format!(
        "{}.{:06}",
        value.div_euclid(1_000_000),
        value.rem_euclid(1_000_000)
    )
}

pub async fn docker_client() -> Result<Docker, LogError> {
    Docker::connect_with_local_defaults().map_err(|error| {
        LogError::Unavailable(format!("Docker Engine tidak dapat dihubungi: {error}"))
    })
}

pub async fn list_containers(
    docker: &Docker,
) -> Result<Vec<bollard::models::ContainerSummary>, LogError> {
    let options = ListContainersOptionsBuilder::default().all(true).build();
    docker
        .list_containers(Some(options))
        .await
        .map_err(|error| LogError::Unavailable(format!("daftar container gagal dibaca: {error}")))
}

pub fn container_name(container: &bollard::models::ContainerSummary) -> Option<String> {
    container
        .names
        .as_ref()
        .and_then(|names| names.first())
        .map(|name| name.trim_start_matches('/').to_string())
}

pub fn container_matches(
    container: &bollard::models::ContainerSummary,
    selector: &LogSelector,
) -> bool {
    match selector {
        LogSelector::DockerContainer(name) => container_name(container).as_deref() == Some(name),
        LogSelector::DockerCompose { project, service } => {
            let labels = container.labels.as_ref();
            labels
                .and_then(|labels| labels.get("com.docker.compose.project"))
                .map(String::as_str)
                == Some(project)
                && labels
                    .and_then(|labels| labels.get("com.docker.compose.service"))
                    .map(String::as_str)
                    == Some(service)
        }
        LogSelector::JournalUnit(_) | LogSelector::JournalContainer(_) => false,
    }
}

pub struct LogHub {
    channels: std::collections::HashMap<String, Arc<SourceChannel>>,
    live: Arc<LiveState>,
}

struct SourceChannel {
    source_id: String,
    service: ServiceKey,
    selector: LogSelector,
    tx: broadcast::Sender<LogEntry>,
    state: Mutex<ChannelState>,
}

struct ChannelState {
    subscribers: usize,
    task: Option<JoinHandle<()>>,
}

pub struct LogSubscription {
    channel: Arc<SourceChannel>,
}

impl Drop for LogSubscription {
    fn drop(&mut self) {
        let mut state = self.channel.state.lock();
        state.subscribers = state.subscribers.saturating_sub(1);
        if state.subscribers == 0
            && let Some(task) = state.task.take()
        {
            task.abort();
        }
    }
}

impl LogHub {
    pub fn new(catalog: &Catalog, live: Arc<LiveState>) -> Arc<Self> {
        let mut channels = std::collections::HashMap::new();
        for (source_id, entry) in &catalog.sources {
            let (tx, _) = broadcast::channel(256);
            channels.insert(
                source_id.clone(),
                Arc::new(SourceChannel {
                    source_id: source_id.clone(),
                    service: entry.service.clone(),
                    selector: entry.spec.selector.clone(),
                    tx,
                    state: Mutex::new(ChannelState {
                        subscribers: 0,
                        task: None,
                    }),
                }),
            );
        }
        Arc::new(Self { channels, live })
    }

    pub fn subscribe(
        &self,
        source_id: &str,
    ) -> Result<(broadcast::Receiver<LogEntry>, LogSubscription), LogError> {
        let channel = self
            .channels
            .get(source_id)
            .ok_or(LogError::UnknownSource)?
            .clone();
        let receiver = channel.tx.subscribe();
        let mut state = channel.state.lock();
        if state.subscribers == 0 {
            let channel_clone = channel.clone();
            let live = self.live.clone();
            state.task = Some(tokio::spawn(tail_loop(channel_clone, live)));
        }
        state.subscribers += 1;
        drop(state);
        Ok((receiver, LogSubscription { channel }))
    }

    pub fn kind(&self, source_id: &str) -> Option<LogSourceKind> {
        self.channels
            .get(source_id)
            .map(|channel| match channel.selector {
                LogSelector::JournalUnit(_) | LogSelector::JournalContainer(_) => {
                    LogSourceKind::Journal
                }
                LogSelector::DockerContainer(_) | LogSelector::DockerCompose { .. } => {
                    LogSourceKind::Docker
                }
            })
    }
}

async fn tail_loop(channel: Arc<SourceChannel>, live: Arc<LiveState>) {
    let mut counter = 0u64;
    loop {
        let result = match channel.selector.clone() {
            LogSelector::JournalUnit(unit) => {
                journal_tail(&channel, &live, &unit, &mut counter).await
            }
            LogSelector::JournalContainer(container) => {
                journal_tail_container(&channel, &live, &container, &mut counter).await
            }
            LogSelector::DockerContainer(_) | LogSelector::DockerCompose { .. } => {
                docker_tail(&channel, &live, &mut counter).await
            }
        };
        match result {
            Ok(()) => break,
            Err(reason) => {
                set_available(&live, &channel, false, Some(reason));
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        }
    }
}

async fn journal_tail(
    channel: &SourceChannel,
    live: &LiveState,
    unit: &str,
    counter: &mut u64,
) -> Result<(), String> {
    let mut command = Command::new("journalctl");
    command
        .arg("--no-pager")
        .arg("--output=json")
        .arg("-f")
        .arg("-n")
        .arg("0")
        .arg("-u")
        .arg(unit);
    journal_tail_common(channel, live, command, counter).await
}

async fn journal_tail_container(
    channel: &SourceChannel,
    live: &LiveState,
    container: &str,
    counter: &mut u64,
) -> Result<(), String> {
    let mut command = Command::new("journalctl");
    command
        .arg("--no-pager")
        .arg("--output=json")
        .arg("-f")
        .arg("-n")
        .arg("0")
        .arg(format!("CONTAINER_NAME={container}"));
    journal_tail_common(channel, live, command, counter).await
}

async fn journal_tail_common(
    channel: &SourceChannel,
    live: &LiveState,
    mut command: Command,
    counter: &mut u64,
) -> Result<(), String> {
    let mut child = command
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| format!("journalctl tidak dapat dijalankan: {error}"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "stdout journalctl tidak tersedia".to_string())?;
    set_available(live, channel, true, None);
    let mut lines = BufReader::new(stdout).lines();
    while let Some(line) = lines
        .next_line()
        .await
        .map_err(|error| format!("membaca journalctl: {error}"))?
    {
        if let Some(entry) = parse_journal_line(&line, &channel.source_id) {
            *counter += 1;
            if channel.tx.send(entry).is_err() {
                break;
            }
        }
    }
    let _ = child.kill().await;
    Err("stream journald berhenti".into())
}

async fn docker_tail(
    channel: &SourceChannel,
    live: &LiveState,
    counter: &mut u64,
) -> Result<(), String> {
    let docker = docker_client().await.map_err(|error| error.to_string())?;
    let containers = list_containers(&docker)
        .await
        .map_err(|error| error.to_string())?;
    let container = containers
        .iter()
        .find(|container| container_matches(container, &channel.selector))
        .cloned()
        .ok_or_else(|| "container tidak ditemukan".to_string())?;
    let instance = container_name(&container);
    let id = container
        .id
        .clone()
        .unwrap_or_else(|| instance.clone().unwrap_or_else(|| "container".into()));
    let options = LogsOptionsBuilder::default()
        .stdout(true)
        .stderr(true)
        .timestamps(true)
        .follow(true)
        .tail("100")
        .build();
    let mut stream = docker.logs(&id, Some(options));
    set_available(live, channel, true, None);
    while let Some(item) = stream.next().await {
        let output = item.map_err(|error| error.to_string())?;
        let text = String::from_utf8_lossy(output.as_ref()).into_owned();
        for line in text.split('\n') {
            if line.is_empty() {
                continue;
            }
            if let Some(mut entry) =
                parse_docker_line(line, &channel.source_id, instance.as_deref())
            {
                *counter += 1;
                entry.id = format!("{}:{}", entry.id, counter);
                if channel.tx.send(entry).is_err() {
                    return Ok(());
                }
            }
        }
    }
    Err("stream Docker berhenti".into())
}

fn set_available(
    live: &LiveState,
    channel: &SourceChannel,
    available: bool,
    reason: Option<String>,
) {
    live.update_source(
        &channel.service,
        &channel.source_id,
        available,
        reason.clone(),
    );
    if !available {
        debug!(source = %channel.source_id, reason = ?reason, "sumber log tidak tersedia");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_journal_json() {
        let line = r#"{"__REALTIME_TIMESTAMP":"1700000000000000","__CURSOR":"s=abc","PRIORITY":"3","MESSAGE":"database timeout","_SYSTEMD_UNIT":"api.service"}"#;
        let entry = parse_journal_line(line, "api-log").unwrap();
        assert_eq!(entry.level, LogLevel::Error);
        assert_eq!(entry.message, "database timeout");
        assert_eq!(entry.id, "s=abc");
        assert_eq!(entry.at.timestamp(), 1_700_000_000);
    }

    #[test]
    fn docker_level_from_json_message() {
        let line = "2026-12-01T07:00:00.123456789Z {\"level\":\"warn\",\"msg\":\"slow\"}";
        let entry = parse_docker_line(line, "worker-log", Some("worker-1")).unwrap();
        assert_eq!(entry.level, LogLevel::Warn);
        assert_eq!(entry.instance.as_deref(), Some("worker-1"));
    }

    #[test]
    fn cursor_hash_depends_on_filter() {
        assert_ne!(
            filter_hash("source", "timeout", Some(LogLevel::Error)),
            filter_hash("source", "timeout", Some(LogLevel::Warn))
        );
    }

    #[test]
    fn truncates_large_messages_on_char_boundary() {
        let message = "é".repeat(10_000);
        let truncated = truncate_message(message);
        assert!(truncated.ends_with(TRUNCATED_MARKER));
        assert!(truncated.len() <= MAX_MESSAGE_BYTES);
    }

    #[test]
    fn formats_microseconds() {
        assert_eq!(format_micros(1_700_000_000_123_456), "1700000000.123456");
    }
}
