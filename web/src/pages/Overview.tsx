import { useEffect, useMemo, useState } from "react";
import { useNavigate } from "@tanstack/react-router";
import { metrics } from "../api";
import { HealthBadge, ProcessBadge } from "../components/Badge";
import { Chart } from "../components/Chart";
import { formatDateTime, formatLatency, formatPercent } from "../format";
import { scopedServices, useApp } from "../state";
import type { MetricSeries, ServiceView } from "../types";

type RangeKey = "live" | "1h" | "24h" | "7d";
const RANGE_SECONDS: Record<Exclude<RangeKey, "live">, number> = {
  "1h": 3600,
  "24h": 86400,
  "7d": 604800,
};

const COLORS = {
  cpu: "#2f6fed",
  memory: "#8b5cf6",
  disk: "#d97706",
  rx: "#0f9f6e",
  tx: "#e05d38",
};

export function OverviewPage() {
  const { snapshot, scope, openLogs } = useApp();
  const navigate = useNavigate();
  const [range, setRange] = useState<RangeKey>("live");
  const [history, setHistory] = useState<Record<string, MetricSeries>>({});
  const [historyError, setHistoryError] = useState<string | null>(null);
  const services = useMemo(() => scopedServices(snapshot, scope), [snapshot, scope]);

  useEffect(() => {
    if (range === "live") return;
    let active = true;
    const to = Math.floor(Date.now() / 1000);
    const from = to - RANGE_SECONDS[range];
    const names = ["cpu", "memory", "disk", "network_rx", "network_tx"];
    setHistoryError(null);
    Promise.all(names.map((name) => metrics(name, from, to, "total", 600)))
      .then((series) => {
        if (!active) return;
        const next: Record<string, MetricSeries> = {};
        for (const item of series) next[item.metric] = item;
        setHistory(next);
      })
      .catch((cause: unknown) => {
        if (active) setHistoryError(cause instanceof Error ? cause.message : "Gagal memuat histori");
      });
    return () => {
      active = false;
    };
  }, [range]);

  const liveSamples = snapshot?.metric_buffer.samples ?? [];
  const liveMode = range === "live";

  const cpu = useMemo(() => {
    if (liveMode) {
      return {
        timestamps: liveSamples.map((sample) => sample.at),
        values: liveSamples.map((sample) => sample.cpu_percent),
      };
    }
    const points = history.cpu?.points ?? [];
    return { timestamps: points.map((point) => point.at), values: points.map((point) => point.value) };
  }, [history.cpu, liveMode, liveSamples]);

  const memory = useMemo(() => {
    if (liveMode) {
      return {
        timestamps: liveSamples.map((sample) => sample.at),
        values: liveSamples.map((sample) => sample.memory_used_percent),
      };
    }
    const points = history.memory?.points ?? [];
    return { timestamps: points.map((point) => point.at), values: points.map((point) => point.value) };
  }, [history.memory, liveMode, liveSamples]);

  const disk = useMemo(() => {
    if (liveMode) {
      return {
        timestamps: liveSamples.map((sample) => sample.at),
        values: liveSamples.map((sample) => sample.disk_used_percent),
      };
    }
    const points = history.disk?.points ?? [];
    return { timestamps: points.map((point) => point.at), values: points.map((point) => point.value) };
  }, [history.disk, liveMode, liveSamples]);

  const network = useMemo(() => {
    if (liveMode) {
      return {
        timestamps: liveSamples.map((sample) => sample.at),
        rx: liveSamples.map((sample) =>
          sample.net_rx_bytes_per_sec === null ? null : sample.net_rx_bytes_per_sec / 1048576,
        ),
        tx: liveSamples.map((sample) =>
          sample.net_tx_bytes_per_sec === null ? null : sample.net_tx_bytes_per_sec / 1048576,
        ),
      };
    }
    const merged = new Map<string, { rx: number | null; tx: number | null }>();
    for (const point of history.network_rx?.points ?? []) {
      merged.set(point.at, { rx: point.value / 1048576, tx: null });
    }
    for (const point of history.network_tx?.points ?? []) {
      const current = merged.get(point.at) ?? { rx: null, tx: null };
      merged.set(point.at, { ...current, tx: point.value / 1048576 });
    }
    const entries = [...merged.entries()].sort(([a], [b]) => a.localeCompare(b));
    return {
      timestamps: entries.map(([at]) => at),
      rx: entries.map(([, value]) => value.rx),
      tx: entries.map(([, value]) => value.tx),
    };
  }, [history.network_rx, history.network_tx, liveMode, liveSamples]);

  const attention = services.filter(
    (service) =>
      service.check?.status === "down" ||
      service.check?.stale ||
      service.process.status === "stopped",
  );
  const downCount = services.filter(
    (service) => service.check?.status === "down" || service.process.status === "stopped",
  ).length;
  const maxDisk = Math.max(0, ...(snapshot?.host.disks.map((item) => item.used_percent) ?? [0]));
  const lastSample = liveSamples[liveSamples.length - 1];
  const netRx = lastSample?.net_rx_bytes_per_sec ?? null;
  const netTx = lastSample?.net_tx_bytes_per_sec ?? null;

  function goToLogs(service: ServiceView, at: string | null) {
    const source = service.log_sources.find((item) => item.available) ?? service.log_sources[0];
    if (!source) return;
    const center = at ? Math.floor(new Date(at).getTime() / 1000) : Math.floor(Date.now() / 1000);
    openLogs({
      sourceId: source.source_id,
      serviceId: service.service_id,
      from: center - 300,
      to: center + 300,
      label: `${service.name} · ${formatDateTime(at)}`,
    });
    void navigate({ to: "/logs" });
  }

  return (
    <section>
      <div className="page-heading">
        <div>
          <h1>Ringkasan</h1>
          <p>Layanan mana yang perlu saya periksa sekarang?</p>
        </div>
        <fieldset className="range-picker">
          <legend className="sr-only">Rentang grafik</legend>
          {(["live", "1h", "24h", "7d"] as RangeKey[]).map((item) => (
            <button
              key={item}
              type="button"
              className={`button button--range ${range === item ? "button--active" : ""}`}
              onClick={() => setRange(item)}
              aria-pressed={range === item}
            >
              {item === "live" ? "Live 5 mnt" : item}
            </button>
          ))}
        </fieldset>
      </div>

      <div className="stat-grid">
        <div className="stat-card">
          <span className="stat-label">CPU</span>
          <strong>{formatPercent(snapshot?.host.cpu_percent)}</strong>
          <small>sampling 1 detik</small>
        </div>
        <div className="stat-card">
          <span className="stat-label">RAM</span>
          <strong>{formatPercent(snapshot?.host.memory?.used_percent)}</strong>
          <small>{snapshot?.host.memory ? `${(snapshot.host.memory.total_bytes / 1073741824).toFixed(1)} GiB total` : "—"}</small>
        </div>
        <div className="stat-card">
          <span className="stat-label">Disk tertinggi</span>
          <strong>{formatPercent(maxDisk)}</strong>
          <small>{snapshot?.host.disks.length ?? 0} mount dipantau</small>
        </div>
        <div className="stat-card">
          <span className="stat-label">Jaringan</span>
          <strong>{netRx === null ? "—" : `${(netRx / 1048576).toFixed(2)} MiB/s`}</strong>
          <small>keluar {netTx === null ? "—" : `${(netTx / 1048576).toFixed(2)} MiB/s`}</small>
        </div>
        <div className="stat-card">
          <span className="stat-label">Layanan</span>
          <strong>{services.length}</strong>
          <small className={downCount > 0 ? "danger-text" : ""}>{downCount} perlu perhatian</small>
        </div>
      </div>

      {historyError && <div className="alert alert--error" role="alert">{historyError}</div>}

      <section className="panel">
        <div className="panel-heading">
          <h2>Perlu perhatian</h2>
          <span className="muted">{attention.length} temuan aktif</span>
        </div>
        {attention.length === 0 ? (
          <p className="empty-state">Tidak ada layanan yang perlu perhatian saat ini.</p>
        ) : (
          <ul className="attention-list">
            {attention.map((service) => {
              const reason =
                service.check?.status === "down"
                  ? service.check.reason
                  : service.check?.stale
                    ? "Hasil check sudah kedaluwarsa"
                    : service.process.reason ?? "Proses berhenti";
              return (
                <li key={`${service.project_id}/${service.environment}/${service.service_id}`}>
                  <div>
                    <strong>{service.name}</strong>
                    <span className="muted">
                      {service.project_id} · {service.environment}
                    </span>
                    <p>{reason}</p>
                  </div>
                  <div className="attention-meta">
                    <HealthBadge status={service.check?.status ?? "unknown"} stale={service.check?.stale} />
                    <ProcessBadge status={service.process.status} />
                    <button
                      type="button"
                      className="button"
                      disabled={service.log_sources.length === 0}
                      onClick={() => goToLogs(service, service.check?.last_checked_at ?? null)}
                    >
                      Lihat log
                    </button>
                  </div>
                </li>
              );
            })}
          </ul>
        )}
      </section>

      <div className="chart-grid">
        <Chart
          title="CPU host"
          timestamps={cpu.timestamps}
          series={[{ label: "CPU", color: COLORS.cpu, values: cpu.values, suffix: "%" }]}
          min={0}
          max={100}
        />
        <Chart
          title="RAM terpakai"
          timestamps={memory.timestamps}
          series={[{ label: "RAM", color: COLORS.memory, values: memory.values, suffix: "%" }]}
          min={0}
          max={100}
        />
        <Chart
          title="Disk terpakai (tertinggi)"
          timestamps={disk.timestamps}
          series={[{ label: "Disk", color: COLORS.disk, values: disk.values, suffix: "%" }]}
          min={0}
          max={100}
        />
        <Chart
          title="Jaringan (MiB/s)"
          timestamps={network.timestamps}
          series={[
            { label: "Masuk", color: COLORS.rx, values: network.rx, suffix: " MiB/s" },
            { label: "Keluar", color: COLORS.tx, values: network.tx, suffix: " MiB/s" },
          ]}
        />
      </div>

      <p className="muted small">
        Snapshot terakhir {formatDateTime(snapshot?.host.last_sample_at ?? null)} · latensi check
        terakhir {formatLatency(services[0]?.check?.latency_ms)}. Grafik live memakai buffer 5 menit;
        rentang lain membaca histori 30 detik.
      </p>
    </section>
  );
}
