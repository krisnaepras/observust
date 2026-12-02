import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { snapshot as fetchSnapshot } from "./api";
import type {
  HealthStatus,
  LogEntry,
  MetricPoint,
  Scope,
  ServiceView,
  Snapshot,
  StreamStatus,
} from "./types";

export interface LogIntent {
  sourceId: string;
  serviceId: string;
  from: number;
  to: number;
  label: string;
}

interface AppContextValue {
  snapshot: Snapshot | null;
  error: string | null;
  scope: Scope;
  setScope: (scope: Scope) => void;
  streamStatus: StreamStatus;
  streamMessage: string | null;
  errorRevision: number;
  logs: LogEntry[];
  logSourceId: string | null;
  setLogSourceId: (sourceId: string | null) => void;
  logIntent: LogIntent | null;
  openLogs: (intent: LogIntent) => void;
  clearLogIntent: () => void;
  refresh: () => void;
}

const AppContext = createContext<AppContextValue | null>(null);

const SCOPE_KEY = "observust.scope";

function readScope(): Scope {
  try {
    const raw = localStorage.getItem(SCOPE_KEY);
    if (!raw) return { projectId: null, environment: null };
    const parsed = JSON.parse(raw) as Partial<Scope>;
    return {
      projectId: typeof parsed.projectId === "string" ? parsed.projectId : null,
      environment: typeof parsed.environment === "string" ? parsed.environment : null,
    };
  } catch {
    return { projectId: null, environment: null };
  }
}

function mergeService(current: Snapshot, next: ServiceView): Snapshot {
  const services = current.services.map((service) =>
    service.project_id === next.project_id &&
    service.environment === next.environment &&
    service.service_id === next.service_id
      ? next
      : service,
  );
  return {
    ...current,
    revision: Math.max(current.revision, current.revision + 1),
    services,
  };
}

function appendPoint(current: Snapshot, point: MetricPoint): Snapshot {
  const samples = [...current.metric_buffer.samples, point].slice(-300);
  return {
    ...current,
    revision: current.revision + 1,
    host: {
      ...current.host,
      cpu_percent: point.cpu_percent,
      memory:
        current.host.memory && point.memory_used_percent !== null
          ? { ...current.host.memory, used_percent: point.memory_used_percent }
          : current.host.memory,
      last_sample_at: point.at,
      stale: false,
    },
    metric_buffer: { ...current.metric_buffer, samples },
  };
}

export function AppProvider({ children }: { children: ReactNode }) {
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [scope, setScopeState] = useState<Scope>(readScope);
  const [streamStatus, setStreamStatus] = useState<StreamStatus>("connecting");
  const [streamMessage, setStreamMessage] = useState<string | null>(null);
  const [errorRevision, setErrorRevision] = useState(0);
  const [logs, setLogs] = useState<LogEntry[]>([]);
  const [logSourceId, setLogSourceId] = useState<string | null>(null);
  const [logIntent, setLogIntent] = useState<LogIntent | null>(null);
  const [revision, setRevision] = useState(0);

  const setScope = useCallback((next: Scope) => {
    setScopeState(next);
    try {
      localStorage.setItem(SCOPE_KEY, JSON.stringify(next));
    } catch {
      // Penyimpanan lokal opsional.
    }
  }, []);

  const fetchLatest = useCallback(async () => {
    try {
      const next = await fetchSnapshot();
      setSnapshot(next);
      setError(null);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Gagal memuat snapshot");
    }
  }, []);

  useEffect(() => {
    void revision;
    void fetchLatest();
  }, [fetchLatest, revision]);

  useEffect(() => {
    setLogs([]);
    const query = logSourceId ? `?source_id=${encodeURIComponent(logSourceId)}` : "";
    const source = new EventSource(`/api/v1/events${query}`);

    source.addEventListener("open", () => {
      setStreamStatus("live");
      setStreamMessage(null);
      void fetchLatest();
    });
    source.addEventListener("error", () => {
      setStreamStatus("reconnecting");
    });
    source.addEventListener("snapshot", (event) => {
      const next = JSON.parse((event as MessageEvent<string>).data) as Snapshot;
      setSnapshot(next);
      setError(null);
    });
    source.addEventListener("metric_sample", (event) => {
      const point = JSON.parse((event as MessageEvent<string>).data) as MetricPoint;
      setSnapshot((current) => (current ? appendPoint(current, point) : current));
    });
    source.addEventListener("error_issue", () => {
      setErrorRevision((value) => value + 1);
    });
    source.addEventListener("service_state", (event) => {
      const service = JSON.parse((event as MessageEvent<string>).data) as ServiceView;
      setSnapshot((current) => (current ? mergeService(current, service) : current));
    });
    source.addEventListener("log_line", (event) => {
      const entry = JSON.parse((event as MessageEvent<string>).data) as LogEntry;
      setLogs((current) =>
        current.some((line) => line.id === entry.id)
          ? current
          : [...current, entry].slice(-1000),
      );
    });
    source.addEventListener("stream_state", (event) => {
      const state = JSON.parse((event as MessageEvent<string>).data) as {
        state: string;
        message: string | null;
      };
      setStreamMessage(state.message ?? state.state);
    });

    return () => source.close();
  }, [fetchLatest, logSourceId]);

  const refresh = useCallback(() => setRevision((value) => value + 1), []);
  const openLogs = useCallback((intent: LogIntent) => {
    setLogIntent(intent);
    setLogSourceId(intent.sourceId);
    setLogs([]);
  }, []);
  const clearLogIntent = useCallback(() => setLogIntent(null), []);

  const value = useMemo(
    () => ({
      snapshot,
      error,
      scope,
      setScope,
      streamStatus,
      streamMessage,
      errorRevision,
      logs,
      logSourceId,
      setLogSourceId,
      logIntent,
      openLogs,
      clearLogIntent,
      refresh,
    }),
    [
      snapshot,
      error,
      scope,
      setScope,
      streamStatus,
      streamMessage,
      errorRevision,
      logs,
      logSourceId,
      logIntent,
      openLogs,
      clearLogIntent,
      refresh,
    ],
  );

  return <AppContext.Provider value={value}>{children}</AppContext.Provider>;
}

export function useApp(): AppContextValue {
  const context = useContext(AppContext);
  if (!context) throw new Error("useApp harus dipakai di dalam AppProvider");
  return context;
}

export function statusLabel(status: HealthStatus): string {
  if (status === "up") return "Up";
  if (status === "down") return "Down";
  return "Tidak diketahui";
}

export function scopedServices(snapshot: Snapshot | null, scope: Scope): ServiceView[] {
  if (!snapshot) return [];
  return snapshot.services.filter(
    (service) =>
      (!scope.projectId || service.project_id === scope.projectId) &&
      (!scope.environment || service.environment === scope.environment),
  );
}
