import { activeLocale, t } from "../i18n/runtime";
import type {
  ReportAnnualDialogue,
  ReportAnnualMetric,
  ReportDto,
  ReportPromptStyleId,
  ReportUserIntent,
  WrappedReportTable,
} from "../types";
import { formatCompact, formatTokens } from "./format";
import { periodRangeLabel } from "./reportCopy";

export function annualIntentSummary(profile: ReportAnnualDialogue): string | null {
  const labels: Record<ReportUserIntent, string> = {
    plan_first: t("先讨论再动手"),
    limit_scope: t("控制改动范围"),
    verify: t("补测或跑测试"),
    investigate: t("追查原因"),
    simplify: t("简化与重构"),
    review: t("检查与确认"),
    implement: t("直接动手"),
  };
  return profile.top_intents
    .map(({ intent, sessions }) => t("{intent} {n} 场", { intent: labels[intent], n: sessions }))
    .join(" · ") || null;
}

export function annualDialogueTraits(
  profile: ReportAnnualDialogue,
  style: { id: ReportPromptStyleId; title: string },
): string[] {
  const phrase = profile.recurring_phrase;
  const evidence: string[] = [];
  if (phrase) {
    evidence.push(
      t("「{phrase}」这类说法 · {n}/{total} 场会话", {
        phrase: phrase.label,
        n: phrase.sessions,
        total: profile.sessions,
      }),
    );
  }
  const styleEvidence = {
    curious_explorer: t("问句占 {pct}%", { pct: profile.question_pct }),
    polite_collaborator: t("{pct}% 的发言含礼貌用语", { pct: profile.polite_pct }),
    concise_commander: t("平均每条 {n} 字", { n: profile.avg_prompt_chars }),
    detailed_architect: t("平均每条 {n} 字", { n: profile.avg_prompt_chars }),
    iterative_refiner: t("单场最多 {n} 条有效发言", { n: profile.longest_session_turns }),
  };
  evidence.push(`${style.title} · ${styleEvidence[style.id]}`);
  return evidence;
}

export type WrappedAnnualReviewViewModel = {
  title: string;
  summary: string[];
  comparison: WrappedReportTable | null;
  comparisonNote: string;
};

function changeTrendOf(
  metric: ReportAnnualMetric,
  sparse: boolean,
): "up" | "down" | "flat" | null {
  if (sparse || metric.change_ratio == null) {
    return null;
  }
  if (metric.change_ratio > 0.005) return "up";
  if (metric.change_ratio < -0.005) return "down";
  return "flat";
}

export function buildAnnualReviewViewModel(dto: ReportDto): WrappedAnnualReviewViewModel | null {
  const review = dto.wrapped.annual_review;
  if (dto.period_kind !== "year" || !review) {
    return null;
  }

  const { comparison } = review;
  const sparse = review.sparse_comparison === true;
  const percent = new Intl.NumberFormat(activeLocale(), {
    style: "percent",
    signDisplay: "exceptZero",
    maximumFractionDigits: 1,
  });
  function metricRow(label: string, metric: ReportAnnualMetric, format: (value: number) => string) {
    return [
      label,
      format(metric.current),
      format(metric.previous),
      sparse || metric.change_ratio == null ? "—" : percent.format(metric.change_ratio),
    ];
  }

  const summary: string[] = [];
  const current = review.history?.[0];
  const prior = review.history?.find((p) => String(p.year) === comparison?.start_date.slice(0, 4));
  if (current?.daily_average != null) {
    const avg = formatCompact(Math.round(current.daily_average));
    summary.push(
      prior?.daily_average != null && !sparse
        ? t("活跃天数 {before} → {now}，活跃日均 {prev} → {avg} Token", {
            before: prior.active_days,
            now: current.active_days,
            prev: formatCompact(Math.round(prior.daily_average)),
            avg,
          })
        : t("活跃 {days} 天，活跃日均 {avg} Token", { days: current.active_days, avg }),
    );
    if (prior)
      summary.push(
        t("本年 {a} 个活跃月，上年同期 {b} 个", {
          a: current.active_months,
          b: prior.active_months,
        }),
      );
  }
  if (sparse) summary.push(t("记录较少，已隐藏同比百分比"));

  const comparisonMetrics = comparison
    ? [
        comparison.total_tokens,
        comparison.output_tokens,
        comparison.sessions,
        comparison.active_days,
      ]
    : [];

  return {
    title: t("年度变化"),
    summary,
    comparison: comparison
      ? {
          title: t("上年同期对比"),
          changeTrends: comparisonMetrics.map((metric) => changeTrendOf(metric, sparse)),
          columns: [
            t("指标"),
            dto.start_date.slice(0, 4),
            comparison.start_date.slice(0, 4),
            t("同比变化"),
          ],
          rows: [
            metricRow(t("总 Token"), comparison.total_tokens, formatCompact),
            metricRow(t("输出 Token"), comparison.output_tokens, formatCompact),
            metricRow(t("会话数"), comparison.sessions, formatTokens),
            metricRow(t("活跃天数"), comparison.active_days, formatTokens),
          ],
        }
      : null,
    comparisonNote: comparison
      ? t("上年对照区间 · {range}", {
          range: periodRangeLabel(comparison.start_date, comparison.end_date),
        })
      : t("上年同期暂无消耗记录"),
  };
}
