import { t } from "../i18n/index";
import { LOW_TOKEN_PRESETS } from "../lib/sessionTrash";
import { Spinner } from "./Spinner";
import { Button } from "./ui/Button";

export function ConversationTrashToolbar({
  selectedCount,
  quickSelectBusy,
  quickSelectNotice,
  onQuickSelect,
  onTogglePage,
  onClear,
  onPreviewMove,
  onExit,
}: {
  selectedCount: number;
  quickSelectBusy: boolean;
  quickSelectNotice: string | null;
  onQuickSelect: (maxTokens: number, label: string) => void;
  onTogglePage: () => void;
  onClear: () => void;
  onPreviewMove: () => void;
  onExit: () => void;
}) {
  return (
    <div className="conversation-trash-toolbar" role="region" aria-label={t("批量清理")}>
      <div className="conversation-trash-toolbar-row">
        <div className="conversation-trash-presets">
          <span className="conversation-trash-presets-label">{t("按低 Token 快选：")}</span>
          {LOW_TOKEN_PRESETS.map((preset) => (
            <Button
              key={preset.maxTokens}
              size="sm"
              disabled={quickSelectBusy}
              onClick={() => onQuickSelect(preset.maxTokens, preset.label)}
            >
              {preset.label}
            </Button>
          ))}
          {quickSelectBusy ? (
            <span className="inline-loading muted">
              <Spinner size={12} />
              {t("正在按阈值筛选…")}
            </span>
          ) : null}
        </div>
        <div className="conversation-trash-toolbar-actions">
          <span className="conversation-trash-selected-count">
            {t("已选 {v0} 场", { v0: selectedCount })}
          </span>
          <Button size="sm" disabled={quickSelectBusy} onClick={onTogglePage}>
            {t("全选本页")}
          </Button>
          <Button size="sm" disabled={selectedCount === 0 || quickSelectBusy} onClick={onClear}>
            {t("清空选择")}
          </Button>
          <Button
            size="sm"
            variant="accent"
            disabled={selectedCount === 0 || quickSelectBusy}
            onClick={onPreviewMove}
          >
            {t("预览并移入回收站")}
          </Button>
          <Button size="sm" disabled={quickSelectBusy} onClick={onExit}>
            {t("退出多选")}
          </Button>
        </div>
      </div>
      {quickSelectNotice ? (
        <p className="conversation-trash-notice" role="status">
          {quickSelectNotice}
        </p>
      ) : null}
    </div>
  );
}
