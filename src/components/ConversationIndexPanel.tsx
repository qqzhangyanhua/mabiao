import { formatEtaRemaining } from "../lib/progressEta";
import { useConversationIndexProgress } from "../lib/useConversationIndexProgress";
import { t } from "../i18n/index";

function formatIndexBytes(bytes: number): string {
  if (bytes >= 1024 * 1024 * 1024) {
    return `${(bytes / (1024 * 1024 * 1024)).toFixed(1)} GB`;
  }
  if (bytes >= 1024 * 1024) {
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }
  if (bytes >= 1024) {
    return `${(bytes / 1024).toFixed(1)} KB`;
  }
  return `${bytes} B`;
}

export function ConversationIndexPanel() {
  const { progress, visible, etaSeconds, error } = useConversationIndexProgress(0);

  const indexed = progress?.indexed ?? 0;
  const total = progress?.total ?? 0;
  const percent = total === 0 ? 100 : Math.min(100, (indexed / total) * 100);
  const complete = total === 0 || indexed >= total;

  return (
    <section className="panel" id="settings-conversation-index">
      <div className="panel-head">
        <div>
          <h2>{t("对话索引")}</h2>
          <p className="panel-note">
            {t("按会话在后台补建事件索引。未就绪的会话仍可打开，只是会走整份解析。搜索会读本机会话正文，数据仍留在本机，不进备份、不上传。")}
          </p>
        </div>
      </div>
      {error ? (
        <p className="panel-note snapshot-error" role="alert">
          {error}
        </p>
      ) : (
        <div className="settings-rows">
          <div className="settings-row">
            <div className="settings-row-copy">
              <h3>{complete ? t("已就绪") : t("补建中")}</h3>
              <p>
                {t("已索引")} {indexed} / {total}
                {!complete && visible && etaSeconds !== null
                  ? ` · ${formatEtaRemaining(etaSeconds)}`
                  : null}
                {progress && (progress.index_bytes ?? 0) > 0
                  ? t(" · 对话索引占用 {v0}", { v0: formatIndexBytes(progress.index_bytes ?? 0) })
                  : complete
                    ? null
                    : t(" · 对话索引占用待就绪后统计")}
              </p>
            </div>
            <div className="budget-bar" aria-hidden="true">
              <i className="budget-bar-fill" style={{ width: `${percent}%` }} />
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
