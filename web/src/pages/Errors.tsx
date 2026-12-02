import { useEffect, useMemo, useState } from "react";
import { useNavigate } from "@tanstack/react-router";
import { issueDetail, issues, resolveIssue } from "../api";
import { formatDateTime, formatTime } from "../format";
import { scopedServices, useApp } from "../state";
import type { ErrorEvent, Issue, IssueDetail } from "../types";

type StatusFilter = "open" | "resolved" | "all";

export function ErrorsPage() {
  const { snapshot, scope, errorRevision, openLogs } = useApp();
  const navigate = useNavigate();
  const [status, setStatus] = useState<StatusFilter>("open");
  const [list, setList] = useState<Issue[]>([]);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [detail, setDetail] = useState<IssueDetail | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const services = useMemo(() => scopedServices(snapshot, scope), [snapshot, scope]);

  useEffect(() => {
    void scope;
    setSelectedId(null);
    setDetail(null);
  }, [scope]);

  useEffect(() => {
    void errorRevision;
    let active = true;
    setLoading(true);
    setError(null);
    issues({
      projectId: scope.projectId,
      environment: scope.environment,
      status,
      limit: 200,
    })
      .then((next) => {
        if (active) setList(next);
      })
      .catch((cause: unknown) => {
        if (active) setError(cause instanceof Error ? cause.message : "Gagal memuat issue");
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [scope.projectId, scope.environment, status, errorRevision]);

  useEffect(() => {
    void errorRevision;
    if (selectedId === null) {
      setDetail(null);
      return;
    }
    let active = true;
    issueDetail(selectedId)
      .then((next) => {
        if (active) setDetail(next);
      })
      .catch((cause: unknown) => {
        if (active) setError(cause instanceof Error ? cause.message : "Gagal memuat detail");
      });
    return () => {
      active = false;
    };
  }, [selectedId, errorRevision]);

  const selectedService = detail
    ? services.find(
        (service) =>
          service.project_id === detail.project_id &&
          service.environment === detail.environment &&
          service.service_id === detail.service_id,
      )
    : null;
  const logSource = selectedService?.log_sources.find((source) => source.available)
    ?? selectedService?.log_sources[0]
    ?? null;

  async function resolve(id: number) {
    try {
      const updated = await resolveIssue(id);
      setList((current) => current.map((issue) => (issue.id === id ? updated : issue)));
      setDetail((current) => (current ? { ...current, ...updated } : current));
      if (status === "open") setList((current) => current.filter((issue) => issue.id !== id));
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Gagal menandai issue selesai");
    }
  }

  function goToLogs(issue: IssueDetail) {
    if (!logSource) return;
    const center = Math.floor(new Date(issue.last_seen).getTime() / 1000);
    openLogs({
      sourceId: logSource.source_id,
      serviceId: issue.service_id,
      from: center - 300,
      to: center + 300,
      label: `${issue.service_id} · ${formatDateTime(issue.last_seen)}`,
    });
    void navigate({ to: "/logs" });
  }

  return (
    <section>
      <div className="page-heading">
        <div>
          <h1>Errors</h1>
          <p>Error mana yang perlu ditangani, dan kapan terakhir muncul?</p>
        </div>
        <fieldset className="range-picker">
          <legend className="sr-only">Filter status issue</legend>
          {(["open", "resolved", "all"] as StatusFilter[]).map((value) => (
            <button
              key={value}
              type="button"
              className={`button button--range ${status === value ? "button--active" : ""}`}
              aria-pressed={status === value}
              onClick={() => setStatus(value)}
            >
              {value === "open" ? "Terbuka" : value === "resolved" ? "Selesai" : "Semua"}
            </button>
          ))}
        </fieldset>
      </div>

      {error && <div className="alert alert--error" role="alert">{error}</div>}
      {loading && <p className="muted">Memuat issue…</p>}

      <div className="errors-layout">
        <div className="issue-panel">
          {list.length === 0 && !loading ? (
            <div className="empty-state">
              <p>Belum ada issue pada filter ini.</p>
              <p className="small">
                Kirim error dari backend dengan{" "}
                <code>observust token create --project ... --service ...</code>.
              </p>
            </div>
          ) : (
            <ul className="issue-list" aria-label="Daftar issue">
              {list.map((issue) => (
                <li key={issue.id}>
                  <button
                    type="button"
                    className={`issue-card ${selectedId === issue.id ? "issue-card--active" : ""}`}
                    onClick={() => setSelectedId(issue.id)}
                  >
                    <span className={`issue-status issue-status--${issue.status}`}>
                      {issue.status === "open" ? "Terbuka" : "Selesai"}
                    </span>
                    <strong>{issue.error_type}</strong>
                    <span className="muted block">
                      {issue.project_id} · {issue.environment} · {issue.service_id}
                    </span>
                    <span className="issue-preview">{issue.last_message}</span>
                    <span className="issue-meta">
                      {issue.event_count} kejadian · terakhir {formatTime(issue.last_seen)}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>

        <div className="issue-detail-panel">
          {!detail ? (
            <p className="empty-state">Pilih issue untuk melihat stack trace dan konteksnya.</p>
          ) : (
            <article className="panel detail-panel issue-detail">
              <div className="panel-heading">
                <div>
                  <span className={`issue-status issue-status--${detail.status}`}>
                    {detail.status === "open" ? "Terbuka" : "Selesai"}
                  </span>
                  <h2>{detail.error_type}</h2>
                  <span className="muted">
                    {detail.project_id} · {detail.environment} · {detail.service_id}
                  </span>
                </div>
                <div className="issue-actions">
                  {detail.status === "open" && (
                    <button type="button" className="button" onClick={() => void resolve(detail.id)}>
                      Tandai selesai
                    </button>
                  )}
                  <button
                    type="button"
                    className="button"
                    disabled={!logSource}
                    onClick={() => goToLogs(detail)}
                  >
                    Lihat log
                  </button>
                </div>
              </div>

              <dl className="meta-list issue-summary">
                <div>
                  <dt>Kejadian</dt>
                  <dd>{detail.event_count}</dd>
                </div>
                <div>
                  <dt>Pertama terlihat</dt>
                  <dd>{formatDateTime(detail.first_seen)}</dd>
                </div>
                <div>
                  <dt>Terakhir terlihat</dt>
                  <dd>{formatDateTime(detail.last_seen)}</dd>
                </div>
                <div>
                  <dt>Release terakhir</dt>
                  <dd className="mono">{detail.last_release ?? "—"}</dd>
                </div>
                <div>
                  <dt>Trace ID</dt>
                  <dd className="mono break">{detail.last_trace_id ?? "—"}</dd>
                </div>
                <div>
                  <dt>Request ID</dt>
                  <dd className="mono break">{detail.last_request_id ?? "—"}</dd>
                </div>
              </dl>

              <p className="muted small">
                {logSource
                  ? "Log lokal tersedia untuk service ini."
                  : "Service ini tidak memiliki sumber log di host Observust; gunakan stack trace dan konteks error."}
              </p>

              <h3>Kejadian terbaru</h3>
              <div className="event-list">
                {detail.events.map((event, index) => (
                  <EventBlock key={event.id} event={event} defaultOpen={index === 0} />
                ))}
              </div>
            </article>
          )}
        </div>
      </div>
    </section>
  );
}

function EventBlock({ event, defaultOpen }: { event: ErrorEvent; defaultOpen: boolean }) {
  return (
    <details className="event-block" open={defaultOpen}>
      <summary>
        <span className="mono">{formatTime(event.occurred_at)}</span>{" "}
        <span>{event.message}</span>
      </summary>
      <p className="mono small">{event.event_id}</p>
      {event.stacktrace && <pre className="stacktrace">{event.stacktrace}</pre>}
      {event.context != null && (
        <>
          <h4>Context</h4>
          <pre className="stacktrace">{JSON.stringify(event.context, null, 2)}</pre>
        </>
      )}
      {event.breadcrumbs != null && (
        <>
          <h4>Breadcrumbs</h4>
          <pre className="stacktrace">{JSON.stringify(event.breadcrumbs, null, 2)}</pre>
        </>
      )}
    </details>
  );
}
