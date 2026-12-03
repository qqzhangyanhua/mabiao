import type { ConversationCatalogExportRow } from "../types";
import { t } from "../i18n/index";

export const CATALOG_EXPORT_HEADERS = [
  "来源",
  "会话 ID",
  "标题",
  "项目",
  "模型",
  "开始",
  "结束",
  "Token",
  "费用",
  "未定价",
  "出字速度",
  "首字耗时（毫秒）",
] as const;

export function catalogExportRows(
  rows: readonly ConversationCatalogExportRow[],
): (string | number)[][] {
  return rows.map((row) => [
    row.source,
    row.session_id,
    row.title,
    row.project,
    row.model,
    row.started_at,
    row.ended_at,
    row.total_tokens,
    row.cost ?? "",
    row.unpriced ? t("是") : t("否"),
    row.tokens_per_second ?? "",
    row.ttft_ms ?? "",
  ]);
}
