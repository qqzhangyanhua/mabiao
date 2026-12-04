import { effectiveRate } from "./effectiveRate";
import {
  cacheHitPercentPoints,
  formatCacheHitRate,
  overviewCacheHitRate,
  projectLabel,
  providerChannelLabel,
} from "./format";
import { formatBucket } from "./chartTheme";
import { cacheTokens, trendTableRows } from "./trendStats";
import type {
  ApplicationAnalyticsDto,
  CodeVolumeCommit,
  CodeVolumeSummary,
  CursorAccountEventRow,
  CursorAccountUsageDto,
  CursorSessionDetailDto,
  CursorSessionSummaryDto,
  ProviderRow,
  SeriesPoint,
} from "../types";
import { t } from "../i18n/index";

export type ExportTable = {
  headers: string[];
  rows: (string | number)[][];
};

function costCell(cost: number | null): string | number {
  return cost ?? "";
}

function ratioCell(value: number | null): string | number {
  return value ?? "";
}

/** 缓存命中率列与界面同一文案。其它比率列仍走 ratioCell。 */
function cacheHitCell(value: number | null): string | number {
  if (value == null || Number.isNaN(value)) {
    return "";
  }
  return formatCacheHitRate(value);
}

export function trendSeriesTable(points: SeriesPoint[]): ExportTable {
  return {
    headers: [
      t("时间"),
      t("总量"),
      t("输入"),
      t("输出"),
      t("缓存"),
      t("推理"),
      t("费用"),
      t("缓存省钱"),
      t("缓存命中率%"),
      t("占总量%"),
      t("环比%"),
    ],
    rows: trendTableRows(points).map((row) => {
      const hitRate = overviewCacheHitRate(
        row.point.cache_read_tokens,
        row.point.cache_creation_tokens,
        row.point.input_tokens,
      );
      return [
        formatBucket(row.point.bucket),
        row.point.total_tokens,
        row.point.input_tokens,
        row.point.output_tokens,
        cacheTokens(row.point),
        row.point.reasoning_tokens,
        costCell(row.point.cost),
        costCell(row.point.cache_savings_usd ?? null),
        hitRate == null ? "" : cacheHitPercentPoints(hitRate),
        Number(row.shareOfTotal.toFixed(2)),
        row.periodDelta == null ? "" : Number(row.periodDelta.toFixed(2)),
      ];
    }),
  };
}

export function applicationEfficiencyTable(data: ApplicationAnalyticsDto): ExportTable {
  return {
    headers: [
      t("来源"),
      t("总 Token"),
      t("费用"),
      t("综合 $/1M"),
      t("会话数"),
      t("平均会话 Token"),
      t("缓存命中率"),
      t("缓存省钱"),
      t("推理占比"),
    ],
    rows: data.by_application.map((row) => [
      row.application,
      row.metrics.total_tokens,
      costCell(row.metrics.cost),
      effectiveRate(row.metrics).text,
      row.metrics.session_count,
      ratioCell(row.metrics.average_session_tokens),
      cacheHitCell(row.metrics.cache_hit_rate),
      costCell(row.metrics.cache_savings_usd ?? null),
      ratioCell(row.metrics.reasoning_share),
    ]),
  };
}

export function providerAnalyticsTable(rows: ProviderRow[]): ExportTable {
  return {
    headers: [
      t("接口"),
      t("渠道"),
      t("调用数"),
      t("会话数"),
      t("模型数"),
      t("占比"),
      t("总 Token"),
      t("缓存命中率"),
      t("平均速度 (tok/s)"),
      t("平均首字 (ms)"),
      t("费用 (USD)"),
      t("缓存省钱 (USD)"),
    ],
    rows: rows.map((row) => [
      row.display_name,
      providerChannelLabel(row.channel),
      row.call_count,
      row.session_count,
      row.model_count,
      `${(row.share * 100).toFixed(1)}%`,
      row.total_tokens,
      cacheHitCell(row.cache_hit_rate),
      row.tokens_per_second == null ? "" : Number(row.tokens_per_second.toFixed(1)),
      row.ttft_ms == null ? "" : Math.round(row.ttft_ms),
      costCell(row.cost),
      costCell(row.cache_savings_usd ?? null),
    ]),
  };
}

export function applicationProjectMatrixTable(data: ApplicationAnalyticsDto): ExportTable {
  const headers = [
    t("项目"),
    ...data.by_application.map((application) => application.application),
    t("总计"),
  ];
  return {
    headers,
    rows: data.projects.map((row) => [
      projectLabel(row.project),
      ...data.by_application.map((application) => row.values[application.source] ?? 0),
      row.total_tokens,
    ]),
  };
}

export function codeVolumeTable(data: CodeVolumeSummary): ExportTable {
  const unpriced = data.cost_unpriced ? t("是") : "";
  return {
    headers: [t("指标"), t("数值"), t("未定价")],
    rows: [
      [t("提交数"), data.commit_count, ""],
      [t("新增行"), data.lines_added, ""],
      [t("删除行"), data.lines_deleted, ""],
      [t("净增行"), data.net_lines, ""],
      [t("AI 生成行"), data.composer_lines_added, ""],
      [t("Tab 行"), data.tab_lines_added, ""],
      [t("人工编写行"), data.human_lines_added, ""],
      [t("AI 占比"), ratioCell(data.ai_percentage), ""],
      [t("全部来源累计费用"), costCell(data.total_cost), unpriced],
      [t("每千行 AI 代码成本"), costCell(data.cost_per_thousand_ai_lines), unpriced],
    ],
  };
}

export function cursorAccountDailyTable(data: CursorAccountUsageDto): ExportTable {
  return {
    headers: [t("日期"), t("总量"), t("输入"), t("输出")],
    rows: data.daily.map((point) => [
      point.bucket,
      point.total_tokens,
      point.input_tokens,
      point.output_tokens,
    ]),
  };
}

export function cursorAccountModelTable(data: CursorAccountUsageDto): ExportTable {
  return {
    headers: [t("模型"), "Token", t("占比")],
    rows: data.by_model.map((row) => [row.name, row.total_tokens, row.share]),
  };
}

export function cursorSessionProjectTable(data: CursorSessionSummaryDto): ExportTable {
  return {
    headers: [t("项目"), t("会话数"), t("轮次数")],
    rows: data.by_project.map((row) => [projectLabel(row.name), row.session_count, row.turn_count]),
  };
}

export function cursorSessionToolTable(data: CursorSessionSummaryDto): ExportTable {
  return {
    headers: [t("工具"), t("调用次数")],
    rows: data.top_tools.map((row) => [row.name, row.call_count]),
  };
}

export function cursorSessionToolGroupTable(data: CursorSessionSummaryDto): ExportTable {
  return {
    headers: [t("分类"), t("调用次数")],
    rows: data.tool_groups.map((row) => [row.name, row.call_count]),
  };
}

export function cursorSessionDetailToolTable(data: CursorSessionDetailDto): ExportTable {
  return {
    headers: [t("工具"), t("调用次数")],
    rows: data.tools.map((row) => [row.name, row.call_count]),
  };
}

export function cursorSessionPathTable(data: CursorSessionDetailDto): ExportTable {
  return {
    headers: [t("类型"), t("路径")],
    rows: [
      ...data.read_paths.map((path) => [t("读"), path]),
      ...data.write_paths.map((path) => [t("写"), path]),
    ],
  };
}

export function cursorSessionHashFileTable(data: CursorSessionDetailDto): ExportTable {
  return {
    headers: [t("路径"), t("扩展名"), t("来源")],
    rows: data.hash_files.map((row) => [row.path, row.extension, row.source]),
  };
}

export function cursorAccountEventTable(rows: CursorAccountEventRow[]): ExportTable {
  return {
    headers: [t("时间"), t("模型"), t("输入"), t("输出"), t("缓存读"), t("缓存写"), t("总量"), t("无头")],
    rows: rows.map((row) => [
      row.occurred_at,
      row.model,
      row.input_tokens,
      row.output_tokens,
      row.cache_read_tokens,
      row.cache_creation_tokens,
      row.total_tokens,
      row.is_headless ? t("是") : "",
    ]),
  };
}

export function codeVolumeCommitTable(commits: CodeVolumeCommit[]): ExportTable {
  return {
    headers: [t("提交"), t("分支"), t("说明"), t("新增"), t("删除"), t("AI 行"), t("Tab 行"), t("时间")],
    rows: commits.map((row) => [
      row.commit_hash,
      row.branch,
      row.commit_message,
      row.lines_added,
      row.lines_deleted,
      row.composer_lines_added,
      row.tab_lines_added,
      row.scored_at,
    ]),
  };
}
