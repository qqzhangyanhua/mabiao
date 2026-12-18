import { t } from "../i18n/runtime";
import { formatSourceSharePct, type PosterCursorAccount } from "../report/posterTypes";
import type {
  ReportCardId,
  ReportDto,
  ReportNarrativeDto,
  ReportPeriodKind,
  ReportPersonaId,
  ReportPersonaTrait,
  ReportSemanticDto,
} from "../types";
import { applyNarrativeOverlay } from "./wrappedNarrativeOverlay";
import {
  annualDialogueTraits,
  buildAnnualReviewViewModel,
  type WrappedAnnualReviewViewModel,
} from "./wrappedAnnualCopy";
import {
  buildAnnualJourneyViewModel,
  buildAnnualMomentsViewModel,
  type WrappedAnnualJourneyViewModel,
  type WrappedAnnualMomentsViewModel,
} from "./wrappedAnnualCards";
import { buildMetricCards, isReportMetricCard, reportMetricLabel, type WrappedMetricCards } from "./wrappedMetricCopy";
import { formatCompact, formatUsdAmount, projectLabel, sourceLabel } from "./format";
import {
  cursorAccountCopy,
  hourLabel,
  inProgressAnnotation,
  periodPhrases,
  periodRangeLabel,
  posterBars,
  resolvedModels,
  tokenAnalogyLabel,
  type ReportViewOptions,
} from "./reportCopy";
import { displayShareSignature } from "./sharePreference";
import {
  buildCircadianViewModel,
  buildLateNightViewModel,
  buildRhythmViewModel,
  chronotypeCopy,
  sourceAccentColor,
  type WrappedCircadianViewModel,
  type WrappedKpiItem,
  type WrappedLateNightViewModel,
  type WrappedRhythmViewModel,
} from "./wrappedTemporalCopy";

export {
  chronotypeCopy,
  type WrappedCalendarCell,
  type WrappedCircadianHour,
  type WrappedCircadianViewModel,
  type WrappedDaySourceItem,
  type WrappedHeatmapCell,
  type WrappedHeatmapSourceItem,
  type WrappedKpiItem,
  type WrappedLateNightViewModel,
  type WrappedRhythmBar,
  type WrappedRhythmLayout,
  type WrappedRhythmViewModel,
} from "./wrappedTemporalCopy";

import {
  buildDebugStoryViewModel,
  buildHumanMomentsViewModel,
  buildThemesViewModel,
  type WrappedDebugStoryViewModel,
  type WrappedHumanMomentsViewModel,
  type WrappedThemesViewModel,
} from "./wrappedSemanticCopy";

export {
  buildDebugStoryViewModel,
  buildHumanMomentsViewModel,
  buildThemesViewModel,
  debugActCopy,
  debugVerdictCopy,
  humanMomentTagCopy,
  selectCardHumanMoments,
  themeDomainCopy,
  type WrappedDebugActItem,
  type WrappedDebugStoryViewModel,
  type WrappedHumanMomentCardItem,
  type WrappedHumanMomentsViewModel,
  type WrappedThemeEvolutionBucket,
  type WrappedThemeItem,
  type WrappedThemeProjectItem,
  type WrappedThemesViewModel,
} from "./wrappedSemanticCopy";

import {
  buildVocabularyViewModel,
  type WrappedVocabularyViewModel,
} from "./wrappedVocabularyCopy";

export {
  buildVocabularyViewModel,
  promptStyleCopy,
  semanticCoverageHint,
  type WrappedCatchphraseItem,
  type WrappedDialogueHabitsItem,
  type WrappedFrequentPromptItem,
  type WrappedLanguageItem,
  type WrappedSlashCommandItem,
  type WrappedVocabularyTermItem,
  type WrappedVocabularyViewModel,
} from "./wrappedVocabularyCopy";

export {
  buildAnnualJourneyViewModel,
  buildAnnualMomentsViewModel,
  type WrappedAnnualJourneyViewModel,
  type WrappedAnnualMedalItem,
  type WrappedAnnualMomentsViewModel,
  type WrappedAnnualPartnerItem,
} from "./wrappedAnnualCards";

const CONSUMPTION_STORY_CARDS = new Set<ReportCardId>([
  "cover",
  "overview",
  "rhythm",
  "annual_review",
  "annual_moments",
  "annual_journey",
  "cost_cache",
  "response_speed",
  "circadian",
  "late_night",
  "persona",
]);

export type WrappedSourceItem = {
  slug: string;
  label: string;
  pct: number;
  pctLabel: string;
  color: string;
};

export type WrappedProjectItem = {
  key: string;
  label: string;
  tokensLabel: string;
  sharePct: number;
};

export type WrappedPersonaSpectrumItem = {
  key: "orchestration" | "depth" | "night_flow" | "cache_craft" | "cadence";
  label: string;
  score: number;
};

export type WrappedViewModel = {
  enabledCards: ReportCardId[];
  narrativeApplied: boolean;
  kicker: string;
  rangeLabel: string;
  inProgressLabel: string | null;
  signature: string | null;
  cover: {
    title: string;
    subtitle: string;
    totalTokensLabel: string;
    totalUnit: string;
    totalCostLabel: string | null;
    analogyLabel: string;
    sources: WrappedSourceItem[];
  };
  overview: {
    totalTokensLabel: string;
    totalUnit: string;
    totalCostLabel: string | null;
    kpis: WrappedKpiItem[];
    longKpis: WrappedKpiItem[];
    sources: WrappedSourceItem[];
    models: string[];
    projects: WrappedProjectItem[];
    cursorAccount: PosterCursorAccount | null;
  };
  rhythm: WrappedRhythmViewModel | null;
  annualReview: WrappedAnnualReviewViewModel | null;
  annualMoments: WrappedAnnualMomentsViewModel | null;
  annualJourney: WrappedAnnualJourneyViewModel | null;
  metricCards: WrappedMetricCards;
  circadian: WrappedCircadianViewModel | null;
  lateNight: WrappedLateNightViewModel | null;
  vocabulary: WrappedVocabularyViewModel | null;
  themes: WrappedThemesViewModel | null;
  debugStory: WrappedDebugStoryViewModel | null;
  humanMoments: WrappedHumanMomentsViewModel | null;
  persona: {
    id: ReportPersonaId;
    badgeLabel: string;
    title: string;
    description: string;
    secondaryBadge: string | null;
    chronotypeTitle: string;
    loadoutLabel: string | null;
    spectrum: WrappedPersonaSpectrumItem[];
    traits: string[];
    kpis: WrappedKpiItem[];
    rhythmBars: { label: string; tokens: number }[];
    rhythmLabel: string;
    footerTag: string | null;
    closingQuote: string | null;
  };
};

export function wrappedCardLabel(cardId: ReportCardId, data: WrappedViewModel): string {
  if (isReportMetricCard(cardId)) return reportMetricLabel(cardId);
  switch (cardId) {
    case "cover":
      return t("开篇");
    case "overview":
      return t("总览");
    case "persona":
      return t("编程人格");
    case "rhythm":
      return t("节奏");
    case "annual_review":
      return t("年度变化");
    case "annual_moments":
      return t("年度高光");
    case "annual_journey":
      return t("AI 搭档羁绊");
    case "circadian":
      return t("生物钟");
    case "late_night":
      return t("深夜时刻");
    case "vocabulary":
      return data.vocabulary?.terms.length === 0 ? data.vocabulary.title : t("高频词");
    case "themes":
      return t("探索方向");
    case "debug_story":
      return t("排障三幕剧");
    case "human_moments":
      return t("人类高光");
    default: {
      const exhausted: never = cardId;
      return exhausted;
    }
  }
}

function coverTitleFor(kind: ReportPeriodKind, startDate: string): string {
  if (kind === "year") {
    return t("{year} 年度 AI 编程回顾", { year: startDate.slice(0, 4) });
  }
  if (kind === "month") {
    return t("月度 AI 编程回顾");
  }
  if (kind === "custom") {
    return t("周期 AI 编程回顾");
  }
  return t("本周 AI 编程回顾");
}

export function personaCopy(id: ReportPersonaId): { title: string; description: string } {
  switch (id) {
    case "night_architect":
      return {
        title: t("深夜架构师"),
        description: t("夜深人静时思维最清澈，凌晨是你与 AI 并肩攻坚的主场。"),
      };
    case "polyglot_orchestrator":
      return {
        title: t("AI 编排大师"),
        description: t("善于利用多个模型与 Agent 完成复杂任务，按任务气质精准切换趁手兵器。"),
      };
    case "deep_diver":
      return {
        title: t("深度潜航者"),
        description: t("偏好长上下文深度拉通，把复杂问题在单场会话里彻底啃透。"),
      };
    case "cache_alchemist":
      return {
        title: t("缓存炼金师"),
        description: t("上下文复用极为克制高效，用极高缓存命中率换取稳定产出。"),
      };
    case "sprint_builder":
      return {
        title: t("节奏推进者"),
        description: t("高频打卡、稳定推进，几乎每一天都有持续的构建足迹。"),
      };
    case "focused_craftsman":
      return {
        title: t("专注匠人"),
        description: t("节奏沉稳克制，把注意力集中在少数核心任务与主力工具上。"),
      };
    default: {
      const exhausted: never = id;
      return exhausted;
    }
  }
}

export function personaTraitCopy(trait: ReportPersonaTrait, privacyMask = false): string {
  switch (trait.kind) {
    case "active_cadence":
      return t("周期内 {active}/{total} 天保持活跃输出", {
        active: trait.active_days,
        total: trait.total_days,
      });
    case "longest_streak":
      return t("最长连续活跃 {days} 天", { days: trait.days });
    case "chronotype":
      return t("作息画像：{title}", { title: chronotypeCopy(trait.chronotype).title });
    case "night_owl_ratio":
      return t("凌晨 00:00 – 06:00 贡献了 {pct}% 的消耗", { pct: trait.night_pct });
    case "peak_focus_window":
      return t("主力火力集中在 {start} – {end}", {
        start: hourLabel(trait.start_hour),
        end: hourLabel(trait.end_hour),
      });
    case "source_diversity":
      return t("横跨 {count} 个来源，主力 {source} 占 {pct}%", {
        count: trait.source_count,
        source: sourceLabel(trait.top_source),
        pct: trait.top_source_pct,
      });
    case "model_diversity":
      return t("调度 {count} 款模型协同，主力 {model} 占 {pct}%", {
        count: trait.model_count,
        model: privacyMask ? trait.top_model.privacy : trait.top_model.baseline,
        pct: trait.top_model_pct,
      });
    case "single_source_loyalty":
      return t("专注主力来源 {source}（占比 {pct}%）", {
        source: sourceLabel(trait.source),
        pct: trait.pct,
      });
    case "cache_efficiency":
      return t("Prompt 缓存命中率达到 {pct}%", { pct: trait.cache_hit_pct });
    case "session_depth":
      return t("单场均值 {tokens} token（共 {sessions} 场会话）", {
        tokens: formatCompact(trait.avg_tokens),
        sessions: trait.session_count,
      });
    case "project_focus":
      return t("覆盖 {count} 个项目，头号项目占 {pct}%", {
        count: trait.project_count,
        pct: trait.top_project_pct,
      });
    default: {
      const exhausted: never = trait;
      return exhausted;
    }
  }
}

function buildPersonaSpectrumItems(
  dto: ReportDto,
  semantic: ReportSemanticDto | null,
): WrappedPersonaSpectrumItem[] {
  const persona = dto.wrapped.persona!;
  const raw = persona.spectrum;
  const clampScore = (val: number) => Math.max(0, Math.min(100, Math.round(val)));

  let orchestration: number;
  let depth: number;
  let nightFlow: number;
  let cacheCraft: number;
  let cadence: number;

  if (raw) {
    orchestration = clampScore(raw.orchestration);
    depth = clampScore(raw.depth);
    nightFlow = clampScore(raw.night_flow);
    cacheCraft = clampScore(raw.cache_craft);
    cadence = clampScore(raw.cadence);
  } else {
    const modelCount = Math.max(persona.model_count ?? 0, dto.models.length);
    const topSourcePct = dto.sources[0]?.pct ?? 100;
    const srcPts = Math.min(56, Math.max(0, persona.source_count - 1) * 28);
    const mdlPts = Math.min(42, Math.max(0, modelCount - 1) * 14);
    const balance = persona.source_count >= 2 ? Math.round((Math.min(60, Math.max(0, 100 - topSourcePct)) * 20) / 60) : 0;
    orchestration = clampScore(12 + srcPts + mdlPts + balance);
    depth = clampScore(
      10 + Math.min(88, Math.round((Math.min(600_000, Math.max(0, persona.avg_tokens_per_session)) * 85) / 500_000)),
    );
    nightFlow =
      persona.night_pct <= 0
        ? 6
        : clampScore(15 + Math.round((Math.min(45, persona.night_pct) * 85) / 35));
    const cachePct = persona.cache_hit_pct ?? 0;
    cacheCraft =
      cachePct <= 0
        ? 8
        : dto.totals.total_tokens < 100_000
          ? clampScore(Math.max(8, Math.round((cachePct * 55) / 100)))
          : clampScore(Math.max(8, cachePct));
    const activePct = persona.total_days > 0 ? (persona.active_days * 100) / persona.total_days : 0;
    cadence = clampScore(
      10 + Math.round((activePct * 75) / 100) + Math.round((Math.min(21, persona.longest_streak_days) * 25) / 14),
    );
  }

  const hasSubagentCalls = Boolean(
    semantic?.tool_skill_usage?.tools.some(
      (entry) => entry.item === "agent" && entry.calls[0] + entry.calls[1] > 0,
    ),
  );
  if (hasSubagentCalls) {
    orchestration = clampScore(Math.max(orchestration + 12, 68));
  }

  return [
    { key: "orchestration", label: t("多模编排"), score: orchestration },
    { key: "depth", label: t("长程深潜"), score: depth },
    { key: "night_flow", label: t("深夜心流"), score: nightFlow },
    { key: "cache_craft", label: t("缓存精算"), score: cacheCraft },
    { key: "cadence", label: t("持续连击"), score: cadence },
  ];
}

export function toWrappedViewModel(
  dto: ReportDto,
  options: ReportViewOptions = {},
  semantic: ReportSemanticDto | null = null,
  narrative: ReportNarrativeDto | null = null,
): WrappedViewModel | null {
  if (!dto.has_data || !dto.wrapped?.persona) {
    return null;
  }
  const privacyMask = options.privacyMask === true;
  const hideCost = options.hideCost === true;
  const rhythm = buildRhythmViewModel(dto, dto.wrapped.rhythm);
  const annualReview = buildAnnualReviewViewModel(dto);
  const annualMoments = buildAnnualMomentsViewModel(dto, privacyMask);
  const annualJourney = buildAnnualJourneyViewModel(dto, privacyMask);
  const metricCards = buildMetricCards(dto, semantic, privacyMask, hideCost);
  const circadian = buildCircadianViewModel(dto.wrapped.circadian);
  const lateNight = buildLateNightViewModel(dto.wrapped.late_night, privacyMask, dto.period_kind);
  const vocabulary = buildVocabularyViewModel(semantic, privacyMask, dto.period_kind);
  const themes = buildThemesViewModel(semantic, privacyMask);
  const debugStory = buildDebugStoryViewModel(semantic, privacyMask);
  const humanMoments = buildHumanMomentsViewModel(semantic, privacyMask);

  const enabledCards = dto.wrapped.cards_manifest
    .filter((item) => {
      if (!item.enabled || !CONSUMPTION_STORY_CARDS.has(item.id)) {
        return false;
      }
      if (item.id === "rhythm") return rhythm != null;
      if (item.id === "annual_review") return annualReview != null;
      if (item.id === "annual_moments") return annualMoments != null;
      if (item.id === "annual_journey") return annualJourney != null;
      if (isReportMetricCard(item.id)) return metricCards[item.id] != null;
      if (item.id === "circadian") return circadian != null;
      if (item.id === "late_night") return lateNight != null;
      return true;
    })
    .map((item) => item.id);
  if (annualReview) {
    const order: ReportCardId[] = [
      "cover",
      "overview",
      "annual_review",
      "rhythm",
      "annual_moments",
      "annual_journey",
      "circadian",
      "late_night",
      "cost_cache",
      "response_speed",
      "persona",
    ];
    enabledCards.sort((a, b) => order.indexOf(a) - order.indexOf(b));
  }
  const semanticCardsToInsert: ReportCardId[] = [];
  if (vocabulary) semanticCardsToInsert.push("vocabulary");
  if (metricCards.tool_skill_usage) semanticCardsToInsert.push("tool_skill_usage");
  if (themes) semanticCardsToInsert.push("themes");
  if (debugStory) semanticCardsToInsert.push("debug_story");
  if (humanMoments) semanticCardsToInsert.push("human_moments");
  if (semanticCardsToInsert.length > 0) {
    const personaIdx = enabledCards.indexOf("persona");
    if (personaIdx >= 0) {
      enabledCards.splice(personaIdx, 0, ...semanticCardsToInsert);
    } else {
      enabledCards.push(...semanticCardsToInsert);
    }
  }
  if (enabledCards.length === 0) {
    return null;
  }

  const phrases = periodPhrases(dto.period_kind);
  const coverTitle = coverTitleFor(dto.period_kind, dto.start_date);
  const totalTokensLabel = formatCompact(dto.totals.total_tokens);
  const totalCostLabel =
    !hideCost && dto.totals.cost != null && dto.totals.cost > 0
      ? formatUsdAmount(dto.totals.cost)
      : null;
  const sources: WrappedSourceItem[] = dto.sources
    .filter((slice) => slice.pct >= 0)
    .map((slice, index) => ({
      slug: slice.name,
      label: sourceLabel(slice.name),
      pct: slice.pct,
      pctLabel: formatSourceSharePct(slice.pct),
      color: sourceAccentColor(slice.name, index),
    }));
  const models = resolvedModels(dto.models, dto.wrapped.models, privacyMask);
  const projects: WrappedProjectItem[] = dto.wrapped.top_projects.slice(0, 4).map((project) => {
    const label = privacyMask ? project.alias : projectLabel(project.name);
    return {
      key: project.alias,
      label,
      tokensLabel: formatCompact(project.total_tokens),
      sharePct: project.share_pct,
    };
  });

  const personaData = dto.wrapped.persona;
  const personaText = personaCopy(personaData.id);
  const chronotypeTitle = chronotypeCopy(personaData.chronotype).title;
  const personaBadgeLabel =
    dto.period_kind === "year"
      ? t("{year} 年度开发人格", { year: dto.start_date.slice(0, 4) })
      : t("编程人格");
  const modelCount = Math.max(personaData.model_count ?? 0, models.length);
  const secondaryBadge =
    personaData.secondary_id && personaData.secondary_id !== personaData.id
      ? t("× {title}", { title: personaCopy(personaData.secondary_id).title })
      : vocabulary?.promptStyle
        ? t("× {title}", { title: vocabulary.promptStyle.title })
        : modelCount >= 3
          ? t("× {n} 模协同", { n: modelCount })
          : null;
  const topSourceLabel = personaData.top_source
    ? sourceLabel(personaData.top_source)
    : (sources[0]?.label ?? null);
  const topModelLabel = personaData.top_model
    ? privacyMask
      ? personaData.top_model.privacy
      : personaData.top_model.baseline
    : privacyMask
      ? null
      : (models[0] ?? null);
  const loadoutLabel =
    topSourceLabel && topModelLabel
      ? t("黄金装备 · {source} × {model}", { source: topSourceLabel, model: topModelLabel })
      : topSourceLabel
        ? t("主力 Agent · {source}", { source: topSourceLabel })
        : null;
  const spectrum = buildPersonaSpectrumItems(dto, semantic);
  const { days: rhythmBars, barsTitle } = posterBars(dto);
  const activeDaysText = `${personaData.active_days}/${personaData.total_days}`;
  const longestStreakText = t("{days} 天", { days: personaData.longest_streak_days });
  const sessionText = String(dto.totals.session_count);
  const avgTokensText = formatCompact(personaData.avg_tokens_per_session);

  const overviewKpis: WrappedKpiItem[] = [
    { label: t("会话数"), value: sessionText },
    { label: t("活跃天数"), value: activeDaysText },
  ];

  const longKpis: WrappedKpiItem[] = [
    { label: t("会话数"), value: sessionText },
    { label: t("活跃天数"), value: activeDaysText },
    { label: t("最长连击"), value: longestStreakText },
    { label: t("单场均值"), value: avgTokensText },
  ];

  const personaKpis: WrappedKpiItem[] = [
    { label: t("总消耗"), value: totalTokensLabel },
    totalCostLabel
      ? { label: t("估算费用"), value: totalCostLabel }
      : { label: t("单场均值"), value: avgTokensText },
    { label: t("活跃天数"), value: activeDaysText },
    { label: t("最长连击"), value: longestStreakText },
  ];

  const topProjectLabel = projects[0]?.label ?? null;
  const footerTag = topProjectLabel
    ? t("头号项目 · {name}", { name: topProjectLabel })
    : models[0]
      ? t("主力模型 · {name}", { name: models[0] })
      : null;

  const base: WrappedViewModel = {
    enabledCards,
    narrativeApplied: false,
    kicker: phrases.kicker,
    rangeLabel: periodRangeLabel(dto.start_date, dto.end_date, false),
    inProgressLabel: dto.is_in_progress ? inProgressAnnotation(dto.end_date) : null,
    signature: displayShareSignature(options.signature),
    cover: {
      title: coverTitle,
      subtitle: t("{sessions} 场会话 · {days} 天活跃", {
        sessions: dto.totals.session_count,
        days: personaData.active_days,
      }),
      totalTokensLabel,
      totalUnit: phrases.totalUnit,
      totalCostLabel,
      analogyLabel: tokenAnalogyLabel(dto.totals.total_tokens),
      sources,
    },
    overview: {
      totalTokensLabel,
      totalUnit: phrases.totalUnit,
      totalCostLabel,
      kpis: overviewKpis,
      longKpis,
      sources,
      models,
      projects,
      cursorAccount: cursorAccountCopy(dto.cursor_account, { privacyMask, hideCost }),
    },
    rhythm,
    annualReview,
    annualMoments,
    annualJourney,
    metricCards,
    circadian,
    lateNight,
    vocabulary,
    themes,
    debugStory,
    humanMoments,
    persona: {
      id: personaData.id,
      badgeLabel: personaBadgeLabel,
      title: personaText.title,
      description: personaText.description,
      secondaryBadge,
      chronotypeTitle,
      loadoutLabel,
      spectrum,
      traits: personaData.traits.map((trait) => personaTraitCopy(trait, privacyMask)),
      kpis: personaKpis,
      rhythmBars,
      rhythmLabel: barsTitle,
      footerTag,
      closingQuote: null,
    },
  };

  const result = applyNarrativeOverlay(base, narrative);
  const dialogue = semantic?.distilled_pack.annual_dialogue;
  if (dto.period_kind !== "year" || !dialogue || !vocabulary) return result;
  // 把本机统计排在 AI 短评之前，单卡和长图都能保留画像依据。
  const evidence = annualDialogueTraits(dialogue, vocabulary.promptStyle);
  const traits = [...new Set([...evidence, ...result.persona.traits])].slice(0, 4);
  return { ...result, persona: { ...result.persona, traits } };
}
