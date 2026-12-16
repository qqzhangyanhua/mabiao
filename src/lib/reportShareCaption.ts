import { t } from "../i18n/runtime";
import type { ReportDto } from "../types";
import { formatCompact, formatTokens, formatUsdAmount } from "./format";
import {
  periodPhrases,
  periodRangeLabel,
  resolvedModels,
  tokenAnalogyLabel,
} from "./reportCopy";
import { displayShareSignature } from "./sharePreference";
import type { WrappedViewModel } from "./wrappedCopy";

export type ReportShareCaptionOptions = {
  privacyMask: boolean;
  hideCost: boolean;
  statsOnly?: boolean;
  signature?: string;
};

/** 生成可直接粘贴到微信朋友圈 / 即刻 / 小红书 / X / 飞书的纯文本分享配文，严格遵守脱敏与隐藏费用口径。 */
export function buildReportShareCaption(
  dto: ReportDto,
  wrapped: WrappedViewModel | null,
  options: ReportShareCaptionOptions,
): string | null {
  if (!dto.has_data) {
    return null;
  }

  const statsOnly = options.statsOnly === true;
  const title = wrapped?.cover.title ?? periodPhrases(dto.period_kind).kicker;
  const range = wrapped?.rangeLabel ?? periodRangeLabel(dto.start_date, dto.end_date, false);
  const tokens = formatCompact(dto.totals.total_tokens);
  const analogy = tokenAnalogyLabel(dto.totals.total_tokens);
  const activeDays =
    dto.wrapped.persona?.active_days ?? dto.days.filter((day) => day.total_tokens > 0).length;
  const sessions = formatTokens(dto.totals.session_count);
  const cost =
    !options.hideCost && !statsOnly && dto.totals.cost != null && dto.totals.cost > 0
      ? formatUsdAmount(dto.totals.cost)
      : null;

  const lines: string[] = [];
  lines.push(range ? t("{title}（{range}）", { title, range }) : title);

  if (cost) {
    lines.push(
      t("累计消耗 {tokens} tokens（{analogy}），活跃 {days} 天 · {sessions} 场会话 · 估算 {cost}。", {
        tokens,
        analogy,
        days: activeDays,
        sessions,
        cost,
      }),
    );
  } else {
    lines.push(
      t("累计消耗 {tokens} tokens（{analogy}），活跃 {days} 天 · {sessions} 场会话。", {
        tokens,
        analogy,
        days: activeDays,
        sessions,
      }),
    );
  }

  if (wrapped) {
    const profileParts: string[] = [
      t("开发人格：{persona}（{chronotype}）", {
        persona: wrapped.persona.title,
        chronotype: wrapped.persona.chronotypeTitle,
      }),
    ];
    const topSource = wrapped.overview.sources[0] ?? null;
    const topModel = statsOnly
      ? null
      : (resolvedModels(dto.models, dto.wrapped.models, options.privacyMask)[0] ?? null);
    if (topSource && topModel) {
      profileParts.push(
        t("主力组合：{source} × {model}", {
          source: topSource.label,
          model: topModel,
        }),
      );
    } else if (topSource) {
      profileParts.push(
        t("主力工具：{source}（{pct}%）", {
          source: topSource.label,
          pct: topSource.pct,
        }),
      );
    }
    lines.push(profileParts.join(" · "));

    const highlightParts: string[] = [];
    const longestStreak =
      dto.wrapped.rhythm?.longest_streak?.days ?? dto.wrapped.persona?.longest_streak_days ?? 0;
    if (longestStreak >= 2) {
      highlightParts.push(t("最长连续活跃 {days} 天", { days: longestStreak }));
    }
    if (
      wrapped.lateNight &&
      (wrapped.lateNight.kind === "deep_grind" || wrapped.lateNight.kind === "early_inspiration")
    ) {
      highlightParts.push(t("最晚时刻 {time}", { time: wrapped.lateNight.latestTime }));
    }
    if (!statsOnly && wrapped.vocabulary?.catchphrases[0]) {
      highlightParts.push(
        t("高频口头禅「{phrase}」", { phrase: wrapped.vocabulary.catchphrases[0].label }),
      );
    }
    if (highlightParts.length > 0) {
      lines.push(highlightParts.join(" · "));
    }

    if (!statsOnly && wrapped.persona.closingQuote) {
      lines.push(`“${wrapped.persona.closingQuote}”`);
    }
  }

  const signature = displayShareSignature(options.signature);
  const tags = t("#码表 #AI编程");
  lines.push(
    signature
      ? `${tags} · ${signature} · https://mabiao.dev/`
      : `${tags} · https://mabiao.dev/`,
  );

  return lines.join("\n");
}
