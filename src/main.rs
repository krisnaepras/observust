use std::{env, path::PathBuf, process::ExitCode, sync::Arc, time::Duration};

use anyhow::{Context, Result};
use chrono::Utc;
use observust::{
    alerts::AlertService,
    checks,
    config::{Catalog, Config},
    doctor,
    errors::{generate_token, hash_token},
    http::{AppState, router},
    live::LiveState,
    logs::LogHub,
    metrics,
    process::spawn_process_watchers,
    storage::{HistoryCmd, HistoryQueue, Storage},
};
use tokio::{net::TcpListener, task::JoinHandle, time::MissedTickBehavior};
use tokio_util::sync::CancellationToken;
use tracing::{error, info};
use tracing_subscriber::EnvFilter;

const DEFAULT_CONFIG: &str = "/etc/observust/config.toml";

enum Command {
    Run,
    Doctor { probe_http: bool },
    Token(TokenAction),
    Help,
    Version,
}

enum TokenAction {
    Create {
        project_id: String,
        environment: String,
        service_id: String,
        name: String,
    },
    List,
    Revoke {
        id: i64,
    },
}

struct Args {
    command: Command,
    config: PathBuf,
}

#[tokio::main]
async fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(message) => {
            eprintln!("{message}");
            eprintln!("Jalankan `observust --help` untuk bantuan.");
            return ExitCode::from(2);
        }
    };
    if matches!(args.command, Command::Help) {
        print_help();
        return ExitCode::SUCCESS;
    }
    if matches!(args.command, Command::Version) {
        println!("observust {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    init_tracing();

    let config = match Config::load(&args.config) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("Gagal memuat konfigurasi: {error:#}");
            return ExitCode::from(1);
        }
    };
    let catalog = match Catalog::from_config(&config) {
        Ok(catalog) => Arc::new(catalog),
        Err(error) => {
            eprintln!("Konfigurasi tidak valid: {error:#}");
            return ExitCode::from(1);
        }
    };

    match args.command {
        Command::Doctor { probe_http } => match doctor::run(&catalog, probe_http).await {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::from(1),
            Err(error) => {
                eprintln!("Doctor gagal: {error:#}");
                ExitCode::from(1)
            }
        },
        Command::Run => match run(catalog).await {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                error!(error = %error, "server berhenti dengan kesalahan");
                eprintln!("Server gagal: {error:#}");
                ExitCode::from(1)
            }
        },
        Command::Token(action) => match run_token(action, &args.config).await {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("Perintah token gagal: {error:#}");
                ExitCode::from(1)
            }
        },
        Command::Help | Command::Version => ExitCode::SUCCESS,
    }
}

async fn run_token(action: TokenAction, config_path: &std::path::Path) -> Result<()> {
    let config = Config::load(config_path)?;
    let storage = Storage::open(&config.database.path).await?;
    match action {
        TokenAction::Create {
            project_id,
            environment,
            service_id,
            name,
        } => {
            if project_id.trim().is_empty()
                || service_id.trim().is_empty()
                || environment.trim().is_empty()
            {
                anyhow::bail!("project, environment, dan service wajib diisi");
            }
            let scope = observust::model::Scope {
                project_id,
                environment,
                service_id,
            };
            let token = generate_token();
            let hash = hash_token(&token);
            let id = storage.create_token(scope.clone(), name, hash).await?;
            println!("Token service dibuat (ID {id}, hanya ditampilkan sekali):");
            println!();
            println!("{token}");
            println!();
            println!("Simpan sebagai environment variable di backend:");
            println!("  export OBSERVUST_TOKEN='{token}'");
            println!();
            println!(
                "Scope: {}/{}/{}",
                scope.project_id, scope.environment, scope.service_id
            );
        }
        TokenAction::List => {
            let tokens = storage.list_tokens().await?;
            if tokens.is_empty() {
                println!("Belum ada token.");
                return Ok(());
            }
            println!(
                "{:<5} {:<36} {:<8} {:<24} {:<24}",
                "ID", "SCOPE", "STATUS", "NAMA", "DIBUAT"
            );
            for token in tokens {
                println!(
                    "{:<5} {:<36} {:<8} {:<24} {:<24}",
                    token.id,
                    format!(
                        "{}/{}/{}",
                        token.project_id, token.environment, token.service_id
                    ),
                    if token.revoked { "dicabut" } else { "aktif" },
                    token.name,
                    token.created_at.to_rfc3339()
                );
            }
        }
        TokenAction::Revoke { id } => {
            if storage.revoke_token(id).await? {
                println!("Token {id} dicabut.");
            } else {
                println!("Token {id} tidak ditemukan atau sudah dicabut.");
            }
        }
    }
    Ok(())
}

async fn run(catalog: Arc<Catalog>) -> Result<()> {
    let storage = Storage::open(&catalog.database_path)
        .await
        .context("membuka penyimpanan histori")?;
    let (events, _) = tokio::sync::broadcast::channel(1024);
    let live = LiveState::new(&catalog, events.clone());
    live.restore_checks(&storage, &catalog).await;
    let history = HistoryQueue::spawn(storage.clone(), events.clone());
    let log_hub = LogHub::new(&catalog, live.clone());
    let client = checks::client().context("membuat HTTP client")?;
    let alert_client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .context("membuat HTTP client notifikasi")?;
    let alerts = AlertService::spawn(catalog.notifications.clone(), alert_client);
    let cancel = CancellationToken::new();

    let mut tasks: Vec<JoinHandle<()>> = Vec::new();
    tasks.push(tokio::spawn(metrics::run_collector(
        live.clone(),
        history.clone(),
        catalog.host_id.clone(),
        cancel.clone(),
    )));
    tasks.extend(checks::spawn_checks(
        catalog.clone(),
        live.clone(),
        history.clone(),
        alerts.clone(),
        client,
        cancel.clone(),
    ));
    tasks.extend(spawn_process_watchers(
        catalog.clone(),
        live.clone(),
        cancel.clone(),
    ));
    tasks.push(tokio::spawn(retention_task(
        history.clone(),
        catalog.retention_days,
        cancel.clone(),
    )));

    let state = AppState {
        catalog: catalog.clone(),
        live: live.clone(),
        storage,
        logs: log_hub,
        alerts,
        rate_limiter: Arc::new(observust::http::TokenRateLimiter::new()),
        sse_limit: Arc::new(tokio::sync::Semaphore::new(catalog.max_sse_connections)),
        shutdown: cancel.clone(),
    };
    let app = router(state);
    let listener = TcpListener::bind(catalog.listen)
        .await
        .with_context(|| format!("mengikat server ke {}", catalog.listen))?;
    info!(
        address = %catalog.listen,
        services = catalog.services.len(),
        "server siap"
    );
    println!(
        "Observust berjalan di http://{} ({} service, {} sumber log)",
        catalog.listen,
        catalog.services.len(),
        catalog.sources.len()
    );

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal(cancel.clone()))
        .await
        .context("server HTTP berhenti")?;

    info!("menghentikan tugas");
    cancel.cancel();
    for task in tasks {
        if tokio::time::timeout(Duration::from_secs(5), task)
            .await
            .is_err()
        {
            error!("tugas tidak berhenti dalam 5 detik");
        }
    }
    history.shutdown().await;
    Ok(())
}

async fn retention_task(history: HistoryQueue, retention_days: u32, cancel: CancellationToken) {
    let mut interval = tokio::time::interval(Duration::from_secs(3600));
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = cancel.cancelled() => break,
            _ = interval.tick() => {
                let before = Utc::now().timestamp() - i64::from(retention_days) * 86400;
                history.submit(HistoryCmd::Prune { before });
            }
        }
    }
}

async fn shutdown_signal(cancel: CancellationToken) {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            error!(error = %error, "menunggu Ctrl+C gagal");
        }
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => error!(error = %error, "menunggu SIGTERM gagal"),
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    info!("sinyal berhenti diterima");
    cancel.cancel();
}

fn parse_args() -> Result<Args, String> {
    let mut command = Command::Run;
    let mut config = env::var("MONITOR_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(DEFAULT_CONFIG));
    let mut probe_http = false;
    let mut args = env::args().skip(1);
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "run" => command = Command::Run,
            "doctor" => command = Command::Doctor { probe_http },
            "token" => command = Command::Token(parse_token_args(&mut args, &mut config)?),
            "--probe-http" => probe_http = true,
            "--config" => {
                config = args
                    .next()
                    .map(PathBuf::from)
                    .ok_or("--config membutuhkan path")?;
            }
            "--help" | "-h" => command = Command::Help,
            "--version" | "-V" => command = Command::Version,
            other => return Err(format!("argumen tidak dikenal: {other}")),
        }
        if probe_http {
            command = Command::Doctor { probe_http };
        }
    }
    Ok(Args { command, config })
}

fn parse_token_args(
    args: &mut impl Iterator<Item = String>,
    config: &mut PathBuf,
) -> Result<TokenAction, String> {
    let action = args
        .next()
        .ok_or("token membutuhkan create, list, atau revoke")?;
    match action.as_str() {
        "list" => Ok(TokenAction::List),
        "revoke" => {
            let mut id = None;
            while let Some(argument) = args.next() {
                match argument.as_str() {
                    "--id" => {
                        id = Some(
                            args.next()
                                .ok_or("--id membutuhkan angka")?
                                .parse::<i64>()
                                .map_err(|_| "--id harus berupa angka")?,
                        );
                    }
                    "--config" => {
                        *config = args
                            .next()
                            .map(PathBuf::from)
                            .ok_or("--config membutuhkan path")?;
                    }
                    other => return Err(format!("argumen token tidak dikenal: {other}")),
                }
            }
            id.map(|id| TokenAction::Revoke { id })
                .ok_or_else(|| "token revoke membutuhkan --id".to_string())
        }
        "create" => {
            let mut project_id = None;
            let mut environment = "default".to_string();
            let mut service_id = None;
            let mut name = None;
            while let Some(argument) = args.next() {
                match argument.as_str() {
                    "--project" => project_id = args.next(),
                    "--environment" => {
                        environment = args.next().ok_or("--environment membutuhkan nilai")?
                    }
                    "--service" => service_id = args.next(),
                    "--name" => name = args.next(),
                    "--config" => {
                        *config = args
                            .next()
                            .map(PathBuf::from)
                            .ok_or("--config membutuhkan path")?;
                    }
                    other => return Err(format!("argumen token tidak dikenal: {other}")),
                }
            }
            let project_id = project_id.ok_or("token create membutuhkan --project")?;
            let service_id = service_id.ok_or("token create membutuhkan --service")?;
            Ok(TokenAction::Create {
                project_id,
                environment,
                service_id: service_id.clone(),
                name: name.unwrap_or(service_id),
            })
        }
        other => Err(format!("aksi token tidak dikenal: {other}")),
    }
}

fn init_tracing() {
    let filter = EnvFilter::try_from_env("MONITOR_LOG")
        .unwrap_or_else(|_| EnvFilter::new("observust=info,tower_http=warn"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .init();
}

fn print_help() {
    println!(
        "Observust {}\n\
         \n\
         Pemakaian:\n\
           observust [run] [--config PATH]\n\
           observust doctor [--probe-http] [--config PATH]\n\
           observust token create --project ID --service ID [--environment ENV] [--name NAMA] [--config PATH]\n\
           observust token list [--config PATH]\n\
           observust token revoke --id ID [--config PATH]\n\
         \n\
         Opsi:\n\
           --config PATH   File TOML (default: MONITOR_CONFIG atau {DEFAULT_CONFIG})\n\
           --probe-http    Doctor menjalankan satu probe per target HTTP\n\
           -h, --help      Tampilkan bantuan\n\
           -V, --version   Tampilkan versi",
        env!("CARGO_PKG_VERSION")
    );
}
