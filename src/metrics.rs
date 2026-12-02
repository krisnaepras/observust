use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use chrono::Utc;
use sysinfo::{Disks, Networks, System};
use tokio::time::MissedTickBehavior;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

use crate::{
    live::LiveState,
    model::{DiskView, MemoryView, MetricBucket, MetricPoint, NetworkView},
    storage::{HistoryCmd, HistoryQueue},
};

pub struct HostSample {
    pub point: MetricPoint,
    pub memory: Option<MemoryView>,
    pub disks: Vec<DiskView>,
    pub networks: Vec<NetworkView>,
}

pub struct MetricsCollector {
    system: System,
    disks: Disks,
    networks: Networks,
    previous_net: HashMap<String, (u64, u64)>,
    previous_at: Option<Instant>,
    ticks: u64,
    cpu_ready: bool,
}

impl MetricsCollector {
    pub fn new() -> Result<Self> {
        let mut system = System::new().context("inisialisasi sysinfo")?;
        system.refresh_cpu_usage();
        system.refresh_memory();
        Ok(Self {
            system,
            disks: Disks::new_with_refreshed_list().context("membaca daftar disk")?,
            networks: Networks::new_with_refreshed_list().context("membaca daftar network")?,
            previous_net: HashMap::new(),
            previous_at: None,
            ticks: 0,
            cpu_ready: false,
        })
    }

    pub fn sample(&mut self) -> HostSample {
        let now = Instant::now();
        self.system.refresh_cpu_usage();
        self.system.refresh_memory();
        self.networks.refresh(true);
        if self.ticks.is_multiple_of(30) {
            self.disks.refresh(true);
        }
        self.ticks += 1;

        let cpu_percent = if self.cpu_ready {
            Some(f64::from(self.system.global_cpu_usage()))
        } else {
            self.cpu_ready = true;
            None
        };
        let total = self.system.total_memory();
        let available = self.system.available_memory();
        let memory = (total > 0).then(|| MemoryView {
            total_bytes: total,
            available_bytes: available,
            used_percent: percentage(total.saturating_sub(available), total),
        });

        let disks: Vec<DiskView> = self
            .disks
            .iter()
            .filter(|disk| disk.total_space() > 0)
            .map(|disk| {
                let total = disk.total_space();
                let available = disk.available_space();
                DiskView {
                    mount: disk.mount_point().display().to_string(),
                    total_bytes: total,
                    available_bytes: available,
                    used_percent: percentage(total.saturating_sub(available), total),
                }
            })
            .collect();

        let elapsed = self
            .previous_at
            .map(|at| now.duration_since(at).as_secs_f64())
            .filter(|value| *value > 0.0);
        let mut networks = Vec::new();
        let mut rx_total = 0.0;
        let mut tx_total = 0.0;
        for (name, network) in &self.networks {
            let name = name.to_string_lossy().into_owned();
            let received = network.total_received();
            let transmitted = network.total_transmitted();
            let (rx, tx) = match (self.previous_net.get(&name), elapsed) {
                (Some((previous_rx, previous_tx)), Some(seconds)) => (
                    received.saturating_sub(*previous_rx) as f64 / seconds,
                    transmitted.saturating_sub(*previous_tx) as f64 / seconds,
                ),
                _ => (0.0, 0.0),
            };
            self.previous_net
                .insert(name.clone(), (received, transmitted));
            rx_total += rx;
            tx_total += tx;
            networks.push(NetworkView {
                interface: name,
                rx_bytes_per_sec: rx,
                tx_bytes_per_sec: tx,
            });
        }
        self.previous_at = Some(now);

        HostSample {
            point: MetricPoint {
                at: Utc::now(),
                cpu_percent,
                memory_used_percent: memory.as_ref().map(|memory| memory.used_percent),
                disk_used_percent: disks.iter().map(|disk| disk.used_percent).reduce(f64::max),
                net_rx_bytes_per_sec: Some(rx_total),
                net_tx_bytes_per_sec: Some(tx_total),
            },
            memory,
            disks,
            networks,
        }
    }
}

fn percentage(used: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        used as f64 / total as f64 * 100.0
    }
}

#[derive(Default)]
pub struct BucketAggregator {
    buckets: HashMap<(String, String, i64), (u64, f64, f64)>,
    last_flush: Option<Instant>,
}

impl BucketAggregator {
    pub fn record(&mut self, point: &MetricPoint) {
        let helpers = [
            ("cpu", point.cpu_percent),
            ("memory", point.memory_used_percent),
            ("disk", point.disk_used_percent),
            ("network_rx", point.net_rx_bytes_per_sec),
            ("network_tx", point.net_tx_bytes_per_sec),
        ];
        let bucket_start = point.at.timestamp() - point.at.timestamp().rem_euclid(30);
        for (metric, value) in helpers {
            let Some(value) = value else { continue };
            let entry = self
                .buckets
                .entry((metric.into(), "total".into(), bucket_start))
                .or_insert((0, value, value));
            entry.0 += 1;
            entry.1 = value;
            entry.2 = entry.2.max(value);
        }
    }

    pub fn should_flush(&self) -> bool {
        self.last_flush
            .map(|at| at.elapsed() >= Duration::from_secs(30))
            .unwrap_or(true)
    }

    pub fn flush(&mut self, host_id: &str) -> Vec<MetricBucket> {
        self.last_flush = Some(Instant::now());
        self.buckets
            .drain()
            .map(
                |((metric, series, bucket_start), (count, last_value, max_value))| MetricBucket {
                    host_id: host_id.into(),
                    metric,
                    series,
                    bucket_start,
                    sample_count: count,
                    last_value,
                    max_value,
                },
            )
            .collect()
    }
}

pub async fn run_collector(
    live: std::sync::Arc<LiveState>,
    history: HistoryQueue,
    host_id: String,
    cancel: CancellationToken,
) {
    let mut collector = match MetricsCollector::new() {
        Ok(collector) => collector,
        Err(cause) => {
            warn!(error = %cause, "kolektor host gagal dimulai");
            return;
        }
    };
    let mut aggregator = BucketAggregator::default();
    let mut interval = tokio::time::interval(Duration::from_secs(1));
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = cancel.cancelled() => break,
            _ = interval.tick() => {
                let sample = collector.sample();
                aggregator.record(&sample.point);
                live.push_sample(sample);
                if aggregator.should_flush() {
                    let buckets = aggregator.flush(&host_id);
                    if !buckets.is_empty() {
                        history.submit(HistoryCmd::Metrics(buckets));
                    }
                }
            }
        }
    }
    let buckets = aggregator.flush(&host_id);
    if !buckets.is_empty() {
        history.submit(HistoryCmd::Metrics(buckets));
    }
    info!("kolektor host berhenti");
}

pub fn report_history_gap() {}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn aggregates_thirty_second_bucket() {
        let mut aggregator = BucketAggregator::default();
        for second in [0, 10, 19] {
            let point = MetricPoint {
                at: chrono::Utc.timestamp_opt(100 + second, 0).unwrap(),
                cpu_percent: Some(10.0 + second as f64),
                memory_used_percent: Some(50.0),
                disk_used_percent: None,
                net_rx_bytes_per_sec: Some(100.0),
                net_tx_bytes_per_sec: Some(20.0),
            };
            aggregator.record(&point);
        }
        let buckets = aggregator.flush("host");
        let cpu = buckets
            .iter()
            .find(|bucket| bucket.metric == "cpu")
            .unwrap();
        assert_eq!(cpu.bucket_start, 90);
        assert_eq!(cpu.sample_count, 3);
        assert_eq!(cpu.last_value, 29.0);
        assert_eq!(cpu.max_value, 29.0);
    }
}
