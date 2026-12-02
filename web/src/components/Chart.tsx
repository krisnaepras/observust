import { useEffect, useMemo, useRef } from "react";
import uPlot from "uplot";
import "uplot/dist/uPlot.min.css";

export interface ChartSeries {
  label: string;
  color: string;
  values: (number | null)[];
  suffix?: string;
}

interface ChartProps {
  title: string;
  timestamps: string[];
  series: ChartSeries[];
  height?: number;
  min?: number;
  max?: number;
}

function toSeconds(iso: string): number {
  return Math.floor(new Date(iso).getTime() / 1000);
}

export function Chart({ title, timestamps, series, height = 220, min, max }: ChartProps) {
  const host = useRef<HTMLDivElement>(null);
  const plot = useRef<uPlot | null>(null);

  const summary = useMemo(
    () =>
      series.map((item) => {
        const values = item.values.filter((value): value is number => value !== null);
        if (values.length === 0) return `${item.label}: belum ada data`;
        const latest = values[values.length - 1] ?? 0;
        const peak = Math.max(...values);
        const suffix = item.suffix ?? "";
        return `${item.label}: terbaru ${latest.toFixed(1)}${suffix}, puncak ${peak.toFixed(1)}${suffix}`;
      }),
    [series],
  );

  const aligned = useMemo<uPlot.AlignedData>(() => {
    const x = timestamps.map(toSeconds);
    return [x, ...series.map((item) => item.values)] as uPlot.AlignedData;
  }, [series, timestamps]);

  const hasData = aligned[0].length > 0;
  const seriesKey = series.map((item) => `${item.label}:${item.color}`).join("|");

  // biome-ignore lint/correctness/useExhaustiveDependencies: chart dibuat sekali; data diperbarui lewat setData
  useEffect(() => {
    const element = host.current;
    if (!element || !hasData) return;
    const chart = new uPlot(
      {
        width: element.clientWidth,
        height,
        padding: [12, 12, 8, 8],
        legend: { show: true },
        cursor: { drag: { x: true, y: false } },
        scales: {
          x: { time: true },
          y: {
            auto: min === undefined && max === undefined,
            ...(min !== undefined ? { range: () => [min, max ?? 100] } : {}),
          },
        },
        axes: [
          {
            stroke: "#8a8f98",
            grid: { stroke: "rgba(128,128,128,0.16)" },
            ticks: { stroke: "rgba(128,128,128,0.28)" },
            font: "11px system-ui, sans-serif",
          },
          {
            stroke: "#8a8f98",
            grid: { stroke: "rgba(128,128,128,0.16)" },
            ticks: { stroke: "rgba(128,128,128,0.28)" },
            font: "11px system-ui, sans-serif",
            size: 44,
          },
        ],
        series: [
          {},
          ...series.map((item) => ({
            label: item.label,
            stroke: item.color,
            width: 2,
            points: { show: false },
            spanGaps: false,
          })),
        ],
      },
      aligned,
      element,
    );
    plot.current = chart;
    const observer = new ResizeObserver(() => {
      chart.setSize({ width: element.clientWidth, height });
    });
    observer.observe(element);
    return () => {
      observer.disconnect();
      plot.current = null;
      chart.destroy();
    };
  }, [hasData, height, max, min, seriesKey]);

  useEffect(() => {
    if (plot.current && hasData) plot.current.setData(aligned);
  }, [aligned, hasData]);

  return (
    <figure className="chart">
      <figcaption>
        <h3>{title}</h3>
        <p className="chart-summary">{summary.join(" · ")}</p>
      </figcaption>
      {aligned[0].length === 0 ? (
        <p className="empty-chart">Menunggu sampel pertama…</p>
      ) : (
        <div ref={host} className="chart-canvas" role="img" aria-label={summary.join(". ")} />
      )}
    </figure>
  );
}
