import type { Breakdown, NoiseRow, TimingRow } from "../api/types";
import type { SummaryGrain } from "../api/client";
import { Segmented } from "./ui/segmented";

const GRAINS: { id: SummaryGrain; label: string }[] = [
  { id: "hour", label: "时" },
  { id: "day", label: "天" },
  { id: "week", label: "周" },
  { id: "month", label: "月" },
];

export function GrainSwitch({
  value,
  onChange,
}: {
  value: SummaryGrain;
  onChange: (value: SummaryGrain) => void;
}) {
  return <Segmented label="汇总粒度" value={value} onChange={onChange} options={GRAINS} size="compact" />;
}

function metric(value: number | null): string {
  if (value == null || Number.isNaN(value)) return "-";
  return Math.round(value).toString();
}

export function ProviderTable({ rows }: { rows: Breakdown[] }) {
  if (rows.length === 0) return null;
  return (
    <section className="flex flex-col gap-2">
      <h2 className="text-sm font-medium">按接口</h2>
      <ul className="divide-y rounded-lg border text-sm">
        {rows.map((row) => (
          <li key={row.key || "empty"} className="flex justify-between px-3 py-2">
            <span>{row.label || "（未标注）"}</span>
            <span className="text-muted-foreground">{row.total_tokens} token</span>
          </li>
        ))}
      </ul>
    </section>
  );
}

export function TimingTable({ rows }: { rows: TimingRow[] }) {
  if (rows.length === 0) return null;
  return (
    <section className="flex flex-col gap-2">
      <h2 className="text-sm font-medium">响应耗时</h2>
      <div className="overflow-x-auto rounded-lg border">
        <table className="w-full text-left text-sm">
          <thead className="text-xs text-muted-foreground">
            <tr>
              <th className="px-3 py-2">分组</th>
              <th className="px-3 py-2">首字均值</th>
              <th className="px-3 py-2">首字 P50</th>
              <th className="px-3 py-2">首字 P95</th>
              <th className="px-3 py-2">解码均值</th>
              <th className="px-3 py-2">解码 P50</th>
              <th className="px-3 py-2">解码 P95</th>
              <th className="px-3 py-2">速度均值</th>
              <th className="px-3 py-2">速度 P50</th>
              <th className="px-3 py-2">速度 P95</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => (
              <tr key={`${row.group_name}:${row.key}`} className="border-t">
                <td className="px-3 py-2">
                  {row.group_name === "provider" ? "接口" : "模型"} · {row.key || "（未标注）"}
                </td>
                <td className="px-3 py-2">{metric(row.ttft_mean)}</td>
                <td className="px-3 py-2">{metric(row.ttft_p50)}</td>
                <td className="px-3 py-2">{metric(row.ttft_p95)}</td>
                <td className="px-3 py-2">{metric(row.decode_mean)}</td>
                <td className="px-3 py-2">{metric(row.decode_p50)}</td>
                <td className="px-3 py-2">{metric(row.decode_p95)}</td>
                <td className="px-3 py-2">{metric(row.speed_mean)}</td>
                <td className="px-3 py-2">{metric(row.speed_p50)}</td>
                <td className="px-3 py-2">{metric(row.speed_p95)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  );
}

function noiseClass(value: string): string {
  if (value === "unused_injected") return "注入未调用";
  if (value === "on_disk_unused") return "白装";
  return value;
}

export function NoiseList({ rows }: { rows: NoiseRow[] }) {
  if (rows.length === 0) return null;
  return (
    <section className="flex flex-col gap-2">
      <h2 className="text-sm font-medium">上下文噪音</h2>
      <ul className="divide-y rounded-lg border text-sm">
        {rows.map((row) => (
          <li key={`${row.class}:${row.kind}:${row.label}`} className="flex justify-between px-3 py-2">
            <span>
              {noiseClass(row.class)} · {row.label}
            </span>
            <span className="text-muted-foreground">{row.sessions} 场</span>
          </li>
        ))}
      </ul>
    </section>
  );
}
