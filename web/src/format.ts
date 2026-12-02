export function formatTime(iso: string | null, withDate = false): string {
  if (!iso) return "Belum ada";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "Tidak valid";
  return new Intl.DateTimeFormat("id-ID", {
    ...(withDate ? { dateStyle: "medium" as const } : {}),
    timeStyle: "medium",
  }).format(date);
}

export function formatDateTime(iso: string | null): string {
  return formatTime(iso, true);
}

export function formatBytes(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined || !Number.isFinite(bytes)) return "—";
  const units = ["B", "KiB", "MiB", "GiB", "TiB"];
  let value = bytes;
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index += 1;
  }
  return `${value.toFixed(value >= 100 || index === 0 ? 0 : 1)} ${units[index]}`;
}

export function formatRate(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined) return "—";
  return `${formatBytes(bytes)}/s`;
}

export function formatPercent(value: number | null | undefined): string {
  if (value === null || value === undefined) return "—";
  return `${value.toFixed(1)}%`;
}

export function formatLatency(value: number | null | undefined): string {
  if (value === null || value === undefined) return "—";
  if (value >= 1000) return `${(value / 1000).toFixed(2)} s`;
  return `${Math.round(value)} ms`;
}

export function formatCount(value: number): string {
  return new Intl.NumberFormat("id-ID").format(value);
}
