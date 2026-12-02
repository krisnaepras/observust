import { Link, Outlet, createRootRoute } from "@tanstack/react-router";
import { useApp } from "./state";
import { formatTime } from "./format";

const TIMEZONE = Intl.DateTimeFormat().resolvedOptions().timeZone;

export function AppLayout() {
  const { snapshot, error, scope, setScope, streamStatus, streamMessage, refresh } = useApp();

  const scopes = new Map<string, { projectId: string; environment: string }>();
  for (const service of snapshot?.services ?? []) {
    scopes.set(`${service.project_id}\u0000${service.environment}`, {
      projectId: service.project_id,
      environment: service.environment,
    });
  }
  const scopeValue = scope.projectId ? `${scope.projectId}\u0000${scope.environment ?? ""}` : "";

  return (
    <>
      <header className="app-header">
        <div className="brand">
          <Link to="/" className="brand-link">
            <span className="brand-mark" aria-hidden="true" />
            <span>
              <strong>Observust</strong>
              <small>Host, layanan, dan log dalam satu dashboard</small>
            </span>
          </Link>
        </div>
        <nav className="nav" aria-label="Navigasi utama">
          <Link to="/" activeOptions={{ exact: true }} activeProps={{ className: "nav-link nav-link--active" }} className="nav-link">
            Ringkasan
          </Link>
          <Link to="/services" activeProps={{ className: "nav-link nav-link--active" }} className="nav-link">
            Layanan
          </Link>
          <Link to="/errors" activeProps={{ className: "nav-link nav-link--active" }} className="nav-link">
            Errors
          </Link>
          <Link to="/logs" activeProps={{ className: "nav-link nav-link--active" }} className="nav-link">
            Logs
          </Link>
        </nav>
        <div className="connection" role="status" aria-live="polite">
          <span className={`dot dot--${streamStatus}`} aria-hidden="true" />
          <span>
            {streamStatus === "live"
              ? "Live"
              : streamStatus === "connecting"
                ? "Menghubungkan"
                : "Menyambung ulang"}
          </span>
          {snapshot?.host.last_sample_at && (
            <small>data {formatTime(snapshot.host.last_sample_at)}</small>
          )}
        </div>
      </header>

      <div className="scope-bar">
        <label className="scope-field">
          <span>Scope</span>
          <select
            value={scopeValue}
            onChange={(event) => {
              const value = event.target.value;
              if (!value) {
                setScope({ projectId: null, environment: null });
                return;
              }
              const [projectId, environment] = value.split("\u0000");
              setScope({ projectId: projectId ?? null, environment: environment ?? null });
            }}
          >
            <option value="">Semua project</option>
            {[...scopes.values()].map((item) => (
              <option key={`${item.projectId}/${item.environment}`} value={`${item.projectId}\u0000${item.environment}`}>
                {item.projectId} · {item.environment}
              </option>
            ))}
          </select>
        </label>
        <div className="scope-meta">
          <span>Host <strong>{snapshot?.host.id ?? "—"}</strong></span>
          <span>Zona waktu <strong>{TIMEZONE}</strong></span>
          <span>Revisi <strong>{snapshot?.revision ?? 0}</strong></span>
          {snapshot?.host.stale && <span className="warn-text">Data host kedaluwarsa</span>}
          {streamMessage && <span className="warn-text">{streamMessage}</span>}
        </div>
        <button type="button" className="button button--quiet" onClick={refresh}>
          Muat ulang snapshot
        </button>
      </div>

      {error && (
        <div className="alert alert--error" role="alert">
          <strong>Gagal memuat data.</strong> {error}
        </div>
      )}

      <main id="main" className="content">
        <Outlet />
      </main>

      <footer className="app-footer">
        <span>Observust v0.2.0</span>
        <span>Data host disampling setiap detik. Histori mengikuti retensi yang dikonfigurasi.</span>
      </footer>
    </>
  );
}

export const rootRoute = createRootRoute({ component: AppLayout });
