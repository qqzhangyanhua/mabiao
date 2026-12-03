import { formatTokens, formatUsdAmount } from "../lib/format";
import { formatEstimatedSecs } from "../lib/workNotesCopy";
import type { WorkNotesPreviewDto } from "../types";
import { t } from "../i18n/index";

export function WorkNotesEstimateStrip({ preview }: { preview: WorkNotesPreviewDto }) {
  const listed = preview.sessions ?? [];
  if (listed.length === 0) {
    return (
      <p className="work-notes-scale">
        {preview.start_date} {t("至")} {preview.end_date}{t("，无会话")}{preview.skipped_sparse > 0 ? t("（已略过 {v0} 个零星会话）", { v0: preview.skipped_sparse }) : ""}
      </p>
    );
  }
  return (
    <div className="work-notes-estimate-strip">
      <div className="work-notes-estimate-item">
        <span className="work-notes-estimate-label">{t("区间范围")}</span>
        <span className="work-notes-estimate-value">
          {preview.start_date} {t("至")} {preview.end_date}
        </span>
      </div>
      <div className="work-notes-estimate-item">
        <span className="work-notes-estimate-label">{t("可总结会话")}</span>
        <span className="work-notes-estimate-value">
          {listed.length} {t("个")}{preview.skipped_sparse > 0 ? (
            <span className="work-notes-estimate-sub">{t("（略过")} {preview.skipped_sparse} {t("零星）")}</span>
          ) : null}
        </span>
      </div>
      <div className="work-notes-estimate-item">
        <span className="work-notes-estimate-label">{t("全选预计耗时")}</span>
        <span className="work-notes-estimate-value">
          {formatEstimatedSecs(preview.estimated_secs)} · {preview.estimated_calls} {t("次调用")}</span>
      </div>
      <div className="work-notes-estimate-item">
        <span className="work-notes-estimate-label">{t("全选预计消耗")}</span>
        <span className="work-notes-estimate-value">
          {preview.estimated_unpriced || preview.estimated_cost == null
            ? t("费用未定价")
            : t("约 {v0}", { v0: formatUsdAmount(preview.estimated_cost) })}{" "}
          <span className="work-notes-estimate-sub">
            {t("（约 {v0} tok）", { v0: formatTokens(preview.estimated_input_tokens) })}
          </span>
        </span>
      </div>
    </div>
  );
}
