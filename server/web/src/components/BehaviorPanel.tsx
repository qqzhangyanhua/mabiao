import type { AsyncState } from "../hooks";
import type { BehaviorReport } from "../api/types";
import { formatPercent, formatTokens } from "../lib/format";
import { cn } from "../lib/cn";
import { useI18n } from "../i18n/provider";
import { ErrorNote, Loading } from "./Feedback";
import { panelClass } from "./ui/card";
import { numCellClass, tableClass, thClass, theadRowClass, trClass } from "./ui/table";

export function BehaviorPanel({ report }: { report: AsyncState<BehaviorReport> }) {
  const { m } = useI18n();
  const b = m.behavior;
  return (
    <section className={cn(panelClass, "p-4")}>
      <h2 className="text-sm font-medium">{b.title}</h2>
      <p className="mt-1 text-xs text-muted-foreground">{b.hint}</p>
      {report.error ? (
        <ErrorNote error={report.error} onRetry={report.reload} />
      ) : report.loading || !report.data ? (
        <Loading />
      ) : (
        <>
          <dl className="mt-3 grid grid-cols-2 gap-3 sm:grid-cols-4">
            <Stat label={b.rate} value={report.data.failure_rate === null ? "—" : formatPercent(report.data.failure_rate)} />
            <Stat label={b.calls} value={formatTokens(report.data.tool_calls)} />
            <Stat label={b.failures} value={formatTokens(report.data.tool_failures)} />
            <Stat label={b.other} value={formatTokens(report.data.other_errors)} />
          </dl>
          {report.data.tools.length === 0 ? (
            <p className="py-4 text-center text-sm text-muted-foreground">{b.empty}</p>
          ) : (
            <div className="mt-3 overflow-x-auto">
              <table className={tableClass}>
                <caption className="sr-only">{b.caption}</caption>
                <thead>
                  <tr className={theadRowClass}>
                    <th scope="col" className={`px-3 py-2 ${thClass}`}>{b.tool}</th>
                    <th scope="col" className={`px-3 py-2 ${numCellClass} ${thClass}`}>{b.callCol}</th>
                    <th scope="col" className={`px-3 py-2 ${numCellClass} ${thClass}`}>{b.failCol}</th>
                  </tr>
                </thead>
                <tbody>
                  {report.data.tools.map((tool) => (
                    <tr key={tool.name} className={trClass}>
                      <th scope="row" className="px-3 py-2 text-left font-normal">{tool.name}</th>
                      <td className={`px-3 py-2 ${numCellClass}`}>{tool.calls}</td>
                      <td className={`px-3 py-2 ${numCellClass}`}>{tool.failures}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
              {report.data.tools_truncated && (
                <p className="mt-2 text-xs text-muted-foreground">{b.truncated}</p>
              )}
            </div>
          )}
        </>
      )}
    </section>
  );
}

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div>
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd className="text-lg font-medium tabular-nums">{value}</dd>
    </div>
  );
}
