import type { SessionListItem } from "../api/types";
import { useI18n } from "../i18n/provider";
import { formatDateTime, formatTokensPerSecond, formatTtft } from "../lib/format";
import { useHref } from "../view";
import { SourceBadge } from "./SourceBadge";
import { Badge } from "./ui/badge";
import { numCellClass, tableClass, thClass, theadRowClass, trClass } from "./ui/table";

export function SessionTable({ sessions }: { sessions: SessionListItem[] }) {
  const href = useHref();
  const { m, locale } = useI18n();
  const s = m.sessions;
  if (sessions.length === 0) {
    return <p className="py-6 text-center text-sm text-muted-foreground">{s.tableEmpty}</p>;
  }
  return (
    <div className="overflow-x-auto">
      <table className={tableClass}>
        <caption className="sr-only">{s.caption}</caption>
        <thead>
          <tr className={theadRowClass}>
            <th scope="col" className={`py-1 ${thClass}`}>
              {s.titleCol}
            </th>
            <th scope="col" className={`py-1 ${thClass}`}>
              {s.source}
            </th>
            <th scope="col" className={`py-1 ${thClass}`}>
              {s.project}
            </th>
            <th scope="col" className={`py-1 ${thClass}`}>
              {s.model}
            </th>
            <th scope="col" className={`py-1 ${thClass}`}>
              {s.device}
            </th>
            <th scope="col" className={`py-1 ${thClass}`}>
              {s.ended}
            </th>
            <th scope="col" className={`py-1 ${numCellClass} ${thClass}`}>
              {s.events}
            </th>
            <th scope="col" className={`py-1 ${numCellClass} ${thClass}`} title={s.timingHint}>
              {s.speed}
            </th>
            <th scope="col" className={`py-1 ${numCellClass} ${thClass}`} title={s.timingHint}>
              {s.ttft}
            </th>
          </tr>
        </thead>
        <tbody>
          {sessions.map((s) => (
            <tr key={s.id} className={trClass}>
              <td className="max-w-72 truncate py-1.5 pr-2" title={s.title}>
                <a
                  href={href({ page: "session", sessionId: s.id })}
                  className="text-primary hover:underline"
                >
                  {s.title || m.common.untitled}
                </a>
                {s.generated_by_work_notes && (
                  <Badge variant="secondary" className="ml-2">
                    {m.common.generated}
                  </Badge>
                )}
              </td>
              <td className="py-1.5 pr-2">
                <SourceBadge source={s.source} />
              </td>
              <td className="max-w-40 truncate py-1.5 pr-2" title={s.project}>
                {s.project_name ?? s.project}
              </td>
              <td className="max-w-40 truncate py-1.5 pr-2" title={s.model}>
                {s.model}
              </td>
              <td className="py-1.5 pr-2">{s.device_name}</td>
              <td className="whitespace-nowrap py-1.5 pr-2 tabular-nums">{formatDateTime(s.ended_at, locale)}</td>
              <td className={`py-1.5 ${numCellClass}`}>{s.event_count}</td>
              <td className={`whitespace-nowrap py-1.5 ${numCellClass}`}>{formatTokensPerSecond(s.tokens_per_second)}</td>
              <td className={`whitespace-nowrap py-1.5 ${numCellClass}`}>{formatTtft(s.ttft_ms)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
