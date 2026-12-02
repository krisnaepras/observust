use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Scope {
    pub project_id: String,
    pub environment: String,
    pub service_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ServiceKey {
    pub project_id: String,
    pub environment: String,
    pub service_id: String,
}

impl ServiceKey {
    pub fn new(scope: &Scope) -> Self {
        Self {
            project_id: scope.project_id.clone(),
            environment: scope.environment.clone(),
            service_id: scope.service_id.clone(),
        }
    }

    pub fn as_scope(&self) -> Scope {
        Scope {
            project_id: self.project_id.clone(),
            environment: self.environment.clone(),
            service_id: self.service_id.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HealthStatus {
    Up,
    Down,
    #[default]
    Unknown,
}

impl HealthStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProcessStatus {
    Running,
    Stopped,
    #[default]
    Unknown,
}

impl ProcessStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Stopped => "stopped",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProcessKind {
    Docker,
    Systemd,
}

impl ProcessKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Docker => "docker",
            Self::Systemd => "systemd",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogSourceKind {
    Journal,
    Docker,
}

impl LogSourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Journal => "journal",
            Self::Docker => "docker",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Error,
    Warn,
    Info,
    Debug,
    Trace,
    #[default]
    Unknown,
}

impl LogLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warn => "warn",
            Self::Info => "info",
            Self::Debug => "debug",
            Self::Trace => "trace",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_priority(priority: Option<&str>) -> Self {
        match priority.and_then(|value| value.parse::<u8>().ok()) {
            Some(0..=3) => Self::Error,
            Some(4) => Self::Warn,
            Some(5..=6) => Self::Info,
            Some(7) => Self::Debug,
            _ => Self::Unknown,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LogEntry {
    pub id: String,
    pub at: DateTime<Utc>,
    pub level: LogLevel,
    pub message: String,
    pub source_id: String,
    pub instance: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MemoryView {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_percent: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiskView {
    pub mount: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_percent: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NetworkView {
    pub interface: String,
    pub rx_bytes_per_sec: f64,
    pub tx_bytes_per_sec: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HostView {
    pub id: String,
    pub cpu_percent: Option<f64>,
    pub memory: Option<MemoryView>,
    pub disks: Vec<DiskView>,
    pub networks: Vec<NetworkView>,
    pub last_sample_at: Option<DateTime<Utc>>,
    pub stale: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MetricPoint {
    pub at: DateTime<Utc>,
    pub cpu_percent: Option<f64>,
    pub memory_used_percent: Option<f64>,
    pub disk_used_percent: Option<f64>,
    pub net_rx_bytes_per_sec: Option<f64>,
    pub net_tx_bytes_per_sec: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MetricBuffer {
    pub step_seconds: u32,
    pub samples: Vec<MetricPoint>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CheckView {
    pub target_id: String,
    pub url: String,
    pub status: HealthStatus,
    pub consecutive_failures: u32,
    pub last_checked_at: Option<DateTime<Utc>>,
    pub last_ok_at: Option<DateTime<Utc>>,
    pub latency_ms: Option<f64>,
    pub reason: String,
    pub stale: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProcessInstanceView {
    pub name: String,
    pub kind: ProcessKind,
    pub status: ProcessStatus,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProcessView {
    pub status: ProcessStatus,
    pub instances: Vec<ProcessInstanceView>,
    pub updated_at: Option<DateTime<Utc>>,
    pub reason: Option<String>,
}

impl Default for ProcessView {
    fn default() -> Self {
        Self {
            status: ProcessStatus::Unknown,
            instances: Vec::new(),
            updated_at: None,
            reason: Some("Sumber proses belum tersedia".into()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LogSourceView {
    pub source_id: String,
    pub kind: LogSourceKind,
    pub available: bool,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ServiceView {
    pub project_id: String,
    pub environment: String,
    pub service_id: String,
    pub name: String,
    pub check: Option<CheckView>,
    pub process: ProcessView,
    pub log_sources: Vec<LogSourceView>,
}

impl ServiceView {
    pub fn key(&self) -> ServiceKey {
        ServiceKey {
            project_id: self.project_id.clone(),
            environment: self.environment.clone(),
            service_id: self.service_id.clone(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub schema_version: u32,
    pub revision: u64,
    pub generated_at: DateTime<Utc>,
    pub host: HostView,
    pub services: Vec<ServiceView>,
    pub metric_buffer: MetricBuffer,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StreamStateEvent {
    pub source_id: Option<String>,
    pub state: String,
    pub message: Option<String>,
}

#[derive(Clone, Debug)]
pub enum ServerEvent {
    MetricSample(MetricPoint),
    ServiceState(Box<ServiceView>),
    ErrorIssue(Box<IssueView>),
    StreamState(StreamStateEvent),
}

impl ServerEvent {
    pub fn name(&self) -> &'static str {
        match self {
            Self::MetricSample(_) => "metric_sample",
            Self::ServiceState(_) => "service_state",
            Self::ErrorIssue(_) => "error_issue",
            Self::StreamState(_) => "stream_state",
        }
    }

    pub fn data(&self) -> String {
        match self {
            Self::MetricSample(point) => serde_json::to_string(point),
            Self::ServiceState(service) => serde_json::to_string(service),
            Self::ErrorIssue(issue) => serde_json::to_string(issue),
            Self::StreamState(state) => serde_json::to_string(state),
        }
        .unwrap_or_else(|_| "{}".into())
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct ErrorEventRequest {
    pub event_id: String,
    pub occurred_at: DateTime<Utc>,
    pub error_type: String,
    pub message: String,
    #[serde(default)]
    pub stacktrace: Option<String>,
    #[serde(default)]
    pub release: Option<String>,
    #[serde(default)]
    pub trace_id: Option<String>,
    #[serde(default)]
    pub request_id: Option<String>,
    #[serde(default)]
    pub context: Option<serde_json::Value>,
    #[serde(default)]
    pub breadcrumbs: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IssueView {
    pub id: i64,
    pub project_id: String,
    pub environment: String,
    pub service_id: String,
    pub error_type: String,
    pub status: String,
    pub event_count: i64,
    pub first_seen: DateTime<Utc>,
    pub last_seen: DateTime<Utc>,
    pub last_message: String,
    pub last_release: Option<String>,
    pub last_trace_id: Option<String>,
    pub last_request_id: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ErrorEventView {
    pub id: i64,
    pub event_id: String,
    pub occurred_at: DateTime<Utc>,
    pub received_at: DateTime<Utc>,
    pub message: String,
    pub stacktrace: Option<String>,
    pub release: Option<String>,
    pub trace_id: Option<String>,
    pub request_id: Option<String>,
    pub context: Option<serde_json::Value>,
    pub breadcrumbs: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Serialize)]
pub struct IssueDetail {
    #[serde(flatten)]
    pub issue: IssueView,
    pub events: Vec<ErrorEventView>,
}

#[derive(Clone, Debug, Serialize)]
pub struct IngestResponse {
    pub issue_id: i64,
    pub duplicate: bool,
    pub status: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MetricBucket {
    pub host_id: String,
    pub metric: String,
    pub series: String,
    pub bucket_start: i64,
    pub sample_count: u64,
    pub last_value: f64,
    pub max_value: f64,
}

#[derive(Clone, Debug)]
pub struct CheckResultRow {
    pub scope: Scope,
    pub target_id: String,
    pub checked_at: DateTime<Utc>,
    pub ok: bool,
    pub latency_ms: Option<f64>,
    pub reason: String,
}

#[derive(Clone, Debug)]
pub struct TransitionRow {
    pub scope: Scope,
    pub target_id: String,
    pub from: HealthStatus,
    pub to: HealthStatus,
    pub reason: String,
    pub observed_at: DateTime<Utc>,
}
