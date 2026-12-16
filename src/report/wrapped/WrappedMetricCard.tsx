import type { WrappedMetricCard } from "../../lib/wrappedMetricCopy";
import type { WrappedReportTable } from "../../types";

function monthlyMixPercent(days: number): number {
  if (days <= 0) return 0;
  return Math.min(90, Math.max(20, Math.round((days / 31) * 88)));
}

export function ReportTable({ table }: { table: WrappedReportTable }) {
  return (
    <table
      className="wc-report-table"
      aria-label={table.title}
      data-monthly={table.monthlyActivity}
    >
      {table.monthlyActivity && (
        <colgroup>
          <col style={{ width: "26%" }} />
          <col span={12} />
          <col style={{ width: "14%" }} />
        </colgroup>
      )}
      <thead>
        <tr>
          {table.columns.map((column) => (
            <th key={column} scope="col">
              {column}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {table.rows.map(([label, ...values], rowIndex) => {
          const isPeakRow = table.highlightRowIndex === rowIndex;
          const barRatio = table.barRatios?.[rowIndex];
          const trend = table.changeTrends?.[rowIndex] ?? null;

          return (
            <tr key={rowIndex} className={isPeakRow ? "is-peak-row" : undefined}>
              <th scope="row">{label}</th>
              {values.map((value, index) => {
                const isLast = index === values.length - 1;
                if (table.monthlyActivity && index < 12 && value) {
                  const days = Number(value);
                  const mix = monthlyMixPercent(days);
                  return (
                    <td key={table.columns[index + 1]}>
                      <span
                        className={days > 0 ? "wc-month-value" : "wc-month-value is-zero"}
                        style={
                          days > 0
                            ? {
                                backgroundColor: `color-mix(in srgb, var(--wc-accent) ${mix}%, transparent)`,
                              }
                            : undefined
                        }
                      >
                        {days > 0 ? value : "·"}
                      </span>
                    </td>
                  );
                }
                if (index === 0 && barRatio !== undefined) {
                  return (
                    <td key={table.columns[index + 1]}>
                      <div className="wc-table-bar-cell">
                        <span>{value}</span>
                        <div className="wc-table-bar-track" aria-hidden="true">
                          <div
                            className={
                              isPeakRow ? "wc-table-bar-fill is-peak" : "wc-table-bar-fill"
                            }
                            style={{ width: `${Math.min(100, Math.max(0, barRatio))}%` }}
                          />
                        </div>
                      </div>
                    </td>
                  );
                }
                if (isLast && trend) {
                  return (
                    <td key={table.columns[index + 1]}>
                      <span className={`wc-delta-pill is-${trend}`}>{value}</span>
                    </td>
                  );
                }
                return <td key={table.columns[index + 1]}>{value}</td>;
              })}
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

export function MetricPanels({ card }: { card: WrappedMetricCard }) {
  return (
    <>
      {card.tables.map((table) => (
        <section key={table.title} className="wc-panel">
          <h3 className="wc-panel-title">{table.title}</h3>
          <ReportTable table={table} />
        </section>
      ))}
      {card.notes.length > 0 ? (
        <div className="wc-table-notes">
          {card.notes.map((note) => (
            <p key={note} className="wc-cursor-note wc-metric-note">
              {note}
            </p>
          ))}
        </div>
      ) : null}
    </>
  );
}
