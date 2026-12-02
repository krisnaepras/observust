import { useEffect, useMemo, useRef, useState } from "react";
import { queryLogs } from "../api";
import { formatDateTime } from "../format";
import { scopedServices, useApp } from "../state";
import type { LogEntry, LogLevel, LogQueryResponse, LogSourceView, ServiceView } from "../types";

type RangeKey = "15m" | "1h" | "24h";
const RANGE_SECONDS: Record<RangeKey, number> = { "15m": 900, "1h": 3600, "24h": 86400 };
const LEVELS: LogLevel[] = ["error", "warn", "info", "debug", "trace"];

interface SourceChoice {
  service: ServiceView;
  source: LogSourceView;
}

interface CustomRange {
  from: number;
  to: number;
  label: string;
}

function matches(entry: LogEntry, keyword: string, level: LogLevel | null): boolean {
  if (level && entry.level !== level) return false;
  return !keyword || entry.message.toLowerCase().includes(keyword.toLowerCase());
}

function LogDetail({
  entry,
  onClose,
  trigger,
}: {
  entry: LogEntry;
  onClose: () => void;
  trigger: HTMLElement | null;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const element = dialog.current;
    element?.showModal();
    return () => {
      element?.close();
      trigger?.focus();
    };
  }, [trigger]);

  return (
    <dialog
      ref={dialog}
      className="log-dialog"
      aria-labelledby="log-detail-title"
      onClose={onClose}
      onClick={(event) => {
        if (event.target === dialog.current) dialog.current?.close();
      }}
      onKeyDown={(event) => {
        if (event.key === "Escape") dialog.current?.close();
      }}
    >
      <h2 id="log-detail-title">Detail log</h2>
      <dl className="meta-list">
        <div>
          <dt>Waktu</dt>
          <dd>{formatDateTime(entry.at)}</dd>
        </div>
        <div>
          <dt>Level</dt>
          <dd>{entry.level}</dd>
        </div>
        <div>
          <dt>Sumber</dt>
          <dd className="mono">{entry.source_id}</dd>
        </div>
        <div>
          <dt>Instance</dt>
          <dd className="mono">{entry.instance ?? "—"}</dd>
        </div>
      </dl>
      <pre className="log-full">{entry.message}</pre>
      <button type="button" className="button" onClick={() => dialog.current?.close()}>
        Tutup
      </button>
    </dialog>
  );
}

export function LogsPage() {
  const {
    snapshot,
    scope,
    logs,
    setLogSourceId,
    logIntent,
    clearLogIntent,
    streamStatus,
  } = useApp();

  const sources = useMemo<SourceChoice[]>(
    () =>
      scopedServices(snapshot, scope).flatMap((service) =>
        service.log_sources.map((source) => ({ service, source })),
      ),
    [snapshot, scope],
  );
  const sourcesRef = useRef(sources);
  sourcesRef.current = sources;

  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [mode, setMode] = useState<"history" | "live">("history");
  const [keyword, setKeyword] = useState("");
  const [level, setLevel] = useState<LogLevel | "">("");
  const [submitted, setSubmitted] = useState<{ keyword: string; level: LogLevel | null }>({
    keyword: "",
    level: null,
  });
  const [range, setRange] = useState<RangeKey>("1h");
  const [customRange, setCustomRange] = useState<CustomRange | null>(null);
  const [result, setResult] = useState<LogQueryResponse | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [pausedAt, setPausedAt] = useState<number | null>(null);
  const [detail, setDetail] = useState<LogEntry | null>(null);
  const triggerRef = useRef<HTMLElement | null>(null);
  const listRef = useRef<HTMLDivElement>(null);

  const selected = sources.find((choice) => choice.source.source_id === selectedId) ?? null;

  useEffect(() => {
    if (!logIntent) return;
    setSelectedId(logIntent.sourceId);
    setMode("history");
    setCustomRange({ from: logIntent.from, to: logIntent.to, label: logIntent.label });
    setKeyword("");
    setLevel("");
    setSubmitted({ keyword: "", level: null });
    clearLogIntent();
  }, [logIntent, clearLogIntent]);

  useEffect(() => {
    if (mode === "live" && selectedId) setLogSourceId(selectedId);
    if (mode === "history") setLogSourceId(null);
    setPausedAt(null);
  }, [mode, selectedId, setLogSourceId]);

  useEffect(() => () => setLogSourceId(null), [setLogSourceId]);

  useEffect(() => {
    if (selectedId && !sources.some((choice) => choice.source.source_id === selectedId)) {
      setSelectedId(null);
    }
  }, [selectedId, sources]);

  useEffect(() => {
    if (mode !== "history" || !selectedId) return;
    const choice = sourcesRef.current.find((item) => item.source.source_id === selectedId);
    if (!choice) return;
    let active = true;
    const to = customRange?.to ?? Math.floor(Date.now() / 1000);
    const from = customRange?.from ?? to - RANGE_SECONDS[range];
    setLoading(true);
    setError(null);
    queryLogs({
      project_id: choice.service.project_id,
      environment: choice.service.environment,
      service_id: choice.service.service_id,
      source_id: choice.source.source_id,
      from,
      to,
      keyword: submitted.keyword,
      level: submitted.level,
      cursor: null,
      limit: 100,
    })
      .then((response) => {
        if (active) setResult(response);
      })
      .catch((cause: unknown) => {
        if (active) setError(cause instanceof Error ? cause.message : "Pencarian gagal");
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [mode, selectedId, range, customRange, submitted]);

  const filteredLive = useMemo(
    () => logs.filter((entry) => matches(entry, submitted.keyword, submitted.level)),
    [logs, submitted],
  );
  const visibleLive = pausedAt === null ? filteredLive : filteredLive.slice(0, pausedAt);
  const newLines = pausedAt === null ? 0 : filteredLive.length - pausedAt;

  useEffect(() => {
    if (mode === "live" && pausedAt === null && filteredLive.length > 0 && listRef.current) {
      listRef.current.scrollTop = listRef.current.scrollHeight;
    }
  }, [filteredLive.length, mode, pausedAt]);

  function submitSearch(event: React.FormEvent) {
    event.preventDefault();
    const nextLevel = level === "" ? null : level;
    setSubmitted({ keyword: keyword.trim(), level: nextLevel });
    setCustomRange(null);
  }

  function loadMore() {
    if (!result?.next_cursor || !selected) return;
    const to = customRange?.to ?? Math.floor(Date.now() / 1000);
    const from = customRange?.from ?? to - RANGE_SECONDS[range];
    setLoading(true);
    queryLogs({
      project_id: selected.service.project_id,
      environment: selected.service.environment,
      service_id: selected.service.service_id,
      source_id: selected.source.source_id,
      from,
      to,
      keyword: submitted.keyword,
      level: submitted.level,
      cursor: result.next_cursor,
      limit: 100,
    })
      .then((response) => {
        setResult((current) => {
          if (!current) return response;
          const seen = new Set(current.entries.map((entry) => entry.id));
          return {
            ...response,
            entries: [
              ...current.entries,
              ...response.entries.filter((entry) => !seen.has(entry.id)),
            ],
          };
        });
      })
      .catch((cause: unknown) => setError(cause instanceof Error ? cause.message : "Gagal memuat halaman"))
      .finally(() => setLoading(false));
  }

  function openDetail(entry: LogEntry, element: HTMLElement) {
    triggerRef.current = element;
    setDetail(entry);
  }

  const activeList = mode === "history" ? result?.entries ?? [] : visibleLive;

  return (
    <section>
      <div className="page-heading">
        <div>
          <h1>Logs</h1>
          <p>Baris mana yang membantu menjelaskan kejadian?</p>
        </div>
        <span className="muted">{sources.length} sumber log dalam scope</span>
      </div>

      {customRange && (
        <div className="alert alert--info">
          Rentang kejadian: {formatDateTime(new Date(customRange.from * 1000).toISOString())} —{" "}
          {formatDateTime(new Date(customRange.to * 1000).toISOString())}{" "}
          <span className="muted">({customRange.label})</span>
          <button type="button" className="button button--quiet" onClick={() => setCustomRange(null)}>
            Kembali ke rentang
          </button>
        </div>
      )}

      <form className="log-toolbar" onSubmit={submitSearch}>
        <label>
          <span>Layanan dan sumber</span>
          <select
            value={selectedId ?? ""}
            onChange={(event) => {
              setSelectedId(event.target.value || null);
              setResult(null);
            }}
          >
            <option value="">Pilih sumber log…</option>
            {sources.map((choice) => (
              <option key={choice.source.source_id} value={choice.source.source_id}>
                {choice.service.project_id}/{choice.service.environment} · {choice.service.name} ·{" "}
                {choice.source.source_id} ({choice.source.kind})
              </option>
            ))}
          </select>
        </label>

        <fieldset className="mode-toggle">
          <legend className="sr-only">Mode log</legend>
          <button
            type="button"
            className={`button ${mode === "history" ? "button--active" : ""}`}
            aria-pressed={mode === "history"}
            onClick={() => setMode("history")}
          >
            Riwayat
          </button>
          <button
            type="button"
            className={`button ${mode === "live" ? "button--active" : ""}`}
            aria-pressed={mode === "live"}
            onClick={() => setMode("live")}
          >
            Live Tail
          </button>
        </fieldset>

        <label>
          <span>Kata kunci</span>
          <input
            type="search"
            value={keyword}
            onChange={(event) => setKeyword(event.target.value)}
            placeholder="literal, mis. timeout"
          />
        </label>

        <label>
          <span>Level</span>
          <select value={level} onChange={(event) => setLevel(event.target.value as LogLevel | "")}>
            <option value="">Semua</option>
            {LEVELS.map((item) => (
              <option key={item} value={item}>
                {item}
              </option>
            ))}
          </select>
        </label>

        {mode === "history" && (
          <label>
            <span>Rentang</span>
            <select
              value={range}
              onChange={(event) => {
                setRange(event.target.value as RangeKey);
                setCustomRange(null);
              }}
            >
              <option value="15m">15 menit</option>
              <option value="1h">1 jam</option>
              <option value="24h">24 jam</option>
            </select>
          </label>
        )}

        <button type="submit" className="button button--primary" disabled={!selectedId || loading}>
          {mode === "history" ? "Cari" : "Terapkan filter"}
        </button>
      </form>

      {error && <div className="alert alert--error" role="alert">{error}</div>}
      {!selectedId ? (
        <p className="empty-state">Pilih sumber log untuk mulai. Sumber berasal dari konfigurasi layanan.</p>
      ) : mode === "history" ? (
        <>
          <div className="result-meta">
            <span>{result ? `${result.entries.length} baris` : "Belum ada hasil"}</span>
            {result?.scanned !== undefined && <span className="muted">{result.scanned} baris dipindai</span>}
            {result?.partial && (
              <span className="badge badge--stale">
                Hasil parsial{result.reason ? ` · ${result.reason}` : ""}
              </span>
            )}
            {loading && <span className="muted">Memuat…</span>}
          </div>
          <LogTable entries={activeList} onOpen={openDetail} />
          {result?.next_cursor && (
            <button type="button" className="button button--load" disabled={loading} onClick={loadMore}>
              Muat 100 hasil berikutnya
            </button>
          )}
          {result && result.entries.length === 0 && !loading && (
            <p className="empty-state">
              Tidak ada hasil. Coba ubah rentang, hapus filter, atau periksa retensi sumber.
            </p>
          )}
        </>
      ) : (
        <>
          <div className="live-toolbar">
            <span className="result-meta">
              {streamStatus === "live" ? "Live" : "Menyambung ulang"} · {filteredLive.length} baris
              {pausedAt !== null && newLines > 0 ? ` · ${newLines} baris baru` : ""}
            </span>
            {pausedAt === null ? (
              <button type="button" className="button" onClick={() => setPausedAt(filteredLive.length)}>
                Jeda
              </button>
            ) : (
              <button type="button" className="button" onClick={() => setPausedAt(null)}>
                Lanjutkan
              </button>
            )}
            <button
              type="button"
              className="button button--quiet"
              onClick={() => {
                setPausedAt(null);
                requestAnimationFrame(() => {
                  if (listRef.current) listRef.current.scrollTop = listRef.current.scrollHeight;
                });
              }}
            >
              Ke log terbaru
            </button>
          </div>
          <div ref={listRef} className="live-log-list" onScroll={(event) => {
            const element = event.currentTarget;
            if (pausedAt === null && element.scrollHeight - element.scrollTop - element.clientHeight > 80) {
              setPausedAt(filteredLive.length);
            }
          }}>
            {visibleLive.length === 0 ? (
              <p className="empty-state">{streamStatus === "live" ? "Menunggu baris baru…" : "Menyambung ke sumber…"}</p>
            ) : (
              visibleLive.map((entry) => (
                <button
                  key={entry.id}
                  type="button"
                  className="live-log-line"
                  onClick={(event) => openDetail(entry, event.currentTarget)}
                >
                  <span className="mono">{formatDateTime(entry.at)}</span>
                  <span className={`log-level log-level--${entry.level}`}>{entry.level}</span>
                  <span className="mono muted">{entry.instance ?? entry.source_id}</span>
                  <span className="live-message">{entry.message}</span>
                </button>
              ))
            )}
          </div>
        </>
      )}

      {detail && (
        <LogDetail
          entry={detail}
          trigger={triggerRef.current}
          onClose={() => {
            setDetail(null);
            triggerRef.current = null;
          }}
        />
      )}
    </section>
  );
}

function LogTable({
  entries,
  onOpen,
}: {
  entries: LogEntry[];
  onOpen: (entry: LogEntry, element: HTMLElement) => void;
}) {
  if (entries.length === 0) return null;
  return (
    <div className="table-wrap">
      <table className="data-table log-table">
        <caption className="sr-only">Hasil pencarian log</caption>
        <thead>
          <tr>
            <th scope="col">Waktu</th>
            <th scope="col">Level</th>
            <th scope="col">Instance</th>
            <th scope="col">Pesan</th>
          </tr>
        </thead>
        <tbody>
          {entries.map((entry) => (
            <tr key={entry.id}>
              <td className="mono nowrap">{formatDateTime(entry.at)}</td>
              <td>
                <span className={`log-level log-level--${entry.level}`}>{entry.level}</span>
              </td>
              <td className="mono">{entry.instance ?? "—"}</td>
              <td>
                <button
                  type="button"
                  className="log-message"
                  onClick={(event) => onOpen(entry, event.currentTarget)}
                >
                  {entry.message}
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
