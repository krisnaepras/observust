use std::{env, sync::Arc, time::Duration};

use reqwest::Client;
use tokio::sync::mpsc;
use tracing::{debug, warn};

use crate::{
    config::NotificationsConfig,
    model::{IssueView, Scope, ServiceKey},
};

#[derive(Clone, Copy, Debug)]
pub enum AlertKind {
    IssueNew,
    IssueRegression,
    ServiceDown,
    ServiceUp,
}

impl AlertKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::IssueNew => "issue_new",
            Self::IssueRegression => "issue_regression",
            Self::ServiceDown => "service_down",
            Self::ServiceUp => "service_up",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::IssueNew => "Error baru",
            Self::IssueRegression => "Error berulang",
            Self::ServiceDown => "Layanan DOWN",
            Self::ServiceUp => "Layanan pulih",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Alert {
    pub kind: AlertKind,
    pub scope: Scope,
    pub title: String,
    pub message: String,
    pub issue_id: Option<i64>,
}

#[derive(Clone)]
pub struct AlertService {
    sender: mpsc::Sender<Alert>,
    dashboard_url: String,
}

struct Channels {
    webhook_url: Option<String>,
    telegram_bot_token: Option<String>,
    telegram_chat_id: Option<String>,
}

impl AlertService {
    pub fn spawn(settings: NotificationsConfig, client: Client) -> Arc<Self> {
        let channels = Channels {
            webhook_url: env_value(&settings.webhook_url_env),
            telegram_bot_token: env_value(&settings.telegram_bot_token_env),
            telegram_chat_id: env_value(&settings.telegram_chat_id_env),
        };
        let dashboard_url = settings.dashboard_url.trim_end_matches('/').to_string();
        let worker_dashboard = dashboard_url.clone();
        let (sender, mut receiver) = mpsc::channel(64);
        tokio::spawn(async move {
            while let Some(alert) = receiver.recv().await {
                dispatch(&client, &channels, &worker_dashboard, &alert).await;
            }
        });
        Arc::new(Self {
            sender,
            dashboard_url,
        })
    }

    pub fn dashboard_url(&self) -> &str {
        &self.dashboard_url
    }

    pub fn issue_new(&self, issue: &IssueView) {
        self.send(Alert {
            kind: AlertKind::IssueNew,
            scope: scope_of(issue),
            title: issue.error_type.clone(),
            message: issue.last_message.clone(),
            issue_id: Some(issue.id),
        });
    }

    pub fn issue_regression(&self, issue: &IssueView) {
        self.send(Alert {
            kind: AlertKind::IssueRegression,
            scope: scope_of(issue),
            title: issue.error_type.clone(),
            message: issue.last_message.clone(),
            issue_id: Some(issue.id),
        });
    }

    pub fn service_down(&self, key: &ServiceKey, reason: &str) {
        self.send(Alert {
            kind: AlertKind::ServiceDown,
            scope: key.as_scope(),
            title: format!("{} DOWN", key.service_id),
            message: reason.to_string(),
            issue_id: None,
        });
    }

    pub fn service_up(&self, key: &ServiceKey) {
        self.send(Alert {
            kind: AlertKind::ServiceUp,
            scope: key.as_scope(),
            title: format!("{} pulih", key.service_id),
            message: "Health check kembali sukses".into(),
            issue_id: None,
        });
    }

    fn send(&self, alert: Alert) {
        if let Err(error) = self.sender.try_send(alert) {
            warn!(error = %error, "antrean notifikasi penuh; alert dilewati");
        }
    }
}

fn env_value(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.trim().is_empty())
}

fn scope_of(issue: &IssueView) -> Scope {
    Scope {
        project_id: issue.project_id.clone(),
        environment: issue.environment.clone(),
        service_id: issue.service_id.clone(),
    }
}

async fn dispatch(client: &Client, channels: &Channels, dashboard_url: &str, alert: &Alert) {
    let path = if alert.issue_id.is_some() {
        "/errors"
    } else {
        "/services"
    };
    let url = format!("{dashboard_url}{path}");
    let text = format!(
        "[Observust] {}\n{}/{}/{}\n{}\n{}\n{}",
        alert.kind.label(),
        alert.scope.project_id,
        alert.scope.environment,
        alert.scope.service_id,
        alert.title,
        alert.message,
        url
    );

    if let Some(webhook) = &channels.webhook_url {
        let payload = serde_json::json!({
            "source": "observust",
            "type": alert.kind.as_str(),
            "project_id": alert.scope.project_id,
            "environment": alert.scope.environment,
            "service_id": alert.scope.service_id,
            "title": alert.title,
            "message": alert.message,
            "issue_id": alert.issue_id,
            "url": url,
            "text": text,
        });
        match client
            .post(webhook)
            .timeout(Duration::from_secs(10))
            .json(&payload)
            .send()
            .await
        {
            Ok(response) if response.status().is_success() => {
                debug!(kind = alert.kind.as_str(), "webhook terkirim")
            }
            Ok(response) => warn!(
                kind = alert.kind.as_str(),
                status = %response.status(),
                "webhook menolak notifikasi"
            ),
            Err(_) => warn!(kind = alert.kind.as_str(), "webhook gagal"),
        }
    }

    if let (Some(token), Some(chat_id)) = (&channels.telegram_bot_token, &channels.telegram_chat_id)
    {
        let endpoint = format!("https://api.telegram.org/bot{token}/sendMessage");
        let payload = serde_json::json!({
            "chat_id": chat_id,
            "text": truncate(&text, 4000),
            "disable_web_page_preview": true,
        });
        match client
            .post(&endpoint)
            .timeout(Duration::from_secs(10))
            .json(&payload)
            .send()
            .await
        {
            Ok(response) if response.status().is_success() => {
                debug!(kind = alert.kind.as_str(), "Telegram terkirim")
            }
            Ok(response) => warn!(
                kind = alert.kind.as_str(),
                status = %response.status(),
                "Telegram menolak notifikasi"
            ),
            Err(_) => warn!(kind = alert.kind.as_str(), "Telegram gagal"),
        }
    }
}

fn truncate(value: &str, max: usize) -> String {
    if value.len() <= max {
        return value.to_string();
    }
    let mut end = max;
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &value[..end])
}
