import { useMemo, useState } from "react";
import { formatClock, formatTokens, relativeTime } from "../lib/format";
import { codeVolumeCommitTable } from "../lib/exportRows";
import type { CodeVolumeCommit } from "../types";
import { EmptyState } from "./EmptyState";
import { ExportButton } from "./ExportButton";
import { Pagination } from "./Pagination";
import { t } from "../i18n/index";

const PAGE_SIZE = 20;

function shortHash(hash: string): string {
  return hash.length > 10 ? hash.slice(0, 10) : hash;
}

export function CursorCodeVolumeTable({ commits }: { commits: CodeVolumeCommit[] }) {
  const [page, setPage] = useState(1);
  const pageCount = Math.max(1, Math.ceil(commits.length / PAGE_SIZE));
  const currentPage = Math.min(page, pageCount);
  const rows = useMemo(() => {
    const start = (currentPage - 1) * PAGE_SIZE;
    return commits.slice(start, start + PAGE_SIZE);
  }, [commits, currentPage]);
  const exportTable = codeVolumeCommitTable(commits);

  return (
    <section className="panel partition">
      <div className="panel-head">
        <h2>{t("提交明细")}</h2>
        <span className="muted">{t("共")} {commits.length} {t("个提交")}</span>
        <ExportButton
          filename={t("Cursor代码量提交")}
          headers={exportTable.headers}
          rows={exportTable.rows}
        />
      </div>
      <div className="table-scroll cursor-session-table-scroll">
        <table>
          <thead>
            <tr>
              <th>{t("提交")}</th>
              <th>{t("分支")}</th>
              <th>{t("说明")}</th>
              <th>{t("新增")}</th>
              <th>{t("删除")}</th>
              <th>AI</th>
              <th>Tab</th>
              <th>{t("时间")}</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => (
              <tr key={`${row.commit_hash}-${row.branch}-${row.scored_at}`}>
                <td title={row.commit_hash}>{shortHash(row.commit_hash)}</td>
                <td title={row.branch}>{row.branch || "—"}</td>
                <td title={row.commit_message}>{row.commit_message || "—"}</td>
                <td>{formatTokens(row.lines_added)}</td>
                <td>{formatTokens(row.lines_deleted)}</td>
                <td>{formatTokens(row.composer_lines_added)}</td>
                <td>{formatTokens(row.tab_lines_added)}</td>
                <td title={row.scored_at ? formatClock(row.scored_at) : undefined}>
                  {row.scored_at ? relativeTime(row.scored_at) : "—"}
                </td>
              </tr>
            ))}
            {rows.length === 0 ? (
              <tr>
                <td colSpan={8} className="analytics-empty">
                  <EmptyState icon="cursor" title={t("暂无提交明细")} />
                </td>
              </tr>
            ) : null}
          </tbody>
        </table>
      </div>
      <Pagination
        page={currentPage}
        pageCount={pageCount}
        totalCount={commits.length}
        onPageChange={setPage}
      />
    </section>
  );
}
