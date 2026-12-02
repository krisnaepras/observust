import { useEffect, useMemo, useState } from "react";
import { useNavigate } from "@tanstack/react-router";
import { checkHistory } from "../api";
import { HealthBadge, ProcessBadge } from "../components/Badge";
import { formatDateTime, formatLatency, formatTime } from "../format";
import { scopedServices, useApp } from "../state";
import type { CheckHistory, ServiceView } from "../types";

function priority(service: ServiceView): number {
  if (service.check?.status === "down" || service.process.status === "stopped") return 0;
  if (service.check?.stale) return 1;
  if (service.check?.status === "unknown" || service.process.status === "unknown") return 2;
  return 3;
}

export function ServicesPage() {
  const { snapshot, scope, openLogs } = useApp();
  const navigate = useNavigate();
  const services = useMemo(
    () => [...scopedServices(snapshot, scope)].sort((a, b) => priority(a) - priority(b)),
    [snapshot, scope],
  );
  const [selectedKey, setSelectedKey] = useState<string | null>(null);
  const [history, setHistory] = useState<CheckHistory | null>(null);
  const [historyError, setHistoryError] = useState<string | null>(null);

  const selected = services.find(
    (service) => `${service.project_id}/${service.environment}/${service.service_id}` === selectedKey,
  );

  useEffect(() => {
    if (!selected) {
      setHistory(null);
      return;
    }
    let active = true;
    const to = Math.floor(Date.now() / 1000);
    const from = to - 86400;
    setHistoryError(null);
    checkHistory(selected.project_id, selected.environment, selected.service_id, from, to)
      .then((result) => {
        if (active) setHistory(result);
      })
      .catch((cause: unknown) => {
        if (active) setHistoryError(cause instanceof Error ? cause.message : "Gagal memuat riwayat");
      });
    return () => {
      active = false;
    };
  }, [selected]);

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
          <h1>Layanan</h1>
          <p>Apa yang gagal dan bagaimana saya memeriksanya?</p>
        </div>
        <span className="muted">{services.length} layanan dalam scope</span>
      </div>

      {services.length === 0 ? (
        <p className="empty-state">Belum ada layanan pada scope ini. Periksa konfigurasi monitoring.</p>
      ) : (
        <div className="table-wrap">
          <table className="data-table">
            <caption className="sr-only">Daftar layanan dan status terbaru</caption>
            <thead>
              <tr>
                <th scope="col">Layanan</th>
                <th scope="col">HTTP</th>
                <th scope="col">Proses</th>
                <th scope="col">Latensi</th>
                <th scope="col">Terakhir dicek</th>
                <th scope="col">Tindakan</th>
              </tr>
            </thead>
            <tbody>
              {services.map((service) => {
                const key = `${service.project_id}/${service.environment}/${service.service_id}`;
                const isOpen = key === selectedKey;
                return (
                  <tr key={key} className={isOpen ? "row--selected" : undefined}>
                    <th scope="row">
                      <button
                        type="button"
                        className="link-button"
                        aria-expanded={isOpen}
                        onClick={() => setSelectedKey(isOpen ? null : key)}
                      >
                        {service.name}
                      </button>
                      <span className="muted block">
                        {service.project_id} · {service.environment} · {service.service_id}
                      </span>
                    </th>
                    <td>
                      {service.check ? (
                        <HealthBadge status={service.check.status} stale={service.check.stale} />
                      ) : (
                        <span className="muted">Tidak dikonfigurasi</span>
                      )}
                    </td>
                    <td>
                      <ProcessBadge status={service.process.status} />
                    </td>
                    <td>{formatLatency(service.check?.latency_ms)}</td>
                    <td>{formatTime(service.check?.last_checked_at ?? null)}</td>
                    <td>
                      <button
                        type="button"
                        className="button"
                        disabled={service.log_sources.length === 0}
                        onClick={() => goToLogs(service, service.check?.last_checked_at ?? null)}
                      >
                        Lihat log
                      </button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}

      {selected && (
        <section className="panel detail-panel" aria-labelledby="detail-title">
          <div className="panel-heading">
            <div>
              <h2 id="detail-title">{selected.name}</h2>
              <span className="muted">
                {selected.project_id} · {selected.environment} · {selected.service_id}
              </span>
            </div>
            <button type="button" className="button button--quiet" onClick={() => setSelectedKey(null)}>
              Tutup detail
            </button>
          </div>

          <div className="detail-grid">
            <div>
              <h3>Status</h3>
              <dl className="meta-list">
                <div>
                  <dt>HTTP</dt>
                  <dd>
                    {selected.check ? (
                      <>
                        <HealthBadge status={selected.check.status} stale={selected.check.stale} />
                        <span className="muted block">{selected.check.reason}</span>
                      </>
                    ) : (
                      "Tidak dikonfigurasi"
                    )}
                  </dd>
                </div>
                <div>
                  <dt>Proses</dt>
                  <dd>
                    <ProcessBadge status={selected.process.status} />
                    {selected.process.reason && <span className="muted block">{selected.process.reason}</span>}
                    {selected.process.instances.length > 0 && (
                      <ul className="instance-list">
                        {selected.process.instances.map((instance) => (
                          <li key={`${instance.kind}/${instance.name}`}>
                            <span className="mono">{instance.name}</span> · {instance.kind} ·{" "}
                            {instance.status === "running"
                              ? "berjalan"
                              : instance.status === "stopped"
                                ? "berhenti"
                                : "tidak diketahui"}
                          </li>
                        ))}
                      </ul>
                    )}
                  </dd>
                </div>
                <div>
                  <dt>Target check</dt>
                  <dd className="mono break">{selected.check?.url ?? "—"}</dd>
                </div>
                <div>
                  <dt>Terakhir dicek</dt>
                  <dd>{formatDateTime(selected.check?.last_checked_at ?? null)}</dd>
                </div>
              </dl>
            </div>

            <div>
              <h3>Sumber log</h3>
              {selected.log_sources.length === 0 ? (
                <p className="muted">Sumber log belum dikonfigurasi untuk layanan ini.</p>
              ) : (
                <ul className="source-list">
                  {selected.log_sources.map((source) => (
                    <li key={source.source_id}>
                      <span className="mono">{source.source_id}</span>
                      <span className={`badge badge--${source.available ? "up" : "down"}`}>
                        {source.available ? "Tersedia" : "Tidak tersedia"}
                      </span>
                      <span className="muted block">{source.kind}{source.reason ? ` · ${source.reason}` : ""}</span>
                    </li>
                  ))}
                </ul>
              )}
              <h3>Riwayat 24 jam</h3>
              {historyError && <p className="danger-text">{historyError}</p>}
              {!history ? (
                <p className="muted">Memuat riwayat…</p>
              ) : history.results.length === 0 && history.transitions.length === 0 ? (
                <p className="muted">Belum ada hasil check pada 24 jam terakhir.</p>
              ) : (
                <>
                  <p className="muted small">
                    {history.results.length} hasil check · {history.transitions.length} transisi status
                  </p>
                  <ol className="history-list">
                    {history.transitions.slice(0, 8).map((transition) => (
                      <li key={`${transition.observed_at}-${transition.from}-${transition.to}-${transition.reason}`}>
                        <span className="mono">{formatTime(transition.observed_at)}</span>{" "}
                        {transition.from} → <strong>{transition.to}</strong>{" "}
                        <span className="muted">{transition.reason}</span>
                      </li>
                    ))}
                  </ol>
                  <ol className="history-list">
                    {history.results.slice(0, 10).map((result) => (
                      <li key={`${result.checked_at}-${result.ok}-${result.reason ?? ""}`}>
                        <span className="mono">{formatTime(result.checked_at)}</span>{" "}
                        {result.ok ? "Up" : "Gagal"} · {formatLatency(result.latency_ms)}{" "}
                        <span className="muted">{result.reason}</span>
                      </li>
                    ))}
                  </ol>
                </>
              )}
            </div>
          </div>
        </section>
      )}
    </section>
  );
}
