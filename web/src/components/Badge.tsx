import type { HealthStatus, ProcessStatus } from "../types";
import { statusLabel } from "../state";

export function HealthBadge({
  status,
  stale = false,
}: {
  status: HealthStatus;
  stale?: boolean;
}) {
  const label = stale && status !== "unknown" ? `${statusLabel(status)} · kedaluwarsa` : statusLabel(status);
  return <span className={`badge badge--${stale ? "stale" : status}`}>{label}</span>;
}

export function ProcessBadge({ status }: { status: ProcessStatus }) {
  const label =
    status === "running" ? "Berjalan" : status === "stopped" ? "Berhenti" : "Tidak diketahui";
  return <span className={`badge badge--${status}`}>{label}</span>;
}
