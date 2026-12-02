use std::{path::Path, time::Duration};

use anyhow::{Context, Result, bail};
use tokio::process::Command;

use crate::{
    checks::client,
    config::{Catalog, LogSelector, redact_url},
    logs::{container_matches, docker_client, list_containers},
    storage::Storage,
};

const COMMAND_TIMEOUT: Duration = Duration::from_secs(4);

pub async fn run(catalog: &Catalog, probe_http: bool) -> Result<bool> {
    let mut healthy = true;
    println!("Monitoring Rust doctor");
    println!("host        : {}", catalog.host_id);
    println!(
        "listen      : {} (loopback: {})",
        catalog.listen,
        catalog.listen.ip().is_loopback()
    );
    println!("database    : {}", catalog.database_path.display());
    println!("SQLite      : {}", Storage::sqlite_version());
    println!(
        "retensi     : {} hari, {} service",
        catalog.retention_days,
        catalog.services.len()
    );

    if !catalog.listen.ip().is_loopback() {
        println!(
            "peringatan  : listen bukan loopback; pastikan reverse proxy, HTTPS, dan autentikasi operator."
        );
    }

    match check_data_directory(&catalog.database_path) {
        Ok(()) => println!("data        : direktori dapat ditulis"),
        Err(error) => {
            healthy = false;
            println!("data        : GAGAL — {error}");
        }
    }

    let docker = docker_client().await.ok();
    let docker_ready = if let Some(docker) = &docker {
        match docker.ping().await {
            Ok(_) => {
                println!("Docker      : tersedia");
                true
            }
            Err(error) => {
                println!("Docker      : tidak tersedia — {error}");
                false
            }
        }
    } else {
        println!("Docker      : tidak tersedia — socket/konteks tidak dapat dihubungi");
        false
    };
    let containers = if docker_ready {
        match docker.as_ref() {
            Some(docker) => list_containers(docker).await.unwrap_or_default(),
            None => Vec::new(),
        }
    } else {
        Vec::new()
    };

    for service in &catalog.services {
        println!();
        println!(
            "== {} ({}/{}/{})",
            service.name, service.key.project_id, service.key.environment, service.key.service_id
        );
        if let Some(check) = &service.check {
            println!(
                "   check  : {} ({}s, timeout {}s)",
                redact_url(&check.url),
                check.interval.as_secs(),
                check.timeout.as_secs()
            );
            if probe_http {
                match probe(check).await {
                    Ok(message) => println!("   probe  : {message}"),
                    Err(message) => println!("   probe  : peringatan — {message}"),
                }
            }
        }
        for source in &service.log_sources {
            describe_source(source, docker_ready, &containers).await;
        }
    }

    println!();
    if healthy {
        println!("Hasil: konfigurasi inti valid. Peringatan di atas tidak menghentikan startup.");
    } else {
        println!("Hasil: ada masalah inti yang harus diperbaiki sebelum startup.");
    }
    Ok(healthy)
}

fn check_data_directory(database_path: &Path) -> Result<()> {
    let directory = database_path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(directory)
        .with_context(|| format!("membuat direktori {}", directory.display()))?;
    let probe = directory.join(".monitoring-rust-doctor");
    std::fs::write(&probe, b"ok").context("menulis uji ke direktori data")?;
    std::fs::remove_file(&probe).context("menghapus uji direktori data")?;
    Ok(())
}

async fn describe_source(
    source: &crate::config::LogSourceSpec,
    docker_ready: bool,
    containers: &[bollard::models::ContainerSummary],
) {
    match &source.selector {
        LogSelector::JournalUnit(unit) => {
            println!("   log    : journal unit {unit} ({})", source.source_id);
            match command_output("journalctl", &["-n", "0", "-u", unit]).await {
                Ok(_) => println!("            journald dapat dibaca"),
                Err(error) => println!("            peringatan — {error}"),
            }
            match command_output("systemctl", &["show", "-p", "ActiveState", "--value", unit]).await
            {
                Ok(state) => println!("            proses: {}", state.trim()),
                Err(error) => println!("            peringatan proses — {error}"),
            }
        }
        LogSelector::JournalContainer(container) => {
            println!(
                "   log    : journal container {container} ({})",
                source.source_id
            );
            let filter = format!("CONTAINER_NAME={container}");
            match command_output("journalctl", &["-n", "0", &filter]).await {
                Ok(_) => println!("            journald dapat dibaca"),
                Err(error) => println!("            peringatan — {error}"),
            }
        }
        LogSelector::DockerContainer(_) | LogSelector::DockerCompose { .. } => {
            let name = match &source.selector {
                LogSelector::DockerContainer(name) => name.clone(),
                LogSelector::DockerCompose { project, service } => {
                    format!("compose {project}/{service}")
                }
                _ => unreachable!(),
            };
            println!("   log    : Docker {name} ({})", source.source_id);
            if !docker_ready {
                println!("            peringatan — Docker Engine tidak tersedia");
            } else {
                let matched = containers
                    .iter()
                    .filter(|container| container_matches(container, &source.selector))
                    .count();
                if matched == 0 {
                    println!("            peringatan — container tidak ditemukan");
                } else {
                    println!("            container ditemukan: {matched}");
                }
            }
        }
    }
}

async fn probe(check: &crate::config::CheckSpec) -> Result<String> {
    let client = client().context("membuat HTTP client")?;
    let started = std::time::Instant::now();
    let response = client
        .get(check.url.clone())
        .timeout(check.timeout)
        .send()
        .await
        .with_context(|| format!("probe {} gagal", redact_url(&check.url)))?;
    Ok(format!(
        "HTTP {} dalam {:.0} ms",
        response.status().as_u16(),
        started.elapsed().as_secs_f64() * 1000.0
    ))
}

async fn command_output(program: &str, args: &[&str]) -> Result<String> {
    let mut command = Command::new(program);
    command.args(args);
    let output = tokio::time::timeout(COMMAND_TIMEOUT, command.output())
        .await
        .map_err(|_| anyhow::anyhow!("{program} melewati batas waktu"))?
        .with_context(|| format!("menjalankan {program}"))?;
    if !output.status.success() {
        bail!(
            "{program} keluar dengan kode {}: {}",
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stderr)
                .lines()
                .next()
                .unwrap_or("tanpa pesan")
                .trim()
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
