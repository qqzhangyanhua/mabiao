import { t } from "../i18n/runtime";
import type {
  ReportCardId,
  ReportDto,
  ReportRedactedText,
  ReportSemanticDto,
  ReportUsageMetrics,
  WrappedReportTable,
} from "../types";
import { toolCategoryLabel } from "./behaviorPortrait";
import {
  formatTokens,
  formatTokensPerSecond,
  formatTtft,
  formatUsdAmount,
  sourceLabel,
} from "./format";

export const REPORT_METRIC_CARDS = [
  "cost_cache",
  "response_speed",
  "tool_skill_usage",
] as const;
type ReportMetricCardId = (typeof REPORT_METRIC_CARDS)[number];

export type WrappedMetricCard = {
  title: string;
  tables: WrappedReportTable[];
  notes: string[];
};

export type WrappedMetricCards = Partial<Record<ReportMetricCardId, WrappedMetricCard>>;

export function isReportMetricCard(id: ReportCardId): id is ReportMetricCardId {
  return REPORT_METRIC_CARDS.some((cardId) => cardId === id);
}

export function reportMetricLabel(id: ReportMetricCardId): string {
  return t(
    {
      cost_cache: "费用与缓存",
      response_speed: "模型响应速度",
      tool_skill_usage: "常用工具",
    }[id],
  );
}

function displayName(text: ReportRedactedText, privacyMask: boolean): string {
  return privacyMask ? text.privacy : text.baseline;
}

function costCard(dto: ReportDto): WrappedMetricCard {
  const { totals } = dto;
  const rows: string[][] = [];
  const chargeRows: [string, number | null | undefined][] = [
    [t("已计价费用"), totals.cost],
    [t("来源自带费用"), totals.cost_sources.native],
    [t("按用户价目估算"), totals.cost_sources.user],
    [t("按快照价目估算"), totals.cost_sources.snapshot],
    [t("估算缓存节省"), totals.cache_savings_usd],
  ];
  if (totals.speed_premium_usd > 0) chargeRows.push([t("加速档溢价"), totals.speed_premium_usd]);
  for (const [label, amount] of chargeRows) {
    if (amount != null) rows.push([label, formatUsdAmount(amount)]);
  }
  if (totals.cost_sources.unpriced_records > 0) {
    rows.push([t("未定价记录"), formatTokens(totals.cost_sources.unpriced_records)]);
  }
  if (totals.cache_read_tokens > 0 || totals.cache_creation_tokens > 0) {
    rows.push(
      [t("缓存读取 Token"), formatTokens(totals.cache_read_tokens)],
      [t("缓存写入 Token"), formatTokens(totals.cache_creation_tokens)],
    );
  }
  const tables: WrappedReportTable[] = [
    { title: t("费用与缓存明细"), columns: [t("指标"), t("数值")], rows },
  ];
  const notes = totals.speed_tier_unmet ? [t("部分加速档缺少对应单价，已按标准价估算")] : [];
  return { title: reportMetricLabel("cost_cache"), tables, notes };
}

function responseCard(
  rows: ReportUsageMetrics["response_speed"],
  privacyMask: boolean,
): WrappedMetricCard {
  return {
    title: reportMetricLabel("response_speed"),
    tables: [
      {
        title: t("有耗时样本的来源与模型"),
        columns: [t("来源与模型"), t("首字等待"), t("输出速度")],
        rows: rows.map(({ source, model, ttft_ms, tokens_per_second: speed }) => [
          `${displayName(model, privacyMask)}\n${sourceLabel(source)}`,
          ttft_ms.sample_count > 0
            ? `P50 ${formatTtft(ttft_ms.median)}\nP95 ${formatTtft(ttft_ms.p95)} · n=${formatTokens(ttft_ms.sample_count)}`
            : "—",
          speed.sample_count > 0
            ? `P50 ${formatTokensPerSecond(speed.median)}\nn=${formatTokens(speed.sample_count)}`
            : "—",
        ]),
      },
    ],
    notes: [t("基于本机会话时间戳估算，n 为对应指标的有效样本数。")],
  };
}

function workflowCard(semantic: ReportSemanticDto): WrappedMetricCard | null {
  const usage = semantic.tool_skill_usage;
  if (
    !usage ||
    usage.tools.length === 0 ||
    !semantic.cards_manifest.some(({ id, enabled }) => id === "tool_skill_usage" && enabled)
  ) {
    return null;
  }
  const { sessions } = usage;
  const [early, late] = sessions;
  const compare = early > 0 && late > 0;
  const headings = compare ? [t("前段调用"), t("后段调用")] : [t("调用次数")];
  function counts(calls: [number, number]) {
    if (!compare) return [formatTokens(calls[0] + calls[1])];
    return calls.map((count, i) => {
      const average = (count / sessions[i]).toFixed(2);
      return formatTokens(count) + "\n" + t("每场 {n}", { n: average });
    });
  }

  const tables: WrappedReportTable[] = [
    {
      title: t("常用工具类别"),
      columns: [t("分类"), ...headings],
      rows: usage.tools.map(({ item, calls }) => [toolCategoryLabel(item), ...counts(calls)]),
    },
  ];
  const notes = [
    t("按会话结束日统计整场调用，纳入 {n}/{total} 场对话。", {
      n: formatTokens(early + late),
      total: formatTokens(semantic.coverage.total_sessions),
    }),
  ];
  if (compare) {
    notes.push(
      t("前段截至 {date}，前段 {early} 场，后段 {late} 场。", {
        date: usage.split_date,
        early: formatTokens(early),
        late: formatTokens(late),
      }),
    );
  }
  return { title: reportMetricLabel("tool_skill_usage"), tables, notes };
}

export function buildMetricCards(
  dto: ReportDto,
  semantic: ReportSemanticDto | null,
  privacyMask: boolean,
  hideCost = false,
): WrappedMetricCards {
  const cards: WrappedMetricCards = {};
  const metrics = dto.wrapped.metrics;
  if (metrics && metrics.response_speed.length > 0) {
    cards.response_speed = responseCard(metrics.response_speed, privacyMask);
  }
  if (dto.period_kind !== "year") {
    if (metrics && !hideCost) cards.cost_cache = costCard(dto);
    const workflow = semantic && workflowCard(semantic);
    if (workflow) cards.tool_skill_usage = workflow;
  }
  return cards;
}
