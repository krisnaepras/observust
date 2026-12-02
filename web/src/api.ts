import type {
  CheckHistory,
  Issue,
  IssueDetail,
  LogQueryRequest,
  LogQueryResponse,
  MetricSeries,
  Snapshot,
} from "./types";

export class ApiError extends Error {
  status: number;

  constructor(status: number, message: string) {
    super(message);
    this.status = status;
  }
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(path, {
    headers: init?.body ? { "Content-Type": "application/json" } : undefined,
    ...init,
  });
  if (!response.ok) {
    let message = `Permintaan gagal (${response.status})`;
    try {
      const body = (await response.json()) as { message?: string; error?: string };
      message = body.message ?? body.error ?? message;
    } catch {
      // Respons non-JSON tetap memakai pesan status.
    }
    throw new ApiError(response.status, message);
  }
  return (await response.json()) as T;
}

export function snapshot(): Promise<Snapshot> {
  return request<Snapshot>("/api/v1/snapshot");
}

export function metrics(
  metric: string,
  from: number,
  to: number,
  series = "total",
  maxPoints = 720,
): Promise<MetricSeries> {
  const query = new URLSearchParams({
    metric,
    series,
    from: String(from),
    to: String(to),
    max_points: String(maxPoints),
  });
  return request<MetricSeries>(`/api/v1/metrics?${query}`);
}

export function checkHistory(
  projectId: string,
  environment: string,
  serviceId: string,
  from: number,
  to: number,
): Promise<CheckHistory> {
  const query = new URLSearchParams({
    project_id: projectId,
    environment,
    from: String(from),
    to: String(to),
  });
  return request<CheckHistory>(
    `/api/v1/services/${encodeURIComponent(serviceId)}/checks?${query}`,
  );
}

export function issues(params: {
  projectId?: string | null;
  environment?: string | null;
  status?: "open" | "resolved" | "all";
  limit?: number;
}): Promise<Issue[]> {
  const query = new URLSearchParams();
  if (params.projectId) query.set("project_id", params.projectId);
  if (params.environment) query.set("environment", params.environment);
  if (params.status && params.status !== "all") query.set("status", params.status);
  query.set("limit", String(params.limit ?? 100));
  return request<{ issues: Issue[] }>(`/api/v1/errors/issues?${query}`).then(
    (body) => body.issues,
  );
}

export function issueDetail(id: number): Promise<IssueDetail> {
  return request<IssueDetail>(`/api/v1/errors/issues/${id}`);
}

export function resolveIssue(id: number): Promise<Issue> {
  return request<Issue>(`/api/v1/errors/issues/${id}/resolve`, { method: "POST" });
}

export function queryLogs(body: LogQueryRequest): Promise<LogQueryResponse> {
  return request<LogQueryResponse>("/api/v1/logs/query", {
    method: "POST",
    body: JSON.stringify(body),
  });
}
