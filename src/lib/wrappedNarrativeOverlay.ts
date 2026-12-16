import type { ReportNarrativeDto } from "../types";
import type { WrappedViewModel } from "./wrappedCopy";

function nonEmpty(value: string | null | undefined): string | null {
  if (typeof value !== "string") {
    return null;
  }
  const trimmed = value.trim();
  return trimmed.length > 0 ? trimmed : null;
}

/**
 * 将 Stage 3 可选 AI 叙事增强文案叠加到 `WrappedViewModel` 对应文案槽位（ADR 0039）。
 *
 * 严格约束：
 * - 绝不改动任何确定性数字（token、费用、占比、会话数、连击、热力图、生物钟、轮次、报错数等）；
 * - 任一 Call 回退（为 `null`）时，该区块原封不动保留纯本地确定性文案；
 * - 人类发言原话 `quote` 与日期/来源/项目标签保持确定性脱敏文本，仅润色标签与点评。
 */
export function applyNarrativeOverlay(
  base: WrappedViewModel,
  narrative: ReportNarrativeDto | null | undefined,
): WrappedViewModel {
  if (!narrative) {
    return base;
  }

  let applied = false;

  // Call 1：探索方向标题/短评与阶段演进摘要
  let nextThemes = base.themes;
  if (base.themes && narrative.themes) {
    const nt = narrative.themes;
    const byId = new Map(nt.themes.map((item) => [item.id, item]));
    const updatedThemes = base.themes.themes.map((cluster) => {
      const match = byId.get(cluster.id);
      if (!match) {
        return cluster;
      }
      const nextTitle = nonEmpty(match.title);
      const nextSummary = nonEmpty(match.summary);
      if (!nextTitle && !nextSummary) {
        return cluster;
      }
      applied = true;
      return {
        ...cluster,
        title: nextTitle ?? cluster.title,
        summary: nextSummary ?? cluster.summary,
      };
    });
    const updatedTitleById = new Map(updatedThemes.map((item) => [item.id, item.title]));
    const updatedEvolution = base.themes.evolution.map((slot) => {
      if (!slot.dominantThemeId) {
        return slot;
      }
      const mappedTitle = updatedTitleById.get(slot.dominantThemeId);
      if (!mappedTitle || mappedTitle === slot.dominantTitle) {
        return slot;
      }
      return { ...slot, dominantTitle: mappedTitle };
    });
    const nextSectionTitle = nonEmpty(nt.section_title);
    const nextEvolutionSummary = nonEmpty(nt.evolution_summary);
    if (nextSectionTitle || nextEvolutionSummary) {
      applied = true;
    }
    nextThemes = {
      ...base.themes,
      title: nextSectionTitle ?? base.themes.title,
      subtitle: nextEvolutionSummary ?? base.themes.subtitle,
      themes: updatedThemes,
      evolution: updatedEvolution,
    };
  }

  // Call 2：排障三幕剧润色与人类高光点评
  let nextDebugStory = base.debugStory;
  let nextHumanMoments = base.humanMoments;
  if (narrative.highlights) {
    const nh = narrative.highlights;
    if (base.debugStory && nh.debug_story) {
      const nd = nh.debug_story;
      const actsByKind = new Map(nd.acts.map((act) => [act.kind, act]));
      const updatedActs = base.debugStory.acts.map((act) => {
        const match = actsByKind.get(act.kind);
        if (!match) {
          return act;
        }
        const nextActTitle = nonEmpty(match.title);
        const nextNarration = nonEmpty(match.narration);
        if (!nextActTitle && !nextNarration) {
          return act;
        }
        applied = true;
        return {
          ...act,
          title: nextActTitle ?? act.title,
          excerpt: nextNarration ?? act.excerpt,
        };
      });
      const nextTitle = nonEmpty(nd.title);
      const nextSubtitle = nonEmpty(nd.subtitle);
      const nextVerdictTitle = nonEmpty(nd.verdict_title);
      const nextVerdictSummary = nonEmpty(nd.verdict_summary);
      if (nextTitle || nextSubtitle || nextVerdictTitle || nextVerdictSummary) {
        applied = true;
      }
      nextDebugStory = {
        ...base.debugStory,
        title: nextTitle ?? base.debugStory.title,
        subtitle: nextSubtitle ?? base.debugStory.subtitle,
        verdict: {
          ...base.debugStory.verdict,
          title: nextVerdictTitle ?? base.debugStory.verdict.title,
          summary: nextVerdictSummary ?? base.debugStory.verdict.summary,
        },
        acts: updatedActs,
      };
    }

    if (base.humanMoments) {
      const momentsById = new Map(nh.human_moments.map((item) => [item.id, item]));
      const applyMomentOverlay = (
        items: typeof base.humanMoments.moments,
      ): typeof base.humanMoments.moments =>
        items.map((moment) => {
          const match = momentsById.get(moment.id);
          if (!match) {
            return moment;
          }
          const nextBadge = nonEmpty(match.badge);
          const nextNote = nonEmpty(match.note);
          if (!nextBadge && !nextNote) {
            return moment;
          }
          applied = true;
          return {
            ...moment,
            badge: nextBadge ?? moment.badge,
            note: nextNote ?? moment.note,
          };
        });
      const updatedMoments = applyMomentOverlay(base.humanMoments.moments);
      const updatedMeltdowns = applyMomentOverlay(base.humanMoments.meltdowns);
      const nextMomentsTitle = nonEmpty(nh.human_moments_title);
      const nextMomentsSubtitle = nonEmpty(nh.human_moments_subtitle);
      if (nextMomentsTitle || nextMomentsSubtitle) {
        applied = true;
      }
      nextHumanMoments = {
        ...base.humanMoments,
        title: nextMomentsTitle ?? base.humanMoments.title,
        subtitle: nextMomentsSubtitle ?? base.humanMoments.subtitle,
        moments: updatedMoments,
        meltdowns: updatedMeltdowns,
      };
    }
  }

  // Call 3：编程人格称号、特质文案与收官金句
  let nextPersona = base.persona;
  let nextVocabulary = base.vocabulary;
  if (narrative.persona) {
    const np = narrative.persona;
    const habits = nonEmpty(np.language_habits);
    if (nextVocabulary?.intentSummary && habits && habits.length <= 90 && !/[0-9%“”「」"]/.test(habits)) {
      nextVocabulary = {
        ...nextVocabulary,
        promptStyle: { ...nextVocabulary.promptStyle, description: habits },
      };
      applied = true;
    }
    const nextTitle = nonEmpty(np.title);
    const nextDescription = nonEmpty(np.description);
    const nextClosingQuote = nonEmpty(np.closing_quote);
    const cleanedTraits = np.traits.map((item) => item.trim()).filter((item) => item.length > 0);
    if (nextTitle || nextDescription || nextClosingQuote || cleanedTraits.length > 0) {
      applied = true;
    }
    nextPersona = {
      ...base.persona,
      title: nextTitle ?? base.persona.title,
      description: nextDescription ?? base.persona.description,
      traits: cleanedTraits.length > 0 ? cleanedTraits.slice(0, 4) : base.persona.traits,
      closingQuote: nextClosingQuote ?? base.persona.closingQuote,
    };
  }

  if (!applied) {
    return base;
  }

  return {
    ...base,
    narrativeApplied: true,
    vocabulary: nextVocabulary,
    themes: nextThemes,
    debugStory: nextDebugStory,
    humanMoments: nextHumanMoments,
    persona: nextPersona,
  };
}
