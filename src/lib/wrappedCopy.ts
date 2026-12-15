import { t } from "../i18n/runtime";
import type { PosterCursorAccount } from "../report/posterTypes";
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
import { formatCompact, formatUsdAmount, projectLabel, sourceLabel } from "./format";
import {
  cursorAccountCopy,
  hourLabel,
  inProgressAnnotation,
  namedModels,
  periodPhrases,
  periodRangeLabel,
  posterBars,
  type ReportViewOptions,
} from "./reportCopy";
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
  type WrappedHeatmapCell,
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
  type WrappedLanguageItem,
  type WrappedVocabularyTermItem,
  type WrappedVocabularyViewModel,
} from "./wrappedVocabularyCopy";

const CONSUMPTION_STORY_CARDS = new Set<ReportCardId>([
  "cover",
  "overview",
  "rhythm",
  "circadian",
  "late_night",
  "persona",
]);

export type WrappedSourceItem = {
  slug: string;
  label: string;
  pct: number;
  color: string;
};

export type WrappedProjectItem = {
  key: string;
  label: string;
  tokensLabel: string;
  sharePct: number;
};

export type WrappedViewModel = {
  enabledCards: ReportCardId[];
  narrativeApplied: boolean;
  kicker: string;
  rangeLabel: string;
  inProgressLabel: string | null;
  cover: {
    title: string;
    subtitle: string;
    totalTokensLabel: string;
    totalUnit: string;
    totalCostLabel: string | null;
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
  circadian: WrappedCircadianViewModel | null;
  lateNight: WrappedLateNightViewModel | null;
  vocabulary: WrappedVocabularyViewModel | null;
  themes: WrappedThemesViewModel | null;
  debugStory: WrappedDebugStoryViewModel | null;
  humanMoments: WrappedHumanMomentsViewModel | null;
  persona: {
    id: ReportPersonaId;
    title: string;
    description: string;
    chronotypeTitle: string;
    traits: string[];
    kpis: WrappedKpiItem[];
    rhythmBars: { label: string; tokens: number }[];
    rhythmLabel: string;
    footerTag: string | null;
    closingQuote: string | null;
  };
};

export function wrappedCardLabel(cardId: ReportCardId): string {
  switch (cardId) {
    case "cover":
      return t("开篇");
    case "overview":
      return t("总览");
    case "persona":
      return t("编程人格");
    case "rhythm":
      return t("节奏");
    case "circadian":
      return t("生物钟");
    case "late_night":
      return t("深夜时刻");
    case "vocabulary":
      return t("高频词");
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
        title: t("多源编排者"),
        description: t("熟练调度多款 AI 编程工具，按任务气质切换趁手兵器。"),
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

export function personaTraitCopy(trait: ReportPersonaTrait): string {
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
  const rhythm = buildRhythmViewModel(dto, dto.wrapped.rhythm);
  const circadian = buildCircadianViewModel(dto.wrapped.circadian);
  const lateNight = buildLateNightViewModel(dto.wrapped.late_night, privacyMask);
  const vocabulary = buildVocabularyViewModel(semantic, privacyMask);
  const themes = buildThemesViewModel(semantic, privacyMask);
  const debugStory = buildDebugStoryViewModel(semantic, privacyMask);
  const humanMoments = buildHumanMomentsViewModel(semantic, privacyMask);

  const enabledCards = dto.wrapped.cards_manifest
    .filter((item) => {
      if (!item.enabled || !CONSUMPTION_STORY_CARDS.has(item.id)) {
        return false;
      }
      if (item.id === "rhythm") return rhythm != null;
      if (item.id === "circadian") return circadian != null;
      if (item.id === "late_night") return lateNight != null;
      return true;
    })
    .map((item) => item.id);
  const semanticCardsToInsert: ReportCardId[] = [];
  if (vocabulary) semanticCardsToInsert.push("vocabulary");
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
    dto.totals.cost != null && dto.totals.cost > 0 ? formatUsdAmount(dto.totals.cost) : null;
  const sources: WrappedSourceItem[] = dto.sources.map((slice, index) => ({
    slug: slice.name,
    label: sourceLabel(slice.name),
    pct: slice.pct,
    color: sourceAccentColor(slice.name, index),
  }));
  const models = namedModels(dto.models);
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
    cover: {
      title: coverTitle,
      subtitle: t("{sessions} 场会话 · {days} 天活跃", {
        sessions: dto.totals.session_count,
        days: personaData.active_days,
      }),
      totalTokensLabel,
      totalUnit: phrases.totalUnit,
      totalCostLabel,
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
      cursorAccount: cursorAccountCopy(dto.cursor_account),
    },
    rhythm,
    circadian,
    lateNight,
    vocabulary,
    themes,
    debugStory,
    humanMoments,
    persona: {
      id: personaData.id,
      title: personaText.title,
      description: personaText.description,
      chronotypeTitle,
      traits: personaData.traits.map(personaTraitCopy),
      kpis: personaKpis,
      rhythmBars,
      rhythmLabel: barsTitle,
      footerTag,
      closingQuote: null,
    },
  };

  return applyNarrativeOverlay(base, narrative);
}
