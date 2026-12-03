import { useMemo } from "react";
import type { DeviceView } from "../api/types";
import type { AsyncState } from "../hooks";
import { useI18n } from "../i18n/provider";
import { formatDateTime } from "../lib/format";
import { cn } from "../lib/cn";
import { ErrorNote, Loading } from "./Feedback";
import { panelClass } from "./ui/card";
import { tableClass, thClass, theadRowClass, trClass } from "./ui/table";

export function DeviceList({ devices }: { devices: AsyncState<DeviceView[]> }) {
  const { m, locale } = useI18n();
  const rows = useMemo(
    () =>
      [...(devices.data ?? [])].sort(
        (left, right) => Date.parse(right.last_seen_at) - Date.parse(left.last_seen_at),
      ),
    [devices.data],
  );
  return (
    <section className={cn(panelClass, "p-4")}>
      <h2 className="mb-3 text-sm font-medium">{m.devices.title}</h2>
      {devices.error ? (
        <ErrorNote error={devices.error} onRetry={devices.reload} />
      ) : devices.loading || !devices.data ? (
        <Loading />
      ) : rows.length === 0 ? (
        <p className="py-4 text-center text-sm text-muted-foreground">{m.devices.empty}</p>
      ) : (
        <div className="overflow-x-auto">
          <table className={tableClass}>
            <caption className="sr-only">{m.devices.caption}</caption>
            <thead>
              <tr className={theadRowClass}>
                <th scope="col" className={`px-3 py-2 ${thClass}`}>{m.devices.name}</th>
                <th scope="col" className={`px-3 py-2 ${thClass}`}>{m.devices.first}</th>
                <th scope="col" className={`px-3 py-2 ${thClass}`}>{m.devices.last}</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((device) => (
                <tr key={device.device_id} className={trClass}>
                  <th scope="row" className="px-3 py-2 text-left font-normal">{device.device_name}</th>
                  <td className="px-3 py-2 tabular-nums">{formatDateTime(device.first_seen_at, locale)}</td>
                  <td className="px-3 py-2 tabular-nums">{formatDateTime(device.last_seen_at, locale)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}
