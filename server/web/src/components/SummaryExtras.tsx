import type { Breakdown, NoiseRow, TimingRow } from "../api/types";
import type { SummaryGrain } from "../api/client";
import { useI18n } from "../i18n/provider";
import { Segmented } from "./ui/segmented";

export function GrainSwitch({
  value,
  onChange,
}: {
  value: SummaryGrain;
  onChange: (value: SummaryGrain) => void;
}) {
  const { m } = useI18n();
  const grains: { id: SummaryGrain; label: string }[] = [
    { id: "hour", label: m.overview.hour },
    { id: "day", label: m.overview.day },
    { id: "week", label: m.overview.week },
    { id: "month", label: m.overview.month },
  ];
  return <Segmented label={m.overview.grain} value={value} onChange={onChange} options={grains} size="compact" />;
}

function metric(value: number | null): string {
  if (value == null || Number.isNaN(value)) return "-";
  return Math.round(value).toString();
}

export function ProviderTable({ rows }: { rows: Breakdown[] }) {
  const { m } = useI18n();
  if (rows.length === 0) return null;
  return (
    <section className="flex flex-col gap-2">
      <h2 className="text-sm font-medium">{m.overview.byProvider}</h2>
      <ul className="divide-y rounded-lg border text-sm">
        {rows.map((row) => (
          <li key={row.key || "empty"} className="flex justify-between px-3 py-2">
            <span>{row.label || m.common.unlabeled}</span>
            <span className="text-muted-foreground">{row.total_tokens} token</span>
          </li>
        ))}
      </ul>
    </section>
  );
}

export function TimingTable({ rows }: { rows: TimingRow[] }) {
  const { m } = useI18n();
  const o = m.overview;
  if (rows.length === 0) return null;
  return (
    <section className="flex flex-col gap-2">
      <h2 className="text-sm font-medium">{o.timing}</h2>
      <div className="overflow-x-auto rounded-lg border">
        <table className="w-full text-left text-sm">
          <thead className="text-xs text-muted-foreground">
            <tr>
              <th className="px-3 py-2">{o.group}</th>
              <th className="px-3 py-2">{o.ttftMean}</th>
              <th className="px-3 py-2">{o.ttftP50}</th>
              <th className="px-3 py-2">{o.ttftP95}</th>
              <th className="px-3 py-2">{o.decodeMean}</th>
              <th className="px-3 py-2">{o.decodeP50}</th>
              <th className="px-3 py-2">{o.decodeP95}</th>
              <th className="px-3 py-2">{o.speedMean}</th>
              <th className="px-3 py-2">{o.speedP50}</th>
              <th className="px-3 py-2">{o.speedP95}</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => (
              <tr key={`${row.group_name}:${row.key}`} className="border-t">
                <td className="px-3 py-2">
                  {row.group_name === "provider" ? o.provider : o.model} · {row.key || m.common.unlabeled}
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

export function NoiseList({ rows }: { rows: NoiseRow[] }) {
  const { m } = useI18n();
  if (rows.length === 0) return null;
  const noiseClass = (value: string) => {
    if (value === "unused_injected") return m.overview.unusedInjected;
    if (value === "on_disk_unused") return m.overview.onDiskUnused;
    return value;
  };
  return (
    <section className="flex flex-col gap-2">
      <h2 className="text-sm font-medium">{m.overview.noise}</h2>
      <ul className="divide-y rounded-lg border text-sm">
        {rows.map((row) => (
          <li key={`${row.class}:${row.kind}:${row.label}`} className="flex justify-between px-3 py-2">
            <span>
              {noiseClass(row.class)} · {row.label}
            </span>
            <span className="text-muted-foreground">{m.overview.noiseSessions(row.sessions)}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}
