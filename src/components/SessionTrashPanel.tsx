import { t } from "../i18n/index";
import { Icon } from "../icons";
import { conversationSourceLabel } from "../lib/conversationDisplay";
import { formatTokens, projectLabel } from "../lib/format";
import { formatTrashBytes, formatTrashedTime, trashStatusLabel } from "../lib/sessionTrash";
import type { TrashedSessionDto } from "../types";
import { EmptyState } from "./EmptyState";
import { SourceLabel } from "./SourceIcon";
import { Spinner } from "./Spinner";
import { Button } from "./ui/Button";

export function SessionTrashPanel({
  entries,
  trashRoot,
  loading,
  error,
  restoringKey,
  restoreNotice,
  restoreError,
  onRestore,
  onOpenTrashDir,
  onBack,
}: {
  entries: TrashedSessionDto[];
  trashRoot: string;
  loading: boolean;
  error: string | null;
  restoringKey: string | null;
  restoreNotice: string | null;
  restoreError: string | null;
  onRestore: (entry: TrashedSessionDto) => void;
  onOpenTrashDir: () => void;
  onBack: () => void;
}) {
  return (
    <section className="panel session-trash-panel">
      <div className="panel-head session-trash-head">
        <div>
          <h2>{t("会话回收站")}</h2>
          <p className="panel-note">
            {t(
              "移入回收站的纯文件会话仍保留历史消耗记录；码表不提供永久删除（rm），如需彻底清理请在系统文件管理器中手动处理。",
            )}
          </p>
        </div>
        <div className="session-trash-actions">
          <Button size="sm" onClick={onOpenTrashDir}>
            {t("在文件管理器中打开回收站目录")}
          </Button>
          <Button size="sm" onClick={onBack}>
            {t("返回目录")}
          </Button>
          <span className="muted conversation-total">
            {t("共")} {entries.length} {t("条")}
            {loading ? (
              <span className="inline-loading">
                <Spinner size={12} />
                {t("加载中…")}
              </span>
            ) : null}
          </span>
        </div>
      </div>

      {restoreNotice ? (
        <p className="session-trash-banner is-success" role="status">
          {restoreNotice}
        </p>
      ) : null}
      {restoreError ? (
        <p className="session-trash-banner is-error" role="alert">
          {restoreError}
        </p>
      ) : null}

      {error && entries.length === 0 ? (
        <div role="alert">
          <EmptyState icon="alertTriangle" tone="warn" title={t("无法加载回收站")} hint={error} />
        </div>
      ) : entries.length === 0 ? (
        <div className="session-trash-empty">
          {loading ? (
            <EmptyState icon="trash" title={t("正在加载回收站…")} />
          ) : (
            <EmptyState
              icon="trash"
              title={t("回收站为空")}
              hint={t(
                "通过对话目录批量清理移入的纯文件会话会暂存在这里，随时可一键恢复回原路径且不双计用量。",
              )}
            />
          )}
        </div>
      ) : (
        <div className="table-scroll session-trash-table-scroll">
          <table className="session-trash-table">
            <thead>
              <tr>
                <th>{t("来源")}</th>
                <th>{t("会话")}</th>
                <th>{t("原路径")}</th>
                <th>{t("移入时间")}</th>
                <th>{t("大小")}</th>
                <th>{t("状态")}</th>
                <th>{t("一键恢复")}</th>
              </tr>
            </thead>
            <tbody>
              {entries.map((entry) => {
                const key = `${entry.source}/${entry.entry_id}`;
                const restoring = restoringKey === key;
                const statusWarn = entry.status !== "ready";
                return (
                  <tr key={key}>
                    <td>
                      <SourceLabel
                        source={entry.source}
                        fallback={conversationSourceLabel(entry.source)}
                      />
                    </td>
                    <td>
                      <div className="session-trash-session-cell">
                        <span className="mono">{entry.session_id}</span>
                        {entry.project ? (
                          <span className="muted" title={entry.project}>
                            {projectLabel(entry.project)}
                          </span>
                        ) : null}
                        {entry.total_tokens > 0 ? (
                          <span className="muted">{formatTokens(entry.total_tokens)}</span>
                        ) : null}
                      </div>
                    </td>
                    <td>
                      <div className="session-trash-paths">
                        {entry.original_paths.map((path) => (
                          <span key={path} className="mono" title={path}>
                            {path}
                          </span>
                        ))}
                      </div>
                    </td>
                    <td title={entry.trashed_at}>{formatTrashedTime(entry.trashed_at)}</td>
                    <td>{formatTrashBytes(entry.total_bytes)}</td>
                    <td>
                      <span
                        className={
                          statusWarn
                            ? "conversation-status status-experimental"
                            : "conversation-status"
                        }
                      >
                        {statusWarn ? <Icon name="alertTriangle" size={12} /> : null}
                        {trashStatusLabel(entry.status)}
                      </span>
                    </td>
                    <td>
                      <Button
                        size="sm"
                        variant="accent"
                        disabled={restoringKey !== null}
                        onClick={() => onRestore(entry)}
                      >
                        {restoring ? t("恢复中…") : t("一键恢复")}
                      </Button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}

      {trashRoot ? (
        <p className="session-trash-root-note mono">
          {t("回收站目录：{v0}", { v0: trashRoot })}
        </p>
      ) : null}
    </section>
  );
}
