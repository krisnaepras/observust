use std::{
    collections::{HashMap, HashSet},
    net::SocketAddr,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use url::Url;

use crate::model::{LogSourceKind, ProcessKind, ServiceKey};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub server: ServerConfig,
    #[serde(default)]
    pub database: DatabaseConfig,
    pub host: HostConfig,
    #[serde(default)]
    pub notifications: NotificationsConfig,
    #[serde(default)]
    pub services: Vec<ServiceConfig>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerConfig {
    #[serde(default = "default_listen")]
    pub listen: String,
    #[serde(default = "default_max_sse")]
    pub max_sse_connections: usize,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            listen: default_listen(),
            max_sse_connections: default_max_sse(),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatabaseConfig {
    #[serde(default = "default_database_path")]
    pub path: PathBuf,
    #[serde(default = "default_retention_days")]
    pub retention_days: u32,
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            path: default_database_path(),
            retention_days: default_retention_days(),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostConfig {
    #[serde(default = "default_host_id")]
    pub id: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotificationsConfig {
    #[serde(default = "default_dashboard_url")]
    pub dashboard_url: String,
    #[serde(default = "default_webhook_env")]
    pub webhook_url_env: String,
    #[serde(default = "default_telegram_token_env")]
    pub telegram_bot_token_env: String,
    #[serde(default = "default_telegram_chat_env")]
    pub telegram_chat_id_env: String,
}

impl Default for NotificationsConfig {
    fn default() -> Self {
        Self {
            dashboard_url: default_dashboard_url(),
            webhook_url_env: default_webhook_env(),
            telegram_bot_token_env: default_telegram_token_env(),
            telegram_chat_id_env: default_telegram_chat_env(),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceConfig {
    pub project_id: String,
    pub service_id: String,
    #[serde(default = "default_environment")]
    pub environment: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub check: Option<CheckConfig>,
    #[serde(default, rename = "logs")]
    pub log_sources: Vec<LogSourceConfig>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckConfig {
    pub url: String,
    #[serde(default = "default_check_interval")]
    pub interval_seconds: u64,
    #[serde(default = "default_check_timeout")]
    pub timeout_seconds: u64,
    #[serde(default)]
    pub target_id: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogSourceConfig {
    #[serde(default)]
    pub source_id: Option<String>,
    pub kind: LogKind,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub container: Option<String>,
    #[serde(default)]
    pub compose_project: Option<String>,
    #[serde(default)]
    pub compose_service: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogKind {
    Journal,
    Docker,
}

impl LogKind {
    fn as_model(self) -> LogSourceKind {
        match self {
            Self::Journal => LogSourceKind::Journal,
            Self::Docker => LogSourceKind::Docker,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Catalog {
    pub host_id: String,
    pub listen: SocketAddr,
    pub database_path: PathBuf,
    pub retention_days: u32,
    pub max_sse_connections: usize,
    pub notifications: NotificationsConfig,
    pub services: Vec<ServiceEntry>,
    pub sources: HashMap<String, SourceEntry>,
}

#[derive(Clone, Debug)]
pub struct ServiceEntry {
    pub key: ServiceKey,
    pub name: String,
    pub check: Option<CheckSpec>,
    pub log_sources: Vec<LogSourceSpec>,
}

#[derive(Clone, Debug)]
pub struct CheckSpec {
    pub target_id: String,
    pub url: Url,
    pub interval: Duration,
    pub timeout: Duration,
}

#[derive(Clone, Debug)]
pub struct LogSourceSpec {
    pub source_id: String,
    pub kind: LogSourceKind,
    pub selector: LogSelector,
    pub process: Option<ProcessSelector>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LogSelector {
    JournalUnit(String),
    JournalContainer(String),
    DockerContainer(String),
    DockerCompose { project: String, service: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProcessSelector {
    SystemdUnit(String),
    DockerContainer(String),
    DockerCompose { project: String, service: String },
}

#[derive(Clone, Debug)]
pub struct SourceEntry {
    pub service: ServiceKey,
    pub spec: LogSourceSpec,
}

impl Catalog {
    pub fn from_config(config: &Config) -> Result<Self> {
        validate_token("host.id", &config.host.id)?;
        let listen: SocketAddr = config
            .server
            .listen
            .parse()
            .with_context(|| format!("server.listen tidak valid: {}", config.server.listen))?;
        let mut notifications = config.notifications.clone();
        if notifications.dashboard_url.trim().is_empty() {
            let host = if listen.ip().is_unspecified() {
                "127.0.0.1".parse().expect("host loopback valid")
            } else {
                listen.ip()
            };
            notifications.dashboard_url =
                format!("http://{}", SocketAddr::new(host, listen.port()));
        }
        if config.server.max_sse_connections == 0 {
            bail!("server.max_sse_connections harus lebih besar dari 0");
        }
        if config.database.path.as_os_str().is_empty() {
            bail!("database.path tidak boleh kosong");
        }
        if config.database.retention_days == 0 {
            bail!("database.retention_days harus lebih besar dari 0");
        }

        let mut services = Vec::with_capacity(config.services.len());
        let mut service_keys = HashSet::new();
        let mut target_ids = HashSet::new();
        let mut source_ids = HashSet::new();
        let mut sources = HashMap::new();

        for (index, service) in config.services.iter().enumerate() {
            let scope = format!("services[{index}]");
            validate_token(&format!("{scope}.project_id"), &service.project_id)?;
            validate_token(&format!("{scope}.service_id"), &service.service_id)?;
            validate_token(&format!("{scope}.environment"), &service.environment)?;
            let key = ServiceKey {
                project_id: service.project_id.clone(),
                environment: service.environment.clone(),
                service_id: service.service_id.clone(),
            };
            if !service_keys.insert(key.clone()) {
                bail!(
                    "layanan duplikat: {}/{}/{}",
                    key.project_id,
                    key.environment,
                    key.service_id
                );
            }
            if service.check.is_none() && service.log_sources.is_empty() {
                bail!(
                    "layanan {}/{}/{} harus memiliki check HTTP atau minimal satu sumber log",
                    key.project_id,
                    key.environment,
                    key.service_id
                );
            }

            let check = if let Some(check) = &service.check {
                let url = Url::parse(&check.url)
                    .with_context(|| format!("{scope}.check.url tidak valid: {}", check.url))?;
                if !matches!(url.scheme(), "http" | "https") {
                    bail!("{scope}.check.url harus memakai skema http atau https");
                }
                if url.host_str().is_none() {
                    bail!("{scope}.check.url harus memiliki host");
                }
                if check.interval_seconds == 0 || check.interval_seconds > 3600 {
                    bail!("{scope}.check.interval_seconds harus di antara 1 dan 3600");
                }
                if check.timeout_seconds == 0 || check.timeout_seconds > 60 {
                    bail!("{scope}.check.timeout_seconds harus di antara 1 dan 60");
                }
                if check.timeout_seconds > check.interval_seconds {
                    bail!("{scope}.check.timeout_seconds tidak boleh melebihi interval_seconds");
                }
                let target_id = check.target_id.clone().unwrap_or_else(|| {
                    format!(
                        "{}-{}-{}-http",
                        key.project_id, key.environment, key.service_id
                    )
                });
                validate_token(&format!("{scope}.check.target_id"), &target_id)?;
                if !target_ids.insert(target_id.clone()) {
                    bail!("target_id duplikat: {target_id}");
                }
                Some(CheckSpec {
                    target_id,
                    url,
                    interval: Duration::from_secs(check.interval_seconds),
                    timeout: Duration::from_secs(check.timeout_seconds),
                })
            } else {
                None
            };

            if service.log_sources.len() > 1
                && service
                    .log_sources
                    .iter()
                    .any(|source| source.source_id.is_none())
            {
                bail!(
                    "layanan {}/{}/{} memiliki beberapa sumber log; setiap sumber wajib menulis source_id",
                    key.project_id,
                    key.environment,
                    key.service_id
                );
            }

            let mut log_sources = Vec::with_capacity(service.log_sources.len());
            for (log_index, source) in service.log_sources.iter().enumerate() {
                let log_scope = format!("{scope}.logs[{log_index}]");
                let source_id = source
                    .source_id
                    .clone()
                    .unwrap_or_else(|| format!("{}-log", key.service_id));
                validate_token(&format!("{log_scope}.source_id"), &source_id)?;
                if !source_ids.insert(source_id.clone()) {
                    bail!("source_id duplikat: {source_id}");
                }
                let (selector, process) = resolve_log_selector(&log_scope, source)?;
                let spec = LogSourceSpec {
                    source_id: source_id.clone(),
                    kind: source.kind.as_model(),
                    selector,
                    process,
                };
                sources.insert(
                    source_id.clone(),
                    SourceEntry {
                        service: key.clone(),
                        spec: spec.clone(),
                    },
                );
                log_sources.push(spec);
            }

            services.push(ServiceEntry {
                key,
                name: service
                    .name
                    .clone()
                    .unwrap_or_else(|| service.service_id.clone()),
                check,
                log_sources,
            });
        }

        Ok(Self {
            host_id: config.host.id.clone(),
            listen,
            database_path: config.database.path.clone(),
            retention_days: config.database.retention_days,
            max_sse_connections: config.server.max_sse_connections,
            notifications,
            services,
            sources,
        })
    }

    pub fn service(&self, key: &ServiceKey) -> Option<&ServiceEntry> {
        self.services.iter().find(|service| &service.key == key)
    }
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("membaca konfigurasi {}", path.display()))?;
        let config: Self = toml::from_str(&raw)
            .with_context(|| format!("mem-parsing konfigurasi {}", path.display()))?;
        Ok(config)
    }
}

fn resolve_log_selector(
    scope: &str,
    source: &LogSourceConfig,
) -> Result<(LogSelector, Option<ProcessSelector>)> {
    let has_compose = source.compose_project.is_some() || source.compose_service.is_some();
    match source.kind {
        LogKind::Journal => {
            if source.unit.is_some() && source.container.is_some() {
                bail!("{scope}: unit dan container tidak boleh dipakai bersama");
            }
            if has_compose {
                bail!("{scope}: compose_project/compose_service hanya untuk kind = \"docker\"");
            }
            if let Some(unit) = &source.unit {
                validate_token(&format!("{scope}.unit"), unit)?;
                return Ok((
                    LogSelector::JournalUnit(unit.clone()),
                    Some(ProcessSelector::SystemdUnit(unit.clone())),
                ));
            }
            if let Some(container) = &source.container {
                validate_token(&format!("{scope}.container"), container)?;
                return Ok((
                    LogSelector::JournalContainer(container.clone()),
                    Some(ProcessSelector::DockerContainer(container.clone())),
                ));
            }
            bail!("{scope}: kind = \"journal\" membutuhkan unit atau container");
        }
        LogKind::Docker => {
            if source.unit.is_some() {
                bail!("{scope}: unit hanya untuk kind = \"journal\"");
            }
            match (
                &source.container,
                &source.compose_project,
                &source.compose_service,
            ) {
                (Some(container), None, None) => {
                    validate_token(&format!("{scope}.container"), container)?;
                    Ok((
                        LogSelector::DockerContainer(container.clone()),
                        Some(ProcessSelector::DockerContainer(container.clone())),
                    ))
                }
                (None, Some(project), Some(service)) => {
                    validate_token(&format!("{scope}.compose_project"), project)?;
                    validate_token(&format!("{scope}.compose_service"), service)?;
                    Ok((
                        LogSelector::DockerCompose {
                            project: project.clone(),
                            service: service.clone(),
                        },
                        Some(ProcessSelector::DockerCompose {
                            project: project.clone(),
                            service: service.clone(),
                        }),
                    ))
                }
                (None, None, None) => {
                    bail!(
                        "{scope}: kind = \"docker\" membutuhkan container atau pasangan compose_project + compose_service"
                    )
                }
                (Some(_), _, _) => {
                    bail!(
                        "{scope}: container tidak boleh digabung dengan compose_project/compose_service"
                    )
                }
                _ => bail!("{scope}: compose_project dan compose_service harus diisi bersama"),
            }
        }
    }
}

fn validate_token(field: &str, value: &str) -> Result<()> {
    if value.is_empty() {
        bail!("{field} tidak boleh kosong");
    }
    if value.len() > 128 {
        bail!("{field} melebihi 128 karakter");
    }
    if value
        .chars()
        .any(|character| character.is_control() || character.is_whitespace() || character == '/')
    {
        bail!(
            "{field} hanya boleh berisi huruf, angka, titik, garis, atau garis bawah tanpa spasi"
        );
    }
    Ok(())
}

pub fn redact_url(url: &Url) -> String {
    let mut copy = url.clone();
    if !copy.username().is_empty() {
        let _ = copy.set_username("redacted");
    }
    if copy.password().is_some() {
        let _ = copy.set_password(Some("redacted"));
    }
    let sensitive = [
        "token",
        "accesstoken",
        "apikey",
        "xapikey",
        "key",
        "secret",
        "password",
        "pass",
        "authorization",
        "auth",
    ];
    let pairs: Vec<(String, String)> = copy
        .query_pairs()
        .map(|(name, value)| {
            let normalized: String = name
                .chars()
                .filter(|character| *character != '-' && *character != '_')
                .collect::<String>()
                .to_ascii_lowercase();
            if sensitive.contains(&normalized.as_str()) {
                (name.into_owned(), "redacted".into())
            } else {
                (name.into_owned(), value.into_owned())
            }
        })
        .collect();
    if pairs.is_empty() {
        copy.set_query(None);
    } else {
        copy.query_pairs_mut().clear().extend_pairs(pairs);
    }
    copy.to_string()
}

fn default_listen() -> String {
    "127.0.0.1:61234".into()
}

fn default_max_sse() -> usize {
    16
}

fn default_database_path() -> PathBuf {
    PathBuf::from("/var/lib/observust/monitor.db")
}

fn default_retention_days() -> u32 {
    7
}

fn default_host_id() -> String {
    "local".into()
}

fn default_dashboard_url() -> String {
    String::new()
}

fn default_webhook_env() -> String {
    "OBSERVUST_WEBHOOK_URL".into()
}

fn default_telegram_token_env() -> String {
    "OBSERVUST_TELEGRAM_BOT_TOKEN".into()
}

fn default_telegram_chat_env() -> String {
    "OBSERVUST_TELEGRAM_CHAT_ID".into()
}

fn default_environment() -> String {
    "default".into()
}

fn default_check_interval() -> u64 {
    30
}

fn default_check_timeout() -> u64 {
    3
}

pub fn process_kind(selector: &ProcessSelector) -> ProcessKind {
    match selector {
        ProcessSelector::SystemdUnit(_) => ProcessKind::Systemd,
        ProcessSelector::DockerContainer(_) | ProcessSelector::DockerCompose { .. } => {
            ProcessKind::Docker
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
[server]
listen = "127.0.0.1:61234"

[database]
path = "/tmp/monitor.db"

[host]
id = "vps-01"

[[services]]
project_id = "website"
service_id = "public"

[services.check]
url = "https://example.com/"

[[services]]
project_id = "crm"
environment = "production"
service_id = "api"
name = "CRM API"

[[services.logs]]
source_id = "crm-api-log"
kind = "journal"
unit = "crm-api.service"
"#;

    #[test]
    fn default_listen_is_uncommon_port() {
        assert_eq!(default_listen(), "127.0.0.1:61234");
        let config: Config = toml::from_str(
            "[host]
id = \"vps-01\"

[[services]]
project_id = \"p\"
service_id = \"s\"

[services.check]
url = \"http://127.0.0.1:9/\"
",
        )
        .unwrap();
        let catalog = Catalog::from_config(&config).unwrap();
        assert_eq!(catalog.listen.port(), 61234);
    }

    #[test]
    fn derives_dashboard_url_from_listen() {
        let config: Config = toml::from_str(SAMPLE).unwrap();
        let catalog = Catalog::from_config(&config).unwrap();
        assert_eq!(
            catalog.notifications.dashboard_url,
            "http://127.0.0.1:61234"
        );
    }

    #[test]
    fn parses_sample_and_defaults() {
        let config: Config = toml::from_str(SAMPLE).unwrap();
        let catalog = Catalog::from_config(&config).unwrap();
        assert_eq!(catalog.host_id, "vps-01");
        assert_eq!(catalog.services.len(), 2);
        let website = &catalog.services[0];
        assert_eq!(website.name, "public");
        assert_eq!(website.key.environment, "default");
        let check = website.check.as_ref().unwrap();
        assert_eq!(check.target_id, "website-default-public-http");
        assert_eq!(check.interval, Duration::from_secs(30));
        assert_eq!(catalog.services[1].log_sources[0].source_id, "crm-api-log");
    }

    #[test]
    fn rejects_multiple_sources_without_ids() {
        let mut config: Config = toml::from_str(SAMPLE).unwrap();
        let source = config.services[1].log_sources[0].clone();
        config.services[1].log_sources = vec![
            LogSourceConfig {
                source_id: None,
                ..source.clone()
            },
            LogSourceConfig {
                source_id: None,
                ..source
            },
        ];
        let error = Catalog::from_config(&config).unwrap_err().to_string();
        assert!(error.contains("wajib menulis source_id"));
    }

    #[test]
    fn rejects_partial_compose() {
        let mut config: Config = toml::from_str(SAMPLE).unwrap();
        config.services[1].log_sources[0] = LogSourceConfig {
            source_id: Some("worker".into()),
            kind: LogKind::Docker,
            unit: None,
            container: None,
            compose_project: Some("crm".into()),
            compose_service: None,
        };
        let error = Catalog::from_config(&config).unwrap_err().to_string();
        assert!(error.contains("harus diisi bersama"));
    }

    #[test]
    fn redacts_sensitive_query_values() {
        let url =
            Url::parse("https://user:pass@example.com/health?token=abc&page=2&X-Api-Key=secret")
                .unwrap();
        let redacted = redact_url(&url);
        assert!(!redacted.contains("abc"));
        assert!(!redacted.contains("secret"));
        assert!(!redacted.contains("pass"));
        assert!(redacted.contains("page=2"));
    }
}
