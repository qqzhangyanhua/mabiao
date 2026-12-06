import type { CSSProperties } from "react";
import type { ExportTable } from "../lib/exportRows";
import { formatCompact, formatTokens, projectLabel } from "../lib/format";
import type { ApplicationAnalyticsDto } from "../types";
import { EmptyState } from "./EmptyState";
import { ExportButton } from "./ExportButton";
import { SourceLabel } from "./SourceIcon";
import { displayedTokens } from "../lib/tokenDisplayBasis";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";
import { t } from "../i18n/index";

export function ApplicationProjectMatrixSection({
  data,
  matrixExport,
}: {
  data: ApplicationAnalyticsDto;
  matrixExport: ExportTable;
}) {
  const basis = useTokenDisplayBasis();
  const cellValue = (row: ApplicationAnalyticsDto["projects"][number], source: string) => {
    const values = basis === "without_cache" ? (row.non_cache_values ?? row.values) : row.values;
    return values[source] ?? 0;
  };
  const maxProjectCell = Math.max(
    0,
    ...data.projects.flatMap((row) =>
      data.by_application.map((application) => cellValue(row, application.source)),
    ),
  );

  return (
    <section className="panel">
      <div className="panel-head">
        <div>
          <h2>{t("来源 × 项目交叉统计")}</h2>
          <p className="panel-note">
            {t("行按项目总 Token 排序，颜色越深表示该来源在项目中的消耗越高。")}</p>
        </div>
        <ExportButton
          filename={t("来源项目交叉")}
          headers={matrixExport.headers}
          rows={matrixExport.rows}
        />
      </div>
      <div className="table-scroll cross-table-wrap">
        <table className="cross-table">
          <thead>
            <tr>
              <th className="sticky-col">{t("项目")}</th>
              {data.by_application.map((application) => (
                <th key={application.source}>
                  <SourceLabel
                    source={application.source}
                    fallback={application.application}
                    size={14}
                  />
                </th>
              ))}
              <th>{t("总计")}</th>
            </tr>
          </thead>
          <tbody>
            {data.projects.map((row) => (
              <tr key={row.project}>
                <td className="sticky-col" title={row.project}>
                  {projectLabel(row.project)}
                </td>
                {data.by_application.map((application) => {
                  const value = cellValue(row, application.source);
                  const intensity = maxProjectCell > 0 ? value / maxProjectCell : 0;
                  return (
                    <td
                      key={application.source}
                      className={value > 0 ? "matrix-cell active" : "matrix-cell"}
                      style={{ "--matrix-alpha": 0.08 + intensity * 0.44 } as CSSProperties}
                      title={`${row.project} · ${application.application}: ${formatTokens(value)} Token`}
                    >
                      {value > 0 ? formatCompact(value) : "—"}
                    </td>
                  );
                })}
                <td>
                  <strong>{formatCompact(displayedTokens(row, basis))}</strong>
                </td>
              </tr>
            ))}
            {data.projects.length === 0 ? (
              <tr>
                <td colSpan={data.by_application.length + 2} className="analytics-empty">
                  <EmptyState icon="project" title={t("暂无项目交叉数据")} />
                </td>
              </tr>
            ) : null}
          </tbody>
        </table>
      </div>
    </section>
  );
}
