import { t } from "../i18n/runtime";
import type { ReportCardId, ReportDto, ReportRedactedText } from "../types";
import { formatCompact, projectLabel, sourceLabel } from "./format";
import type { WrappedViewModel } from "./wrappedCopy";

export type WrappedAnnualMedalKind =
  | "milestone"
  | "sessions"
  | "streak"
  | "marathon"
  | "peak";

export type WrappedAnnualMedalItem = {
  key: string;
  kind: WrappedAnnualMedalKind;
  badge: string;
  value: string;
  date: string;
  meta: string;
  description: string;
  accent: "primary" | "secondary";
  hasProjectMeta?: boolean;
};

export type WrappedAnnualMomentsViewModel = {
  title: string;
  subtitle: string;
  medals: WrappedAnnualMedalItem[];
};

export type WrappedAnnualPartnerItem = {
  key: string;
  roleBadge: string;
  modelName: string;
  headlineStat: string;
  note: string;
  accent: "primary" | "secondary";
};

export type WrappedAnnualJourneyViewModel = {
  title: string;
  subtitle: string;
  partnerStyleBadge: string;
  partners: WrappedAnnualPartnerItem[];
  monthlyModelsNote: string | null;
  monthlyTieNote: string | null;
};

function monthlyLeadersText(months: (ReportRedactedText | null)[], masked: boolean): string {
  const spans: { start: number; end: number; name: string }[] = [];
  months.forEach((model, index) => {
    const name = (masked ? model?.privacy : model?.baseline) || "—";
    const last = spans.at(-1);
    if (last?.name === name) last.end = index + 1;
    else spans.push({ start: index + 1, end: index + 1, name });
  });
  return spans
    .map(
      ({ start, end, name }) =>
        (start === end ? String(start) : `${start}–${end}`) + " · " + name,
    )
    .join("   /   ");
}

function formatDurationLabel(minutes: number): string | null {
  if (minutes < 15) return null;
  if (minutes < 60) return t("历时 {m}m", { m: minutes });
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  return t("历时 {h}h {m}m", { h, m });
}

export function buildAnnualMomentsViewModel(
  dto: ReportDto,
  masked: boolean,
): WrappedAnnualMomentsViewModel | null {
  const review = dto.wrapped.annual_review;
  if (dto.period_kind !== "year" || !review) return null;

  const medals: WrappedAnnualMedalItem[] = [];
  const highlights = review.highlights ?? [];
  const rhythm = dto.wrapped.rhythm;

  for (const h of highlights) {
    if (h.milestone != null) {
      medals.push({
        key: `milestone-${h.date}`,
        kind: "milestone",
        badge: t("里程碑印章"),
        value: t("第 {n} 个活跃日", { n: h.milestone }),
        date: h.date,
        meta: h.date,
        description: t("日拱一卒，这一天你点亮了年度第 {n} 个 AI 构建日。", { n: h.milestone }),
        accent: "primary",
      });
    }
    if (h.sessions != null) {
      medals.push({
        key: `sessions-${h.date}`,
        kind: "sessions",
        badge: h.tied ? `${t("火力全开日")} · ${t("并列")}` : t("火力全开日"),
        value: t("单日 {n} 场会话", { n: h.sessions }),
        date: h.date,
        meta: h.date,
        description: t("全年开启 AI 会话最密集的一天，灵感与键盘齐飞。"),
        accent: "secondary",
      });
    }
    if (h.streak != null) {
      const span =
        rhythm?.longest_streak && rhythm.longest_streak.end_date === h.date
          ? `${rhythm.longest_streak.start_date} – ${rhythm.longest_streak.end_date}`
          : h.date;
      medals.push({
        key: `streak-${h.date}`,
        kind: "streak",
        badge: t("不断更连击"),
        value: t("连续 {n} 天", { n: h.streak }),
        date: h.date,
        meta: span,
        description: t("创下全年最长连续活跃纪录，把构建变成了日常本能。"),
        accent: "primary",
      });
    }
  }

  if (review.marathon && review.marathon.total_tokens > 0) {
    const m = review.marathon;
    const rawProject = m.project
      ? masked
        ? m.project.privacy
        : projectLabel(m.project.baseline)
      : null;
    const duration = formatDurationLabel(m.duration_minutes);
    const metaParts = [m.date, sourceLabel(m.source), rawProject, duration].filter(
      (part): part is string => Boolean(part && part.trim()),
    );
    const tokensText = formatCompact(m.total_tokens);
    medals.push({
      key: `marathon-${m.date}-${m.source}`,
      kind: "marathon",
      badge: t("最长马拉松"),
      value:
        m.turn_count >= 2
          ? t("连续 {n} 轮拉锯", { n: m.turn_count })
          : `${tokensText} Token`,
      date: m.date,
      meta: metaParts.join(" · "),
      description:
        m.turn_count >= 2
          ? t("单场会话吞吐 {tokens} Token，死磕到底绝不半途重开。", { tokens: tokensText })
          : t("单场会话一气呵成吞吐 {tokens} Token 的深度攻坚。", { tokens: tokensText }),
      accent: "secondary",
      hasProjectMeta: Boolean(rawProject),
    });
  }

  if (medals.length < 3 && rhythm?.peak_day && rhythm.peak_day.total_tokens > 0) {
    const peak = rhythm.peak_day;
    const alreadyCovered = medals.some(
      (item) => item.key === `peak-${peak.date}`,
    );
    if (!alreadyCovered) {
      const src = peak.top_source ? sourceLabel(peak.top_source) : null;
      medals.push({
        key: `peak-${peak.date}`,
        kind: "peak",
        badge: t("单日算力巅峰"),
        value: `${formatCompact(peak.total_tokens)} Token`,
        date: peak.date,
        meta: [peak.date, src].filter(Boolean).join(" · "),
        description: t("全年单日 Token 吞吐量最高峰。"),
        accent: "primary",
      });
    }
  }

  if (medals.length === 0) return null;

  return {
    title: t("年度极值勋章"),
    subtitle: t("从全年构建轨迹中定格的高能里程碑与极限拉锯时刻。"),
    medals: medals.slice(0, 4),
  };
}

export function buildAnnualJourneyViewModel(
  dto: ReportDto,
  masked: boolean,
): WrappedAnnualJourneyViewModel | null {
  const review = dto.wrapped.annual_review;
  if (dto.period_kind !== "year" || !review) return null;

  const leaders = review.leaders ?? [];
  if (leaders.length === 0) return null;

  const distinctModelCount = Math.max(
    dto.wrapped.persona?.model_count ?? 0,
    dto.models.length,
    leaders.length,
  );
  const partnerStyleBadge =
    leaders.length >= 2 || distinctModelCount >= 3
      ? t("博爱军火库")
      : distinctModelCount === 2
        ? t("一主多辅派")
        : t("专情本命派");

  const partners: WrappedAnnualPartnerItem[] = leaders.map((leader, index) => {
    const modelName = masked ? leader.model.privacy : leader.model.baseline;
    if (leader.most_days && leader.most_tokens) {
      return {
        key: `all-round-${index}`,
        roleBadge: t("全能本命搭档"),
        modelName,
        headlineStat: t("相伴 {days} 天 · 占 {pct}% 算力", {
          days: leader.active_days,
          pct: leader.share_pct,
        }),
        note: t("日常高频陪伴与重火力攻坚全由它一人包揽。"),
        accent: "primary",
      };
    }
    if (leader.most_days) {
      return {
        key: `days-${index}`,
        roleBadge: t("最长情日常搭子"),
        modelName,
        headlineStat: t("相伴 {days} 天 · 占 {pct}% 算力", {
          days: leader.active_days,
          pct: leader.share_pct,
        }),
        note: t("出场天数最多，陪你走过最多日常构建时刻。"),
        accent: "primary",
      };
    }
    return {
      key: `tokens-${index}`,
      roleBadge: t("重火力攻坚王牌"),
      modelName,
      headlineStat: t("扛下 {pct}% 算力 · 出场 {days} 天", {
        pct: leader.share_pct,
        days: leader.active_days,
      }),
      note: t("关键大仗才登场的重装算力担当。"),
      accent: "secondary",
    };
  });

  let monthlyModelsNote: string | null = null;
  let monthlyTieNote: string | null = null;
  if (review.monthly_models?.length) {
    monthlyModelsNote =
      t("逐月主力（按 Token）") + " · " + monthlyLeadersText(review.monthly_models, masked);
    if (review.monthly_models.includes(null)) {
      monthlyTieNote = "— " + t("无记录或并列");
    }
  }

  return {
    title: t("AI 搭档羁绊"),
    subtitle: t("按活跃天数和 Token 用量评选年度搭档。"),
    partnerStyleBadge,
    partners,
    monthlyModelsNote,
    monthlyTieNote,
  };
}

// 仅卡片墙使用白名单。封面、总览、人格与年度高光同样移除金额、项目和模型名。
export function statisticsGallery(data: WrappedViewModel): WrappedViewModel {
  const safe = new Set<ReportCardId>([
    "cover",
    "overview",
    "rhythm",
    "annual_review",
    "annual_moments",
    "circadian",
  ]);
  const sanitizedMoments = data.annualMoments
    ? {
        ...data.annualMoments,
        medals: data.annualMoments.medals.map((medal) => {
          if (!medal.hasProjectMeta) return medal;
          const parts = medal.meta.split(" · ");
          const filtered =
            parts.length >= 3 ? [parts[0], parts[1], ...parts.slice(3)] : parts.slice(0, 2);
          return { ...medal, meta: filtered.join(" · "), hasProjectMeta: false };
        }),
      }
    : null;
  return {
    ...data,
    enabledCards: data.enabledCards.filter((id) => safe.has(id)),
    cover: { ...data.cover, totalCostLabel: null },
    overview: {
      ...data.overview,
      totalCostLabel: null,
      projects: [],
      models: [],
      cursorAccount: null,
    },
    annualMoments: sanitizedMoments,
    annualJourney: null,
    metricCards: {},
    persona: {
      ...data.persona,
      loadoutLabel: null,
      footerTag: null,
    },
  };
}
