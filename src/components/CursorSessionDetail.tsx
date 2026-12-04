import {
  formatClock,
  formatDuration,
  formatTokens,
  projectLabel,
  relativeTime,
} from "../lib/format";
import {
  cursorSessionDetailToolTable,
  cursorSessionHashFileTable,
  cursorSessionPathTable,
} from "../lib/exportRows";
import { ExportButton } from "./ExportButton";
import { SessionIdCell } from "./SessionTableParts";
import type { CursorSessionDetailProps } from "./type";
import { SESSION_ENTRY_COPY } from "../lib/sessionEntryCopy";
import { t } from "../i18n/index";

function fileLabel(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

export function CursorSessionDetail({ detail, embedded = false }: CursorSessionDetailProps) {
  const session = detail.session;
  const duration = formatDuration(session.first_seen_at, session.last_seen_at);
  const toolTable = cursorSessionDetailToolTable(detail);
  const pathTable = cursorSessionPathTable(detail);
  const hashTable = cursorSessionHashFileTable(detail);

  return (
    <div className="stack">
      <section className="panel partition">
        {embedded ? null : (
          <div className="panel-head">
            <h2>{t("会话详情")}</h2>
            <SessionIdCell sessionId={session.session_id} />
          </div>
        )}
        {embedded ? <p className="panel-note">{t(SESSION_ENTRY_COPY.behaviorTabNote)}</p> : null}
        <p className="note">
          {projectLabel(session.project)} · {session.models.join(", ") || t("无模型")} ·{" "}
          {session.sources.join(", ") || t("无来源")}
          {duration ? ` · ${duration}` : ""}
          {session.last_seen_at
            ? ` · ${relativeTime(session.last_seen_at)}${t("（{v0}）", { v0: formatClock(session.last_seen_at) })}`
            : ""}
        </p>
        <p className="note">
          {t("轮次")} {formatTokens(session.turn_count)} {t("· 提问")} {formatTokens(session.user_prompt_count)} {t("· 失败")}{formatTokens(session.error_count)} {t("· 中止")} {formatTokens(session.aborted_count)} {t("· 子代理")}{formatTokens(session.subagent_count)}
        </p>
        {detail.transcript_missing ? (
          <p className="note">{t("原 transcript 已不在磁盘，工具次数来自缓存，读写路径无法重算。")}</p>
        ) : null}
      </section>

      <div className="split-2">
        <section className="panel partition">
          <div className="panel-head">
            <h2>{t("工具次数")}</h2>
            <ExportButton
              filename={t("Cursor会话工具明细")}
              headers={toolTable.headers}
              rows={toolTable.rows}
            />
          </div>
          {detail.tools.length > 0 ? (
            <div className="table-scroll">
              <table>
                <thead>
                  <tr>
                    <th>{t("工具")}</th>
                    <th>{t("次数")}</th>
                  </tr>
                </thead>
                <tbody>
                  {detail.tools.map((row) => (
                    <tr key={row.name}>
                      <td>{row.name}</td>
                      <td>{formatTokens(row.call_count)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : (
            <p className="note">{t("该会话没有工具调用。")}</p>
          )}
        </section>

        <section className="panel partition">
          <div className="panel-head">
            <h2>{t("读写路径")}</h2>
            <ExportButton
              filename={t("Cursor会话路径")}
              headers={pathTable.headers}
              rows={pathTable.rows}
            />
          </div>
          <p className="note">
            {t("只统计工具参数里的 path，不含命令和正文。读")} {formatTokens(detail.read_paths.length)} {t("· 写")}{formatTokens(detail.write_paths.length)}
          </p>
          <PathList title={t("读")} paths={detail.read_paths} />
          <PathList title={t("写")} paths={detail.write_paths} />
        </section>
      </div>

      <section className="panel partition">
        <div className="panel-head">
          <h2>{t("AI 记过哈希的文件")}</h2>
          <ExportButton
            filename={t("Cursor会话哈希文件")}
            headers={hashTable.headers}
            rows={hashTable.rows}
          />
        </div>
        <p className="note">{t("来自 ai_code_hashes，不是「读过的文件」，也不是代码行数。")}</p>
        {detail.hash_files.length > 0 ? (
          <div className="table-scroll">
            <table>
              <thead>
                <tr>
                  <th>{t("文件")}</th>
                  <th>{t("扩展名")}</th>
                  <th>{t("来源")}</th>
                </tr>
              </thead>
              <tbody>
                {detail.hash_files.map((row) => (
                  <tr key={row.path}>
                    <td title={row.path}>{fileLabel(row.path)}</td>
                    <td>{row.extension || "—"}</td>
                    <td>{row.source || "—"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ) : (
          <p className="note">{t("该会话没有关联的代码哈希。")}</p>
        )}
      </section>
    </div>
  );
}

function PathList({ title, paths }: { title: string; paths: string[] }) {
  if (paths.length === 0) {
    return <p className="note">{t("无")}{title}{t("路径。")}</p>;
  }
  return (
    <div className="table-scroll">
      <table>
        <thead>
          <tr>
            <th>{title}</th>
          </tr>
        </thead>
        <tbody>
          {paths.map((path) => (
            <tr key={path}>
              <td title={path}>{fileLabel(path)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
