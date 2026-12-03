import { formatTokens, formatUsdAmount } from "./format";
import { projectLabel } from "./format";
import type { WorkNotesDto, WorkNotesPreviewDto } from "../types";
import { t } from "../i18n/index";

export function formatEstimatedSecs(secs: number): string {
  if (secs <= 0) {
    return t("约 0 秒");
  }
  if (secs < 60) {
    return t("约 {v0} 秒", { v0: secs });
  }
  const minutes = Math.max(1, Math.round(secs / 60));
  return t("约 {v0} 分钟", { v0: minutes });
}

export function workNotesEstimateCopy(preview: WorkNotesPreviewDto): string | null {
  if (preview.session_count <= 0) {
    return null;
  }
  const cost =
    preview.estimated_unpriced || preview.estimated_cost == null
      ? t("费用未定价")
      : t("约 {v0}", { v0: formatUsdAmount(preview.estimated_cost) });
  return t("预计 {v0} 次调用、{v1}、{v2}（约 {v3} token）", { v0: preview.estimated_calls, v1: formatEstimatedSecs(preview.estimated_secs), v2: cost, v3: formatTokens(preview.estimated_input_tokens) });
}

export function workNotesUsageCopy(dto: WorkNotesDto): string | null {
  if (dto.actual_unpriced && dto.actual_input_tokens === 0 && dto.actual_output_tokens === 0) {
    return t("本次引擎没有回吐用量");
  }
  const tokens = t("实际 {v0} 输入 / {v1} 输出 token", { v0: formatTokens(dto.actual_input_tokens), v1: formatTokens(dto.actual_output_tokens) });
  const cost =
    dto.actual_unpriced || dto.actual_cost == null ? t("费用未定价") : formatUsdAmount(dto.actual_cost);
  return `${tokens}${t("，")}${cost}`;
}

export function workNotesGateText(message: string): string {
  const rejected = /^会话数 (\d+) 超过 150，请收窄区间或少选一些会话后再试$/.exec(message);
  if (rejected) {
    return t("会话数 {v0} 超过 150，请收窄区间或少选一些会话后再试", { v0: rejected[1] ?? "" });
  }
  const confirm = /^会话数 (\d+) 超过 60，生成会花较长时间并消耗额度，确认后才会开始$/.exec(message);
  if (confirm) {
    return t("会话数 {v0} 超过 60，生成会花较长时间并消耗额度，确认后才会开始", { v0: confirm[1] ?? "" });
  }
  return message;
}

/**
 * 把工作纪要序列化为可读纯文字，供「复制文字」按钮使用。
 * 格式：标题 → 日期 → 各条目（标题 + 说明 + 项目）→ 收尾语。
 */
export function workNotesPlainText(dto: WorkNotesDto): string {
  const lines: string[] = [];

  if (dto.headline) {
    lines.push(dto.headline);
  }
  lines.push(t("{v0} 至 {v1}", { v0: dto.start_date, v1: dto.end_date }));
  lines.push("");

  dto.entries.forEach((entry, index) => {
    const num = String(index + 1).padStart(2, "0");
    lines.push(`${num}  ${entry.title}`);
    if (entry.detail) {
      lines.push(`    ${entry.detail}`);
    }
    const proj = entry.project?.trim();
    if (proj) {
      const label = projectLabel(proj);
      if (label !== "未标注") {
        lines.push(`    📁 ${label}`);
      }
    }
    lines.push("");
  });

  if (dto.closing) {
    lines.push(dto.closing);
    lines.push("");
  }

  if (dto.skipped_sparse > 0) {
    lines.push(t("（已略过 {v0} 个零星会话）", { v0: dto.skipped_sparse }));
  }

  return lines.join("\n").trimEnd();
}

export function workNotesMarkdown(dto: WorkNotesDto): string {
  const lines = [`# ${dto.headline || t("工作纪要")}`, t("{v0} 至 {v1}", { v0: dto.start_date, v1: dto.end_date })];
  for (const entry of dto.entries) {
    lines.push(`## ${entry.title}`);
    if (entry.detail) lines.push(entry.detail);
    if (entry.project?.trim()) lines.push(t("项目：{v0}", { v0: projectLabel(entry.project) }));
  }
  if (dto.closing) lines.push(dto.closing);
  if (dto.skipped_sparse > 0) lines.push(t("（已略过 {v0} 个零星会话）", { v0: dto.skipped_sparse }));
  return `${lines.join("\n\n")}\n`;
}
