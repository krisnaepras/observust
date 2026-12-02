export type HealthStatus = "up" | "down" | "unknown";
export type ProcessStatus = "running" | "stopped" | "unknown";
export type LogLevel = "error" | "warn" | "info" | "debug" | "trace" | "unknown";
export type LogSourceKind = "journal" | "docker";

export interface MemoryView {
  total_bytes: number;
  available_bytes: number;
  used_percent: number;
}

export interface DiskView {
  mount: string;
  total_bytes: number;
  available_bytes: number;
  used_percent: number;
}

export interface NetworkView {
  interface: string;
  rx_bytes_per_sec: number;
  tx_bytes_per_sec: number;
}

export interface HostView {
  id: string;
  cpu_percent: number | null;
  memory: MemoryView | null;
  disks: DiskView[];
  networks: NetworkView[];
  last_sample_at: string | null;
  stale: boolean;
}

export interface CheckView {
  target_id: string;
  url: string;
  status: HealthStatus;
  consecutive_failures: number;
  last_checked_at: string | null;
  last_ok_at: string | null;
  latency_ms: number | null;
  reason: string;
  stale: boolean;
}

export interface ProcessInstanceView {
  name: string;
  kind: "docker" | "systemd";
  status: ProcessStatus;
  reason: string | null;
}

export interface ProcessView {
  status: ProcessStatus;
  instances: ProcessInstanceView[];
  updated_at: string | null;
  reason: string | null;
}

export interface LogSourceView {
  source_id: string;
  kind: LogSourceKind;
  available: boolean;
  reason: string | null;
}

export interface ServiceView {
  project_id: string;
  environment: string;
  service_id: string;
  name: string;
  check: CheckView | null;
  process: ProcessView;
  log_sources: LogSourceView[];
}

export interface MetricPoint {
  at: string;
  cpu_percent: number | null;
  memory_used_percent: number | null;
  disk_used_percent: number | null;
  net_rx_bytes_per_sec: number | null;
  net_tx_bytes_per_sec: number | null;
}

export interface MetricBuffer {
  step_seconds: number;
  samples: MetricPoint[];
}

export interface Snapshot {
  schema_version: number;
  revision: number;
  generated_at: string;
  host: HostView;
  services: ServiceView[];
  metric_buffer: MetricBuffer;
}

export interface MetricSeries {
  metric: string;
  series: string;
  points: { at: string; value: number }[];
  truncated: boolean;
}

export interface CheckHistory {
  service_id: string;
  target_id: string | null;
  results: {
    checked_at: string;
    ok: boolean;
    latency_ms: number | null;
    reason: string | null;
  }[];
  transitions: {
    from: HealthStatus;
    to: HealthStatus;
    reason: string;
    observed_at: string;
  }[];
}

export interface LogEntry {
  id: string;
  at: string;
  level: LogLevel;
  message: string;
  source_id: string;
  instance: string | null;
}

export interface LogQueryRequest {
  project_id: string;
  environment: string;
  service_id: string;
  source_id: string;
  from: number;
  to: number;
  keyword: string;
  level: LogLevel | null;
  cursor: string | null;
  limit: number;
}

export interface LogQueryResponse {
  entries: LogEntry[];
  next_cursor: string | null;
  partial: boolean;
  reason: string | null;
  scanned: number;
}

export interface Issue {
  id: number;
  project_id: string;
  environment: string;
  service_id: string;
  error_type: string;
  status: "open" | "resolved";
  event_count: number;
  first_seen: string;
  last_seen: string;
  last_message: string;
  last_release: string | null;
  last_trace_id: string | null;
  last_request_id: string | null;
}

export interface ErrorEvent {
  id: number;
  event_id: string;
  occurred_at: string;
  received_at: string;
  message: string;
  stacktrace: string | null;
  release: string | null;
  trace_id: string | null;
  request_id: string | null;
  context: unknown;
  breadcrumbs: unknown;
}

export interface IssueDetail extends Issue {
  events: ErrorEvent[];
}

export type Scope = {
  projectId: string | null;
  environment: string | null;
};

export type StreamStatus = "connecting" | "live" | "reconnecting";
