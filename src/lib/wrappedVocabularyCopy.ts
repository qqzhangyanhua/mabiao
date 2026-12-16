import { t } from "../i18n/runtime";
import type {
  ReportFrequentPromptKind,
  ReportPeriodKind,
  ReportPromptStyleId,
  ReportSemanticCoverage,
  ReportSemanticDto,
} from "../types";
import { sourceLabel } from "./format";
import { annualIntentSummary } from "./wrappedAnnualCopy";
import type { WrappedKpiItem } from "./wrappedTemporalCopy";

export type WrappedVocabularyTermItem = {
  key: string;
  label: string;
  count: number;
  sessionCount: number;
  weightTier: 1 | 2 | 3;
  detailLabel: string;
};

export type WrappedCatchphraseItem = {
  id: string;
  label: string;
  count: number;
  sessionCount: number;
};

export type WrappedFrequentPromptItem = {
  label: string;
  kind: ReportFrequentPromptKind;
  count: number;
  sessionCount: number;
};

export type WrappedSlashCommandItem = {
  command: string;
  count: number;
  sessionCount: number;
};

export type WrappedDialogueHabitsItem = {
  totalUserTurns: number;
  assistantTurnCount: number;
  nudgePct: number;
  slashCommandCount: number;
  longestSessionTurns: number;
  kpis: WrappedKpiItem[];
};

export type WrappedLanguageItem = {
  name: string;
  count: number;
  sessionCount: number;
  sharePct: number;
};

export type WrappedVocabularyViewModel = {
  title: string;
  subtitle: string;
  intentSummary: string | null;
  coverageNote: string;
  filteredNote: string | null;
  terms: WrappedVocabularyTermItem[];
  catchphrases: WrappedCatchphraseItem[];
  aiCatchphrases: WrappedCatchphraseItem[];
  frequentPrompts: WrappedFrequentPromptItem[];
  slashCommands: WrappedSlashCommandItem[];
  dialogueHabits: WrappedDialogueHabitsItem | null;
  languages: WrappedLanguageItem[];
  promptStyle: {
    id: ReportPromptStyleId;
    title: string;
    description: string;
    kpis: WrappedKpiItem[];
  };
};

export function promptStyleCopy(id: ReportPromptStyleId): { title: string; description: string } {
  switch (id) {
    case "concise_commander":
      return {
        title: t("简短指令型"),
        description: t("直击要害、言简意赅，习惯用高密度短指令驱动 AI 快速落地。"),
      };
    case "detailed_architect":
      return {
        title: t("详尽架构型"),
        description: t("乐于一次交代完整背景与约束条件，用结构化说明减少返工。"),
      };
    case "curious_explorer":
      return {
        title: t("追问探索型"),
        description: t("高频追问「为什么」与实现机制，在对话中一边构建一边刨根问底。"),
      };
    case "polite_collaborator":
      return {
        title: t("礼貌协作型"),
        description: t("习惯像结对伙伴一样沟通，用清晰礼貌的协作语气推进每一步。"),
      };
    case "iterative_refiner":
      return {
        title: t("渐进打磨型"),
        description: t("节奏均衡、小步快跑，围绕反馈持续微调直到细节达标。"),
      };
    default: {
      const exhausted: never = id;
      return exhausted;
    }
  }
}

function clampTier(raw: number): 1 | 2 | 3 {
  if (raw >= 3) return 3;
  if (raw === 2) return 2;
  return 1;
}

function filteredTurnsCount(coverage: ReportSemanticCoverage): number {
  const { filter_summary: summary } = coverage;
  return (
    summary.filtered_slash_commands +
    summary.filtered_template_turns +
    summary.filtered_mechanical_turns
  );
}

/** 将 Stage 2 语义 DTO 映射为前端 `vocabulary` 卡片 ViewModel；零正则 0ms 切换隐私打码字段。 */
export function buildVocabularyViewModel(
  semantic: ReportSemanticDto | null | undefined,
  privacyMask: boolean,
  periodKind?: ReportPeriodKind,
): WrappedVocabularyViewModel | null {
  if (!semantic?.vocabulary) {
    return null;
  }
  const enabled = semantic.cards_manifest.some(
    (item) => item.id === "vocabulary" && item.enabled,
  );
  const isAnnual = periodKind === "year";
  if (!enabled || (!isAnnual && semantic.vocabulary.top_terms.length === 0)) {
    return null;
  }

  const { vocabulary, coverage } = semantic;
  const style = promptStyleCopy(vocabulary.prompt_style.id);
  const filteredCount = filteredTurnsCount(coverage);

  const topTerms = isAnnual ? [] : vocabulary.top_terms;
  const terms: WrappedVocabularyTermItem[] = topTerms.map((term) => {
    const label = privacyMask ? term.text.privacy : term.text.baseline;
    return {
      key: term.key,
      label,
      count: term.count,
      sessionCount: term.session_count,
      weightTier: clampTier(term.weight_tier),
      detailLabel: t("提及 {count} 次 · 跨 {sessions} 场会话", {
        count: term.count,
        sessions: term.session_count,
      }),
    };
  });

  const catchphrases: WrappedCatchphraseItem[] = vocabulary.catchphrases.map((item) => ({
    id: item.id,
    label: privacyMask ? item.text.privacy : item.text.baseline,
    count: item.count,
    sessionCount: item.session_count,
  }));

  const aiCatchphrases: WrappedCatchphraseItem[] = (vocabulary.ai_catchphrases ?? []).map(
    (item) => ({
      id: item.id,
      label: privacyMask ? item.text.privacy : item.text.baseline,
      count: item.count,
      sessionCount: item.session_count,
    }),
  );

  const frequentPrompts: WrappedFrequentPromptItem[] = (vocabulary.frequent_prompts ?? []).map(
    (item) => ({
      label: privacyMask ? item.text.privacy : item.text.baseline,
      kind: item.kind,
      count: item.count,
      sessionCount: item.session_count,
    }),
  );

  const slashCommands: WrappedSlashCommandItem[] = (vocabulary.slash_commands ?? []).map(
    (item) => ({
      command: privacyMask ? item.command.privacy : item.command.baseline,
      count: item.count,
      sessionCount: item.session_count,
    }),
  );

  const rawHabits = vocabulary.dialogue_habits ?? null;
  const dialogueHabits: WrappedDialogueHabitsItem | null = rawHabits
    ? {
        totalUserTurns: rawHabits.total_user_turns,
        assistantTurnCount: rawHabits.assistant_turn_count,
        nudgePct: rawHabits.nudge_pct,
        slashCommandCount: rawHabits.slash_command_count,
        longestSessionTurns: rawHabits.longest_session_turns,
        kpis: [
          {
            label: t("均句长度"),
            value: t("{chars} 字", { chars: vocabulary.prompt_style.avg_prompt_chars }),
          },
          {
            label: t("追问比例"),
            value: `${vocabulary.prompt_style.question_pct}%`,
          },
          rawHabits.longest_session_turns > 1
            ? {
                label: t("最长单场"),
                value: t("{n} 轮", { n: rawHabits.longest_session_turns }),
              }
            : {
                label: t("有效轮次"),
                value: String(vocabulary.prompt_style.kept_turn_count),
              },
        ],
      }
    : null;

  const languages: WrappedLanguageItem[] = vocabulary.languages.map((lang) => ({
    name: lang.name,
    count: lang.count,
    sessionCount: lang.session_count,
    sharePct: lang.share_pct,
  }));

  const coverageNote = coverage.is_sampled
    ? t("从 {ready} 场已索引会话分层抽样 {sampled} 场", {
        ready: coverage.ready_sessions,
        sampled: coverage.sampled_sessions,
      })
    : t("基于本机 {sampled} 场已索引对话", {
        sampled: coverage.sampled_sessions,
      });

  const filteredNote =
    filteredCount > 0
      ? t("已过滤 {count} 条常规命令与机械轮次", { count: filteredCount })
      : null;

  const kpis: WrappedKpiItem[] = dialogueHabits
    ? dialogueHabits.kpis
    : [
        {
          label: t("均句长度"),
          value: t("{chars} 字", { chars: vocabulary.prompt_style.avg_prompt_chars }),
        },
        {
          label: t("追问比例"),
          value: `${vocabulary.prompt_style.question_pct}%`,
        },
        {
          label: t("有效轮次"),
          value: String(vocabulary.prompt_style.kept_turn_count),
        },
      ];

  const annual = semantic.distilled_pack.annual_dialogue;
  const intentSummary = annual ? annualIntentSummary(annual) : null;
  return {
    title: isAnnual || intentSummary ? t("高频意图与语言习惯") : t("高频词与口头禅"),
    intentSummary,
    subtitle: isAnnual
      ? style.description
      : t("只读本机已索引用户提问，提炼你的高频技术语汇与表达习惯。"),
    coverageNote,
    filteredNote,
    terms,
    catchphrases,
    aiCatchphrases,
    frequentPrompts,
    slashCommands,
    dialogueHabits,
    languages,
    promptStyle: {
      id: vocabulary.prompt_style.id,
      title: style.title,
      description: style.description,
      kpis,
    },
  };
}

/** 报告页非阻塞覆盖率/无正文/待补建轻提示文案；全部就绪且未抽样且无无正文来源时返回 `null`。 */
export function semanticCoverageHint(
  semantic: ReportSemanticDto | null | undefined,
): string | null {
  if (!semantic) {
    return null;
  }
  const { coverage } = semantic;
  const parts: string[] = [];

  if (coverage.is_sampled) {
    parts.push(
      t("已从 {ready} 场已索引会话分层抽样 {sampled} 场", {
        ready: coverage.ready_sessions,
        sampled: coverage.sampled_sessions,
      }),
    );
  }
  if (coverage.unready_sessions > 0) {
    parts.push(
      t("{count} 场会话尚未完成正文索引，已自动跳过", {
        count: coverage.unready_sessions,
      }),
    );
  }
  if (coverage.bodyless_source_count > 0) {
    const names = coverage.bodyless_sources.map((slug) => sourceLabel(slug)).join(" / ");
    parts.push(
      t("{sources} 本机不存对话正文，仅计入消耗指标", {
        sources: names,
      }),
    );
  }
  const anySemanticCard = Boolean(
    semantic.vocabulary || semantic.themes || semantic.debug_story || semantic.human_moments,
  );
  if (!anySemanticCard) {
    if (coverage.ready_sessions === 0) {
      parts.push(t("当前周期暂无已索引对话正文，已自动隐藏对话语义卡片"));
    } else {
      parts.push(t("当前周期有效对话样本较少，已自动隐藏高频词卡片"));
    }
  }

  return parts.length > 0 ? parts.join(" · ") : null;
}
