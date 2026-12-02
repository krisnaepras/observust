use std::{
    convert::Infallible,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use axum::{
    Json, Router,
    body::Body,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode, Uri, header},
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{get, post},
};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::time::Instant;
use tokio::sync::{Semaphore, broadcast};
use tokio_util::sync::CancellationToken;
use tower_http::{limit::RequestBodyLimitLayer, trace::TraceLayer};
use tracing::error;

use crate::{
    alerts::AlertService,
    config::Catalog,
    errors::{fingerprint, hash_token, validate_event},
    live::LiveState,
    logs::{LogError, LogHub, LogQueryRequest, LogQueryResponse, search},
    model::{
        ErrorEventRequest, IngestResponse, IssueDetail, IssueView, LogEntry, ServerEvent,
        StreamStateEvent,
    },
    storage::{IssueFilter, Storage},
};

#[derive(Clone)]
pub struct AppState {
    pub catalog: Arc<Catalog>,
    pub live: Arc<LiveState>,
    pub storage: Storage,
    pub logs: Arc<LogHub>,
    pub alerts: Arc<AlertService>,
    pub rate_limiter: Arc<TokenRateLimiter>,
    pub sse_limit: Arc<Semaphore>,
    pub shutdown: CancellationToken,
}

pub struct TokenRateLimiter {
    inner: Mutex<HashMap<String, (Instant, u32)>>,
}

impl TokenRateLimiter {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
        }
    }

    fn allow(&self, key: &str) -> bool {
        const LIMIT: u32 = 120;
        let mut inner = self.inner.lock();
        let entry = inner
            .entry(key.to_string())
            .or_insert_with(|| (Instant::now(), 0));
        if entry.0.elapsed() >= std::time::Duration::from_secs(60) {
            *entry = (Instant::now(), 0);
        }
        if entry.1 >= LIMIT {
            return false;
        }
        entry.1 += 1;
        true
    }
}

impl Default for TokenRateLimiter {
    fn default() -> Self {
        Self::new()
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/api/v1/snapshot", get(snapshot))
        .route("/api/v1/metrics", get(metrics))
        .route("/api/v1/services/{service_id}/checks", get(checks))
        .route("/api/v1/logs/query", post(logs_query))
        .route("/api/v1/error-events", post(ingest_error))
        .route("/api/v1/errors/issues", get(list_issues))
        .route("/api/v1/errors/issues/{id}", get(get_issue))
        .route("/api/v1/errors/issues/{id}/resolve", post(resolve_issue))
        .route("/api/v1/events", get(events))
        .route("/api/v1/healthz", get(healthz))
        .fallback(static_asset)
        .layer(RequestBodyLimitLayer::new(64 * 1024))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn healthz(State(state): State<AppState>) -> Json<serde_json::Value> {
    let snapshot = state.live.current();
    Json(json!({
        "status": "ok",
        "revision": snapshot.revision,
        "generated_at": snapshot.generated_at,
    }))
}

#[derive(Default, Deserialize)]
struct SnapshotQuery {
    project_id: Option<String>,
    environment: Option<String>,
    service_id: Option<String>,
}

async fn snapshot(
    State(state): State<AppState>,
    Query(query): Query<SnapshotQuery>,
) -> Result<Json<crate::model::Snapshot>, ApiError> {
    validate_scope(
        &state,
        &query.project_id,
        &query.environment,
        &query.service_id,
    )?;
    let mut current = (*state.live.current()).clone();
    filter_services(
        &mut current,
        &query.project_id,
        &query.environment,
        &query.service_id,
    );
    Ok(Json(current))
}

fn validate_scope(
    state: &AppState,
    project_id: &Option<String>,
    environment: &Option<String>,
    service_id: &Option<String>,
) -> Result<(), ApiError> {
    let Some(service_id) = service_id else {
        return Ok(());
    };
    let (Some(project_id), Some(environment)) = (project_id, environment) else {
        return Err(ApiError::bad_request(
            "scope_tidak_lengkap",
            "project_id dan environment wajib diisi jika service_id dipakai",
        ));
    };
    let key = crate::model::ServiceKey {
        project_id: project_id.clone(),
        environment: environment.clone(),
        service_id: service_id.clone(),
    };
    if state.catalog.service(&key).is_none() {
        return Err(ApiError::not_found(
            "layanan_tidak_dikenal",
            "layanan tidak ditemukan",
        ));
    }
    Ok(())
}

fn filter_services(
    snapshot: &mut crate::model::Snapshot,
    project_id: &Option<String>,
    environment: &Option<String>,
    service_id: &Option<String>,
) {
    if let Some(project_id) = project_id {
        snapshot
            .services
            .retain(|service| &service.project_id == project_id);
    }
    if let Some(environment) = environment {
        snapshot
            .services
            .retain(|service| &service.environment == environment);
    }
    if let Some(service_id) = service_id {
        snapshot
            .services
            .retain(|service| &service.service_id == service_id);
    }
}

#[derive(Deserialize)]
struct MetricsQuery {
    metric: String,
    #[serde(default = "default_series")]
    series: String,
    from: i64,
    to: i64,
    #[serde(default = "default_max_points")]
    max_points: usize,
}

fn default_series() -> String {
    "total".into()
}

fn default_max_points() -> usize {
    600
}

#[derive(Serialize)]
struct MetricsResponse {
    metric: String,
    series: String,
    points: Vec<crate::storage::MetricQueryRow>,
    truncated: bool,
}

async fn metrics(
    State(state): State<AppState>,
    Query(query): Query<MetricsQuery>,
) -> Result<Json<MetricsResponse>, ApiError> {
    const METRICS: [&str; 5] = ["cpu", "memory", "disk", "network_rx", "network_tx"];
    if !METRICS.contains(&query.metric.as_str()) {
        return Err(ApiError::bad_request(
            "metrik_tidak_dikenal",
            "metrik tidak dikenal",
        ));
    }
    if query.series.len() > 64 {
        return Err(ApiError::bad_request(
            "seri_tidak_valid",
            "nama seri terlalu panjang",
        ));
    }
    if query.from > query.to {
        return Err(ApiError::bad_request(
            "rentang_tidak_valid",
            "from harus <= to",
        ));
    }
    let max_range = i64::from(state.catalog.retention_days) * 86400;
    if query.to - query.from > max_range {
        return Err(ApiError::bad_request(
            "rentang_terlalu_besar",
            "rentang melebihi retensi yang dikonfigurasi",
        ));
    }
    let max_points = query.max_points.clamp(10, 2000);
    let points = state
        .storage
        .query_metrics(
            state.catalog.host_id.clone(),
            query.metric.clone(),
            query.series.clone(),
            query.from,
            query.to,
            max_points,
        )
        .await
        .map_err(ApiError::internal)?;
    let truncated = points.len() >= max_points;
    Ok(Json(MetricsResponse {
        metric: query.metric,
        series: query.series,
        points,
        truncated,
    }))
}

#[derive(Deserialize)]
struct ChecksQuery {
    project_id: String,
    environment: String,
    from: Option<i64>,
    to: Option<i64>,
}

#[derive(Serialize)]
struct ChecksResponse {
    service_id: String,
    target_id: Option<String>,
    results: Vec<crate::storage::CheckResultRowView>,
    transitions: Vec<crate::storage::TransitionRowView>,
}

async fn checks(
    State(state): State<AppState>,
    Path(service_id): Path<String>,
    Query(query): Query<ChecksQuery>,
) -> Result<Json<ChecksResponse>, ApiError> {
    let scope = crate::model::Scope {
        project_id: query.project_id.clone(),
        environment: query.environment.clone(),
        service_id: service_id.clone(),
    };
    let key = crate::model::ServiceKey::new(&scope);
    let service = state
        .catalog
        .service(&key)
        .ok_or_else(|| ApiError::not_found("layanan_tidak_dikenal", "layanan tidak ditemukan"))?;
    let to = query.to.unwrap_or_else(now_seconds);
    let from = query.from.unwrap_or(to - 86400);
    if from > to {
        return Err(ApiError::bad_request(
            "rentang_tidak_valid",
            "from harus <= to",
        ));
    }
    let max_range = i64::from(state.catalog.retention_days) * 86400;
    if to - from > max_range {
        return Err(ApiError::bad_request(
            "rentang_terlalu_besar",
            "rentang melebihi retensi yang dikonfigurasi",
        ));
    }
    let history = state
        .storage
        .check_history(scope, from, to)
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(ChecksResponse {
        service_id,
        target_id: service.check.as_ref().map(|check| check.target_id.clone()),
        results: history.results,
        transitions: history.transitions,
    }))
}

async fn logs_query(
    State(state): State<AppState>,
    Json(request): Json<LogQueryRequest>,
) -> Result<Json<LogQueryResponse>, ApiError> {
    search(&state.catalog, &request)
        .await
        .map(Json)
        .map_err(map_log_error)
}

fn map_log_error(error: LogError) -> ApiError {
    match error {
        LogError::UnknownSource => ApiError::not_found("sumber_tidak_dikenal", error.to_string()),
        LogError::ScopeMismatch => {
            ApiError::forbidden("scope_tidak_cocok", "sumber bukan milik layanan ini")
        }
        LogError::InvalidCursor => ApiError::bad_request("cursor_tidak_valid", error.to_string()),
        LogError::InvalidRange | LogError::InvalidRequest(_) => {
            ApiError::bad_request("permintaan_tidak_valid", error.to_string())
        }
        LogError::Unavailable(_) | LogError::Failed(_) => {
            ApiError::unavailable("log_tidak_tersedia", error.to_string())
        }
    }
}

fn bearer_token(headers: &HeaderMap) -> Result<&str, ApiError> {
    let value = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .ok_or_else(|| ApiError::unauthorized("token_tidak_ada", "header Authorization wajib"))?;
    value
        .strip_prefix("Bearer ")
        .filter(|token| !token.trim().is_empty())
        .ok_or_else(|| ApiError::unauthorized("token_tidak_valid", "format token tidak valid"))
}

async fn ingest_error(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<ErrorEventRequest>,
) -> Result<(StatusCode, Json<IngestResponse>), ApiError> {
    let token = bearer_token(&headers)?;
    let token_hash = hash_token(token);
    if !state.rate_limiter.allow(&token_hash) {
        return Err(ApiError::too_many(
            "rate_limit",
            "terlalu banyak event; coba lagi nanti",
        ));
    }
    let scope = state
        .storage
        .authenticate_token(token_hash)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::unauthorized("token_tidak_valid", "token tidak valid"))?;
    validate_event(&request)
        .map_err(|message| ApiError::bad_request("event_tidak_valid", message))?;
    let event_fingerprint = fingerprint(
        &scope,
        &request.error_type,
        request.stacktrace.as_deref(),
        &request.message,
    );
    let outcome = state
        .storage
        .ingest_error(scope, event_fingerprint, request)
        .await
        .map_err(ApiError::internal)?;
    let status = outcome.issue.status.clone();
    if !outcome.duplicate {
        if outcome.created {
            state.alerts.issue_new(&outcome.issue);
        } else if outcome.reopened {
            state.alerts.issue_regression(&outcome.issue);
        }
        let _ = state
            .live
            .events()
            .send(ServerEvent::ErrorIssue(Box::new(outcome.issue.clone())));
    }
    let response_status = if outcome.duplicate {
        StatusCode::OK
    } else {
        StatusCode::ACCEPTED
    };
    Ok((
        response_status,
        Json(IngestResponse {
            issue_id: outcome.issue.id,
            duplicate: outcome.duplicate,
            status,
        }),
    ))
}

#[derive(Deserialize)]
struct IssuesQuery {
    project_id: Option<String>,
    environment: Option<String>,
    service_id: Option<String>,
    status: Option<String>,
    limit: Option<usize>,
}

#[derive(Serialize)]
struct IssuesResponse {
    issues: Vec<IssueView>,
}

async fn list_issues(
    State(state): State<AppState>,
    Query(query): Query<IssuesQuery>,
) -> Result<Json<IssuesResponse>, ApiError> {
    let status = match query.status.as_deref() {
        None | Some("all") => None,
        Some("open") => Some("open".to_string()),
        Some("resolved") => Some("resolved".to_string()),
        Some(_) => {
            return Err(ApiError::bad_request(
                "status_tidak_valid",
                "status harus open, resolved, atau all",
            ));
        }
    };
    let issues = state
        .storage
        .list_issues(IssueFilter {
            project_id: query.project_id,
            environment: query.environment,
            service_id: query.service_id,
            status,
            limit: query.limit.unwrap_or(100),
        })
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(IssuesResponse { issues }))
}

async fn get_issue(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<IssueDetail>, ApiError> {
    state
        .storage
        .get_issue(id)
        .await
        .map_err(ApiError::internal)?
        .map(Json)
        .ok_or_else(|| ApiError::not_found("issue_tidak_ditemukan", "issue tidak ditemukan"))
}

async fn resolve_issue(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<IssueView>, ApiError> {
    let issue = state
        .storage
        .resolve_issue(id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("issue_tidak_ditemukan", "issue tidak ditemukan"))?;
    let _ = state
        .live
        .events()
        .send(ServerEvent::ErrorIssue(Box::new(issue.clone())));
    Ok(Json(issue))
}

#[derive(Default, Deserialize)]
struct EventsQuery {
    source_id: Option<String>,
    project_id: Option<String>,
    environment: Option<String>,
    service_id: Option<String>,
}

async fn events(
    State(state): State<AppState>,
    Query(query): Query<EventsQuery>,
) -> Result<Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>>, ApiError> {
    validate_scope(
        &state,
        &query.project_id,
        &query.environment,
        &query.service_id,
    )?;
    if let (Some(source_id), Some(service_id)) = (&query.source_id, &query.service_id) {
        let entry = state.catalog.sources.get(source_id).ok_or_else(|| {
            ApiError::not_found("sumber_tidak_dikenal", "sumber log tidak ditemukan")
        })?;
        let project_id = query.project_id.as_deref().unwrap_or("");
        let environment = query.environment.as_deref().unwrap_or("");
        if entry.service.project_id != project_id
            || entry.service.environment != environment
            || entry.service.service_id != *service_id
        {
            return Err(ApiError::forbidden(
                "scope_tidak_cocok",
                "sumber log bukan milik layanan ini",
            ));
        }
    }
    let permit =
        state.sse_limit.clone().try_acquire_owned().map_err(|_| {
            ApiError::unavailable("kapasitas_sse_penuh", "terlalu banyak koneksi live")
        })?;

    let (log_rx, subscription) = if let Some(source_id) = &query.source_id {
        let (rx, subscription) = state.logs.subscribe(source_id).map_err(map_log_error)?;
        (Some(rx), Some(subscription))
    } else {
        (None, None)
    };
    let mut log_rx = log_rx;
    let mut event_rx = state.live.events().subscribe();
    let shutdown = state.shutdown.clone();
    let mut snapshot = (*state.live.current()).clone();
    filter_services(
        &mut snapshot,
        &query.project_id,
        &query.environment,
        &query.service_id,
    );
    let snapshot_data = serde_json::to_string(&snapshot).unwrap_or_else(|_| "{}".into());

    let stream = async_stream::stream! {
        let _permit = permit;
        let _subscription = subscription;
        yield Ok::<_, Infallible>(Event::default().event("snapshot").data(snapshot_data));
        loop {
            tokio::select! {
                _ = shutdown.cancelled() => break,
                event = event_rx.recv() => {
                    match event {
                        Ok(event) => {
                            if event_in_scope(&event, &query) {
                                yield Ok::<_, Infallible>(
                                    Event::default().event(event.name()).data(event.data())
                                );
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(missed)) => {
                            let state = StreamStateEvent {
                                source_id: None,
                                state: "gap".into(),
                                message: Some(format!("{missed} event live terlewat; muat ulang snapshot")),
                            };
                            yield Ok::<_, Infallible>(
                                Event::default().event("stream_state").data(serde_json::to_string(&state).unwrap_or_default())
                            );
                        }
                        Err(broadcast::error::RecvError::Closed) => break,
                    }
                }
                line = next_log(&mut log_rx) => {
                    match line {
                        LogNext::Entry(entry) => {
                            yield Ok::<_, Infallible>(
                                Event::default().event("log_line").data(serde_json::to_string(&entry).unwrap_or_default())
                            );
                        }
                        LogNext::Lagged(missed) => {
                            let state = StreamStateEvent {
                                source_id: query.source_id.clone(),
                                state: "gap".into(),
                                message: Some(format!("{missed} baris log terlewat")),
                            };
                            yield Ok::<_, Infallible>(
                                Event::default().event("stream_state").data(serde_json::to_string(&state).unwrap_or_default())
                            );
                        }
                        LogNext::Closed => {
                            log_rx = None;
                            let state = StreamStateEvent {
                                source_id: query.source_id.clone(),
                                state: "gap".into(),
                                message: Some("Stream log berhenti; pilih sumber atau coba lagi".into()),
                            };
                            yield Ok::<_, Infallible>(
                                Event::default().event("stream_state").data(serde_json::to_string(&state).unwrap_or_default())
                            );
                        }
                    }
                }
            }
        }
    };

    Ok(Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keepalive"),
    ))
}

enum LogNext {
    Entry(LogEntry),
    Lagged(u64),
    Closed,
}

fn event_in_scope(event: &ServerEvent, query: &EventsQuery) -> bool {
    let (project_id, environment, service_id) = match event {
        ServerEvent::ServiceState(service) => (
            &service.project_id,
            &service.environment,
            &service.service_id,
        ),
        ServerEvent::ErrorIssue(issue) => {
            (&issue.project_id, &issue.environment, &issue.service_id)
        }
        _ => return true,
    };
    let matches = |filter: &Option<String>, value: &String| {
        filter.as_ref().is_none_or(|filter| filter == value)
    };
    matches(&query.project_id, project_id)
        && matches(&query.environment, environment)
        && matches(&query.service_id, service_id)
}

async fn next_log(rx: &mut Option<broadcast::Receiver<LogEntry>>) -> LogNext {
    match rx {
        Some(receiver) => match receiver.recv().await {
            Ok(entry) => LogNext::Entry(entry),
            Err(broadcast::error::RecvError::Lagged(missed)) => LogNext::Lagged(missed),
            Err(broadcast::error::RecvError::Closed) => LogNext::Closed,
        },
        None => std::future::pending().await,
    }
}

fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(rust_embed::Embed)]
#[folder = "web/dist/"]
struct Assets;

async fn static_asset(uri: Uri) -> Response {
    let requested = uri.path().trim_start_matches('/');
    let path = if requested.is_empty() {
        "index.html"
    } else {
        requested
    };
    let served = if let Some(file) = Assets::get(path) {
        Some((file, path))
    } else if path.contains('.') {
        None
    } else {
        Assets::get("index.html").map(|file| (file, "index.html"))
    };
    let Some((file, served_path)) = served else {
        return (StatusCode::NOT_FOUND, "Tidak ditemukan").into_response();
    };
    let mime = mime_guess::from_path(served_path)
        .first_or_octet_stream()
        .to_string();
    let is_hashed = served_path.starts_with("assets/");
    let cache: &'static str = if is_hashed {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let mut response = Response::new(Body::from(file.data));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&mime)
            .unwrap_or(HeaderValue::from_static("application/octet-stream")),
    );
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    response.headers_mut().insert(
        HeaderName::from_static("content-security-policy"),
        HeaderValue::from_static(
            "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'",
        ),
    );
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}

pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    message: String,
}

impl ApiError {
    fn bad_request(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            code,
            message: message.into(),
        }
    }

    fn not_found(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::NOT_FOUND,
            code,
            message: message.into(),
        }
    }

    fn forbidden(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::FORBIDDEN,
            code,
            message: message.into(),
        }
    }

    fn unauthorized(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            code,
            message: message.into(),
        }
    }

    fn too_many(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::TOO_MANY_REQUESTS,
            code,
            message: message.into(),
        }
    }

    fn unavailable(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::SERVICE_UNAVAILABLE,
            code,
            message: message.into(),
        }
    }

    fn internal(error: anyhow::Error) -> Self {
        error!(error = %error, "permintaan API gagal");
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            code: "internal",
            message: "terjadi kesalahan internal".into(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let retry = self.status == StatusCode::SERVICE_UNAVAILABLE
            || self.status == StatusCode::TOO_MANY_REQUESTS;
        let body = Json(json!({
            "error": self.code,
            "message": self.message,
        }));
        let mut response = (self.status, body).into_response();
        if retry {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from_static("5"));
        }
        response
    }
}
