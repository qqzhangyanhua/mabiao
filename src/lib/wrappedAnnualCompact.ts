import { t } from "../i18n/runtime";
import { WRAPPED_BRAND_LABEL } from "../report/posterFrame";
import type {
  ReportDto,
  ReportPeriodKind,
  ReportPersonaId,
  ReportSemanticDto,
  ReportUserIntent,
} from "../types";
import { formatCompact, formatTokens, formatUsdAmount, sourceLabel } from "./format";
import { hourLabel, posterBars, resolvedModels, tokenAnalogyLabel } from "./reportCopy";
import { displayShareSignature } from "./sharePreference";
import type { WrappedHeatmapCell, WrappedRhythmBar, WrappedViewModel } from "./wrappedCopy";

export type WrappedAnnualCompactViewModel = {
  periodKind: ReportPeriodKind;
  year: string;
  rewindBadge: string;
  title: string;
  signature: string | null;
  inProgressLabel: string | null;
  privacyBadge: string;
  privacyActive: boolean;
  hero: {
    kicker: string;
    totalTokensLabel: string;
    analogyLabel: string;
    activeDaysLabel: string;
    sessionsLabel: string;
    projectsLabel: string | null;
    persona: {
      id: ReportPersonaId;
      kicker: string;
      title: string;
      englishTitle: string;
      stars: number;
    };
  };
  partners: {
    title: string;
    englishTitle: string;
    topModelLabel: string;
    topModelValue: string;
    topSourceLabel: string;
    topSourceValue: string;
    barLabel: string;
    barPct: number;
  };
  highlight: {
    title: string;
    englishTitle: string;
    bigValue: string;
    line1: string;
    line2: string;
    pillText: string;
  };
  languageHabits: {
    title: string;
    englishTitle: string;
    tags: string[];
    primaryLabel: string;
    primaryValue: string;
    secondaryText: string;
  };
  efficiency: {
    title: string;
    englishTitle: string;
    bigValue: string;
    labelLine1: string;
    labelLine2: string;
    detail1Label: string;
    detail1Value: string;
    detail2Label: string;
    detail2Value: string;
  };
  rhythm: {
    title: string;
    englishTitle: string;
    longestStreakLabel: string;
    heatmapColumns: WrappedHeatmapCell[][];
    heatmapMonthLabels: { colIndex: number; label: string }[];
    bars: WrappedRhythmBar[];
    sourceMode: boolean;
    cursorHeatmapOverlay: boolean;
  };
  footer: {
    quote: string;
    leftMeta: string;
    rightMeta: string;
  };
};

const PERSONA_ENGLISH_TITLES: Record<ReportPersonaId, string> = {
  night_architect: "NIGHT ARCHITECT",
  polyglot_orchestrator: "AI ORCHESTRATOR",
  deep_diver: "DEEP DIVER",
  cache_alchemist: "CACHE ALCHEMIST",
  sprint_builder: "SPRINT BUILDER",
  focused_craftsman: "FOCUSED CRAFTSMAN",
};

function personaAnnualQuote(id: ReportPersonaId, periodKind: ReportPeriodKind): string {
  switch (id) {
    case "night_architect":
      return t("哪怕凌晨四点，终端里的每一次响应都在把想法变成现实。");
    case "polyglot_orchestrator":
      return t("把合适的模型交给合适的难题，让协作本身成为你的架构力。");
    case "deep_diver":
      return t("沉入长上下文的深水区，把最棘手的问题在一场对话里彻底啃透。");
    case "cache_alchemist":
      return t("克制而精准地复用每一份上下文，让算力以最优雅的方式持续产出。");
    case "sprint_builder":
      return periodKind === "year"
        ? t("日拱一卒的持续构建，让每个平凡的提交日连成了不起的一年。")
        : t("日拱一卒的持续构建，让每个平凡的提交日连成扎实足迹。");
    case "focused_craftsman":
      return t("把注意力留给真正重要的代码，让每一次敲击都稳健落地。");
    default: {
      const exhausted: never = id;
      return exhausted;
    }
  }
}

function intentHashtag(intent: ReportUserIntent): string {
  switch (intent) {
    case "simplify":
      return t("#重构");
    case "investigate":
      return t("#排障");
    case "verify":
      return t("#测试");
    case "plan_first":
      return t("#方案");
    case "limit_scope":
      return t("#控范围");
    case "review":
      return t("#审阅");
    case "implement":
      return t("#直出");
    default: {
      const exhausted: never = intent;
      return exhausted;
    }
  }
}

function parseMonthDay(isoDate: string): { month: number; day: number } | null {
  const parts = isoDate.split("-");
  if (parts.length !== 3) return null;
  const month = Number(parts[1]);
  const day = Number(parts[2]);
  if (!Number.isFinite(month) || !Number.isFinite(day)) return null;
  return { month, day };
}

function computePersonaStars(wrapped: WrappedViewModel): number {
  const scores = wrapped.persona.spectrum.map((item) => item.score);
  if (scores.length === 0) return 3;
  const avg = scores.reduce((sum, score) => sum + score, 0) / scores.length;
  return Math.max(1, Math.min(5, Math.round(avg / 20)));
}

function buildPartnersBlock(
  dto: ReportDto,
  wrapped: WrappedViewModel,
  privacyMask: boolean,
): WrappedAnnualCompactViewModel["partners"] {
  const leaders = dto.wrapped.annual_review?.leaders ?? [];
  const tokenLeader = leaders.find((item) => item.most_tokens) ?? leaders[0] ?? null;
  const personaModel = dto.wrapped.persona?.top_model ?? null;
  const models = resolvedModels(dto.models, dto.wrapped.models, privacyMask);
  const topModelValue = tokenLeader
    ? privacyMask
      ? tokenLeader.model.privacy
      : tokenLeader.model.baseline
    : personaModel
      ? privacyMask
        ? personaModel.privacy
        : personaModel.baseline
      : (models[0] ?? "—");

  const topSourceSlice = dto.sources[0] ?? null;
  const topSourceSlug = dto.wrapped.persona?.top_source ?? topSourceSlice?.name ?? null;
  const topSourceValue = topSourceSlug ? sourceLabel(topSourceSlug) : "—";

  const useModelShare = tokenLeader != null && tokenLeader.share_pct > 0;
  const barLabel = useModelShare ? t("主力模型占比") : t("主力来源占比");
  const rawPct = useModelShare
    ? tokenLeader.share_pct
    : (topSourceSlice?.pct ?? wrapped.overview.sources[0]?.pct ?? 0);
  const barPct = Math.max(0, Math.min(100, Math.round(rawPct)));

  return {
    title: t("最佳拍档"),
    englishTitle: "TOP PARTNERS",
    topModelLabel: t("Top 1 模型"),
    topModelValue,
    topSourceLabel: t("Top 1 来源"),
    topSourceValue,
    barLabel,
    barPct,
  };
}

function buildHighlightBlock(
  dto: ReportDto,
  semantic: ReportSemanticDto | null,
): WrappedAnnualCompactViewModel["highlight"] {
  const lateNight = dto.wrapped.late_night;
  const marathon = dto.wrapped.annual_review?.marathon ?? null;
  const longestDialogueTurns = semantic?.vocabulary?.dialogue_habits?.longest_session_turns ?? 0;

  if (lateNight) {
    const src = sourceLabel(lateNight.source);
    const md = parseMonthDay(lateNight.calendar_date);
    let title: string;
    let englishTitle: string;
    let line1: string;
    let line2: string;
    let fallbackPill: string;

    switch (lateNight.kind) {
      case "deep_grind":
        title = t("深夜高光");
        englishTitle = "LATE NIGHT HIGHLIGHT";
        line1 = md
          ? t("{month}月{day}日凌晨", { month: md.month, day: md.day })
          : lateNight.calendar_date;
        line2 = t("还在与 {source} 死磕", { source: src });
        fallbackPill = t("共 {days} 个不眠夜 · 占比 {pct}%", {
          days: lateNight.late_night_days,
          pct: lateNight.late_night_pct,
        });
        break;
      case "early_inspiration":
        title = t("破晓高光");
        englishTitle = "EARLY SPARK HIGHLIGHT";
        line1 = md
          ? t("{month}月{day}日凌晨", { month: md.month, day: md.day })
          : lateNight.calendar_date;
        line2 = t("开启与 {source} 的破晓构建", { source: src });
        fallbackPill = t("共 {days} 个破晓日 · 占比 {pct}%", {
          days: lateNight.late_night_days,
          pct: lateNight.late_night_pct,
        });
        break;
      case "golden_dawn":
        title = t("晨光高光");
        englishTitle = "MORNING LIGHT HIGHLIGHT";
        line1 = md
          ? t("{month}月{day}日清晨", { month: md.month, day: md.day })
          : lateNight.calendar_date;
        line2 = t("敲下当天第一轮代码");
        fallbackPill = t("共 {days} 个晨间活跃日 · 占比 {pct}%", {
          days: lateNight.late_night_days,
          pct: lateNight.late_night_pct,
        });
        break;
      case "golden_peak":
        title = t("巅峰时刻");
        englishTitle = "PEAK FLOW HIGHLIGHT";
        line1 = md
          ? t("{month}月{day}日", { month: md.month, day: md.day })
          : lateNight.calendar_date;
        line2 =
          dto.period_kind === "year" ? t("全年心流最澎湃一刻") : t("本周期心流最澎湃一刻");
        fallbackPill = t("同频 {days} 天 · 占比 {pct}%", {
          days: lateNight.late_night_days,
          pct: lateNight.late_night_pct,
        });
        break;
      default: {
        const exhausted: never = lateNight.kind;
        title = exhausted;
        englishTitle = "HIGHLIGHT";
        line1 = lateNight.calendar_date;
        line2 = src;
        fallbackPill = "";
      }
    }

    const pillText =
      marathon && marathon.turn_count >= 2
        ? t("最长单场马拉松 {turns} 轮 ({tokens})", {
            turns: marathon.turn_count,
            tokens: formatCompact(marathon.total_tokens),
          })
        : longestDialogueTurns >= 2
          ? t("最长单场对话 {turns} 轮", { turns: longestDialogueTurns })
          : fallbackPill;

    return {
      title,
      englishTitle,
      bigValue: lateNight.latest_time,
      line1,
      line2,
      pillText,
    };
  }

  const circadian = dto.wrapped.circadian;
  const peakStart = circadian ? hourLabel(circadian.peak_start_hour) : "—";
  const peakRange = circadian
    ? `${hourLabel(circadian.peak_start_hour)} – ${hourLabel(circadian.peak_end_hour)}`
    : dto.start_date.slice(0, 4);
  const pillText =
    marathon && marathon.turn_count >= 2
      ? t("最长单场马拉松 {turns} 轮 ({tokens})", {
          turns: marathon.turn_count,
          tokens: formatCompact(marathon.total_tokens),
        })
      : circadian
        ? t("占 {pct}% 消耗", { pct: circadian.peak_window_pct })
        : t("共 {sessions} 场会话", { sessions: formatTokens(dto.totals.session_count) });

  return {
    title: t("巅峰时刻"),
    englishTitle: "PEAK FLOW HIGHLIGHT",
    bigValue: peakStart,
    line1: t("主力心流时段"),
    line2: peakRange,
    pillText,
  };
}

function buildLanguageHabitsBlock(
  dto: ReportDto,
  wrapped: WrappedViewModel,
  semantic: ReportSemanticDto | null,
  privacyMask: boolean,
): WrappedAnnualCompactViewModel["languageHabits"] {
  const tags: string[] = [];
  const pushTag = (raw: string) => {
    const trimmed = raw.trim();
    if (!trimmed) return;
    const formatted = trimmed.startsWith("#") ? trimmed : `#${trimmed}`;
    if (!tags.includes(formatted) && tags.length < 3) {
      tags.push(formatted);
    }
  };

  const annualDialogue = semantic?.distilled_pack.annual_dialogue;
  for (const item of annualDialogue?.top_intents ?? []) {
    pushTag(intentHashtag(item.intent));
  }
  for (const theme of wrapped.themes?.themes ?? []) {
    pushTag(theme.title);
  }
  for (const lang of semantic?.vocabulary?.languages ?? []) {
    pushTag(lang.name);
  }
  for (const term of semantic?.vocabulary?.top_terms ?? []) {
    pushTag(privacyMask ? term.text.privacy : term.text.baseline);
  }
  if (tags.length === 0) {
    pushTag(wrapped.persona.chronotypeTitle);
    for (const src of wrapped.overview.sources) {
      pushTag(src.label);
    }
  }

  const isYear = dto.period_kind === "year";
  const topCatchphrase = wrapped.vocabulary?.catchphrases[0] ?? null;
  const topFrequent = wrapped.vocabulary?.frequentPrompts[0] ?? null;
  const recurring = annualDialogue?.recurring_phrase ?? null;
  const topProject = wrapped.overview.projects[0] ?? null;

  if (topCatchphrase) {
    return {
      title: t("语言印记"),
      englishTitle: "LANGUAGE HABITS",
      tags,
      primaryLabel: isYear ? t("年度口头禅") : t("高频口头禅"),
      primaryValue: `「${topCatchphrase.label}」`,
      secondaryText: t("累计出现 {count} 次", { count: formatTokens(topCatchphrase.count) }),
    };
  }
  if (topFrequent) {
    return {
      title: t("语言印记"),
      englishTitle: "LANGUAGE HABITS",
      tags,
      primaryLabel: t("最常发给 AI"),
      primaryValue: `「${topFrequent.label}」`,
      secondaryText: t("累计出现 {count} 次", { count: formatTokens(topFrequent.count) }),
    };
  }
  if (recurring) {
    return {
      title: t("语言印记"),
      englishTitle: "LANGUAGE HABITS",
      tags,
      primaryLabel: isYear ? t("年度口头禅") : t("高频口头禅"),
      primaryValue: `「${recurring.label}」`,
      secondaryText: t("跨 {sessions} 场会话", { sessions: formatTokens(recurring.sessions) }),
    };
  }
  if (topProject) {
    return {
      title: t("语言印记"),
      englishTitle: "LANGUAGE HABITS",
      tags,
      primaryLabel: t("头号项目"),
      primaryValue: topProject.label,
      secondaryText: isYear
        ? t("占全年 {pct}% 算力", { pct: topProject.sharePct })
        : t("占本周期 {pct}% 算力", { pct: topProject.sharePct }),
    };
  }
  return {
    title: t("语言印记"),
    englishTitle: "LANGUAGE HABITS",
    tags,
    primaryLabel: isYear ? t("年度协作人格") : t("协作人格"),
    primaryValue: wrapped.persona.title,
    secondaryText: t("多源协同 · 共 {count} 个来源", {
      count: Math.max(dto.sources.length, dto.wrapped.persona?.source_count ?? 1),
    }),
  };
}

function buildEfficiencyBlock(
  dto: ReportDto,
  semantic: ReportSemanticDto | null,
  hideCost: boolean,
): WrappedAnnualCompactViewModel["efficiency"] {
  const persona = dto.wrapped.persona!;
  const hasCache = persona.cache_hit_pct != null && persona.cache_hit_pct > 0;
  const activePct =
    persona.total_days > 0
      ? Math.max(1, Math.min(100, Math.round((persona.active_days / persona.total_days) * 100)))
      : 0;

  const bigValue = hasCache ? `${persona.cache_hit_pct}%` : `${activePct}%`;
  const labelLine1 = hasCache
    ? t("缓存命中率")
    : dto.period_kind === "year"
      ? t("年度出勤率")
      : t("周期出勤率");
  const labelLine2 = hasCache
    ? t("(上下文复用)")
    : t("({active}/{total} 天)", {
        active: persona.active_days,
        total: persona.total_days,
      });

  const promptStyle = semantic?.vocabulary?.prompt_style ?? null;
  const detail1Label = t("单场均值");
  const detail1Value = `${formatCompact(persona.avg_tokens_per_session)} Tokens`;

  let detail2Label: string;
  let detail2Value: string;
  if (promptStyle && promptStyle.avg_prompt_chars > 0) {
    detail2Label = t("平均指令");
    detail2Value = t("{chars} 字", { chars: promptStyle.avg_prompt_chars });
  } else if (promptStyle && promptStyle.avg_turns_per_session > 0) {
    detail2Label = t("场均对话");
    detail2Value = t("{turns} 轮", { turns: promptStyle.avg_turns_per_session.toFixed(1) });
  } else if (!hideCost && dto.totals.cost != null && dto.totals.cost > 0) {
    detail2Label = t("估算费用");
    detail2Value = formatUsdAmount(dto.totals.cost);
  } else {
    detail2Label = t("覆盖项目");
    detail2Value = t("{count} 个项目", { count: persona.project_count });
  }

  return {
    title: t("协作默契"),
    englishTitle: "COOPERATION EFFICIENCY",
    bigValue,
    labelLine1,
    labelLine2,
    detail1Label,
    detail1Value,
    detail2Label,
    detail2Value,
  };
}

function briefBadgeFor(dto: ReportDto): string {
  const startY = dto.start_date.slice(0, 4);
  const startM = dto.start_date.slice(5, 7);
  const startD = dto.start_date.slice(8, 10);
  const endY = dto.end_date.slice(0, 4);
  const endM = dto.end_date.slice(5, 7);
  const endD = dto.end_date.slice(8, 10);
  if (dto.period_kind === "year") {
    return `${startY} REWIND`;
  }
  if (dto.period_kind === "month") {
    return `${startY}.${startM}`;
  }
  if (startY !== endY) {
    return `${startY.slice(2)}.${startM}–${endY.slice(2)}.${endM}`;
  }
  return `${startM}.${startD}–${endM}.${endD}`;
}

function briefPeriodCopy(kind: ReportPeriodKind): {
  title: string;
  heroKicker: string;
  personaKicker: string;
  rhythmTitle: string;
  rhythmEnglishTitle: string;
} {
  if (kind === "year") {
    return {
      title: t("年度 AI 协作档案"),
      heroKicker: t("年度累计吞吐 Tokens"),
      personaKicker: t("年度协作人格"),
      rhythmTitle: t("全年活跃节律"),
      rhythmEnglishTitle: "ANNUAL ACTIVITY RHYTHM",
    };
  }
  if (kind === "month") {
    return {
      title: t("月度 AI 协作档案"),
      heroKicker: t("本月累计吞吐 Tokens"),
      personaKicker: t("月度协作人格"),
      rhythmTitle: t("本月活跃节律"),
      rhythmEnglishTitle: "MONTHLY ACTIVITY RHYTHM",
    };
  }
  if (kind === "week") {
    return {
      title: t("本周 AI 协作档案"),
      heroKicker: t("本周累计吞吐 Tokens"),
      personaKicker: t("本周协作人格"),
      rhythmTitle: t("本周活跃节律"),
      rhythmEnglishTitle: "WEEKLY ACTIVITY RHYTHM",
    };
  }
  return {
    title: t("周期 AI 协作档案"),
    heroKicker: t("周期累计吞吐 Tokens"),
    personaKicker: t("周期协作人格"),
    rhythmTitle: t("周期活跃节律"),
    rhythmEnglishTitle: "PERIOD ACTIVITY RHYTHM",
  };
}

function fallbackRhythmBars(dto: ReportDto): WrappedRhythmBar[] {
  const { days } = posterBars(dto);
  return days.map((bar, index) => ({
    key: `${index}-${bar.label}`,
    label: bar.label,
    tokens: bar.tokens,
    tokensLabel: formatCompact(bar.tokens),
    topSourceSlug: null,
    topSourceLabel: null,
    topSourceColor: null,
  }));
}

export function buildAnnualCompactViewModel(
  dto: ReportDto,
  wrapped: WrappedViewModel,
  semantic: ReportSemanticDto | null,
  options: { privacyMask: boolean; hideCost?: boolean; signature?: string },
): WrappedAnnualCompactViewModel | null {
  if (!dto.has_data || !dto.wrapped.persona) {
    return null;
  }
  const { privacyMask, hideCost = false } = options;
  const persona = dto.wrapped.persona;
  const year = dto.start_date.slice(0, 4);
  const longestStreak = dto.wrapped.rhythm?.longest_streak?.days ?? persona.longest_streak_days;
  const copy = briefPeriodCopy(dto.period_kind);
  const rewindBadge = briefBadgeFor(dto);
  const useHeatmap =
    (wrapped.rhythm?.layout === "year" || wrapped.rhythm?.layout === "custom_heatmap") &&
    (wrapped.rhythm.heatmapColumns.length ?? 0) > 0;
  const bars = useHeatmap
    ? []
    : wrapped.rhythm && wrapped.rhythm.bars.length > 0
      ? wrapped.rhythm.bars
      : fallbackRhythmBars(dto);
  const signature = displayShareSignature(options.signature);
  const footerLeftMeta =
    dto.period_kind === "year"
      ? `${WRAPPED_BRAND_LABEL} · ${year} REWIND`
      : `${WRAPPED_BRAND_LABEL} · ${wrapped.rangeLabel}`;

  return {
    periodKind: dto.period_kind,
    year,
    rewindBadge,
    title: copy.title,
    signature,
    inProgressLabel: dto.is_in_progress ? t("截至 {date}", { date: dto.end_date }) : null,
    privacyBadge: privacyMask ? t("LOCAL-FIRST · 已脱敏") : t("LOCAL-FIRST · 本机生成"),
    privacyActive: privacyMask,
    hero: {
      kicker: copy.heroKicker,
      totalTokensLabel: formatCompact(dto.totals.total_tokens),
      analogyLabel: tokenAnalogyLabel(dto.totals.total_tokens),
      activeDaysLabel: t("累计活跃 {days} 天", { days: persona.active_days }),
      sessionsLabel: t("共 {sessions} 场会话", {
        sessions: formatTokens(dto.totals.session_count),
      }),
      projectsLabel:
        persona.project_count > 0 ? t("{count} 个项目", { count: persona.project_count }) : null,
      persona: {
        id: persona.id,
        kicker: copy.personaKicker,
        title: wrapped.persona.title,
        englishTitle: PERSONA_ENGLISH_TITLES[persona.id],
        stars: computePersonaStars(wrapped),
      },
    },
    partners: buildPartnersBlock(dto, wrapped, privacyMask),
    highlight: buildHighlightBlock(dto, semantic),
    languageHabits: buildLanguageHabitsBlock(dto, wrapped, semantic, privacyMask),
    efficiency: buildEfficiencyBlock(dto, semantic, hideCost),
    rhythm: {
      title: copy.rhythmTitle,
      englishTitle: copy.rhythmEnglishTitle,
      longestStreakLabel: t("最长连续 {days} 天", { days: longestStreak }),
      heatmapColumns: useHeatmap ? (wrapped.rhythm?.heatmapColumns ?? []) : [],
      heatmapMonthLabels: useHeatmap ? (wrapped.rhythm?.heatmapMonthLabels ?? []) : [],
      bars,
      sourceMode: wrapped.rhythm?.sourceMode === true,
      cursorHeatmapOverlay: useHeatmap && wrapped.rhythm?.cursorHeatmapOverlay === true,
    },
    footer: {
      quote: wrapped.persona.closingQuote ?? personaAnnualQuote(persona.id, dto.period_kind),
      leftMeta: footerLeftMeta,
      rightMeta: t("本机离线生成 · 数据不出设备"),
    },
  };
}
