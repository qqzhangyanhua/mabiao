import { t } from "../i18n/runtime";
import type {
  ReportDebugActKind,
  ReportDebugVerdictId,
  ReportEvolutionGranularity,
  ReportHumanMomentItem,
  ReportHumanMomentTagId,
  ReportSemanticDto,
  ReportThemeDomainId,
} from "../types";
import { sourceLabel } from "./format";
import { hourLabel } from "./reportCopy";

export type WrappedThemeProjectItem = {
  alias: string;
  label: string;
  sessionCount: number;
};

export type WrappedThemeItem = {
  id: string;
  domain: ReportThemeDomainId;
  title: string;
  summary: string;
  color: string;
  sessionCount: number;
  sessionLabel: string;
  sharePct: number;
  keywords: string[];
  peakLabel: string | null;
  projects: WrappedThemeProjectItem[];
};

export type WrappedThemeEvolutionBucket = {
  bucket: string;
  totalSessions: number;
  dominantThemeId: string | null;
  dominantTitle: string | null;
  dominantColor: string | null;
  barPct: number;
};

export type WrappedThemesViewModel = {
  title: string;
  subtitle: string;
  clusteredNote: string;
  themes: WrappedThemeItem[];
  evolutionGranularity: ReportEvolutionGranularity;
  evolutionTitle: string | null;
  evolution: WrappedThemeEvolutionBucket[];
};

export type WrappedDebugActItem = {
  kind: ReportDebugActKind;
  stepLabel: string;
  title: string;
  turnBadge: string;
  excerpt: string;
};

export type WrappedDebugStoryViewModel = {
  title: string;
  subtitle: string;
  date: string;
  sourceLabel: string;
  projectLabel: string | null;
  statsLabel: string;
  candidateNote: string;
  verdict: {
    id: ReportDebugVerdictId;
    title: string;
    summary: string;
  };
  acts: WrappedDebugActItem[];
};

export type WrappedHumanMomentCardItem = {
  id: string;
  tag: ReportHumanMomentTagId;
  badge: string;
  note: string;
  quote: string;
  date: string;
  sourceLabel: string;
  projectLabel: string | null;
};

export type WrappedHumanMomentsViewModel = {
  title: string;
  subtitle: string;
  candidateNote: string;
  moments: WrappedHumanMomentCardItem[];
  meltdowns: WrappedHumanMomentCardItem[];
  meltdownCount: number;
  meltdownCountLabel: string | null;
};

export function themeDomainCopy(domain: ReportThemeDomainId): {
  title: string;
  summary: string;
  color: string;
} {
  switch (domain) {
    case "frontend_ui":
      return {
        title: t("前端与视觉交互"),
        summary: t("围绕界面布局、组件交互与视觉呈现持续打磨。"),
        color: "#a78bfa",
      };
    case "backend_api":
      return {
        title: t("后端接口与服务"),
        summary: t("聚焦路由接口、鉴权边界与服务端业务编排。"),
        color: "#38bdf8",
      };
    case "data_storage":
      return {
        title: t("数据存储与检索"),
        summary: t("深耕数据库表结构、索引检索、缓存与迁移稳定性。"),
        color: "#34d399",
      };
    case "systems_performance":
      return {
        title: t("系统性能与并发"),
        summary: t("深入并发安全、内存控制与底层运行效率调优。"),
        color: "#fb923c",
      };
    case "testing_quality":
      return {
        title: t("测试与质量守卫"),
        summary: t("用单测、边界用例与静态门禁稳住每次变更。"),
        color: "#4ade80",
      };
    case "debugging_ops":
      return {
        title: t("排障与稳定性"),
        summary: t("直面报错、崩溃与线上异常，一路追根溯源。"),
        color: "#f87171",
      };
    case "devops_build":
      return {
        title: t("工程构建与交付"),
        summary: t("打通构建流水线、容器打包与发布自动化。"),
        color: "#60a5fa",
      };
    case "ai_workflow":
      return {
        title: t("AI 工作流与上下文"),
        summary: t("探索 Agent 编排、提示词工程与上下文语义分析。"),
        color: "#c084fc",
      };
    case "architecture_refactor":
      return {
        title: t("架构设计与重构"),
        summary: t("厘清模块边界、数据契约与长期可维护结构。"),
        color: "#facc15",
      };
    case "general_engineering":
      return {
        title: t("综合工程探索"),
        summary: t("横跨多领域需求推进，持续把想法落地成代码。"),
        color: "#94a3b8",
      };
    default: {
      const exhausted: never = domain;
      return exhausted;
    }
  }
}

function evolutionTitleFor(granularity: ReportEvolutionGranularity): string | null {
  switch (granularity) {
    case "quarter":
      return t("季度演进 (Q1–Q4)");
    case "month_week":
      return t("月内周演进 (W1–W5)");
    case "month":
      return t("月度演进");
    case "none":
      return null;
    default: {
      const exhausted: never = granularity;
      return exhausted;
    }
  }
}

/** 将 Stage 2 `themes` 映射为前端卡片 ViewModel；零正则 0ms 切换隐私打码字段。 */
export function buildThemesViewModel(
  semantic: ReportSemanticDto | null | undefined,
  privacyMask: boolean,
): WrappedThemesViewModel | null {
  if (!semantic?.themes) {
    return null;
  }
  const enabled = semantic.cards_manifest.some((item) => item.id === "themes" && item.enabled);
  if (!enabled || semantic.themes.themes.length === 0) {
    return null;
  }

  const dto = semantic.themes;
  const themes: WrappedThemeItem[] = dto.themes.slice(0, 5).map((cluster) => {
    const meta = themeDomainCopy(cluster.domain);
    const peakLabel = cluster.peak_bucket
      ? t("高峰 {slot}", { slot: cluster.peak_bucket })
      : cluster.peak_hour != null
        ? t("高峰 {slot}", { slot: hourLabel(cluster.peak_hour) })
        : null;
    return {
      id: cluster.id,
      domain: cluster.domain,
      title: meta.title,
      summary: meta.summary,
      color: meta.color,
      sessionCount: cluster.session_count,
      sessionLabel: t("{count} 场会话", { count: cluster.session_count }),
      sharePct: cluster.share_pct,
      keywords: cluster.keywords.map((kw) => (privacyMask ? kw.privacy : kw.baseline)),
      peakLabel,
      projects: cluster.projects.map((proj) => ({
        alias: proj.alias,
        label: privacyMask ? proj.name.privacy : proj.name.baseline,
        sessionCount: proj.session_count,
      })),
    };
  });

  const themeById = new Map(themes.map((item) => [item.id, item]));
  const maxBucketSessions = Math.max(
    ...dto.evolution.map((point) => point.total_sessions),
    1,
  );
  const evolution: WrappedThemeEvolutionBucket[] =
    dto.evolution_granularity === "none"
      ? []
      : dto.evolution.map((point) => {
          const domTheme = point.dominant_theme_id
            ? themeById.get(point.dominant_theme_id)
            : undefined;
          const fallbackDomain = point.dominant_domain
            ? themeDomainCopy(point.dominant_domain)
            : null;
          return {
            bucket: point.bucket,
            totalSessions: point.total_sessions,
            dominantThemeId: point.dominant_theme_id,
            dominantTitle: domTheme?.title ?? fallbackDomain?.title ?? null,
            dominantColor: domTheme?.color ?? fallbackDomain?.color ?? null,
            barPct:
              point.total_sessions <= 0
                ? 0
                : Math.max(12, Math.round((point.total_sessions / maxBucketSessions) * 100)),
          };
        });

  return {
    title: t("探索方向与阶段演进"),
    subtitle: t("基于本机有效对话的本地 TF-IDF 聚类，呈现本周期核心探索方向。"),
    clusteredNote: t("覆盖 {count} 场聚类会话", { count: dto.clustered_sessions }),
    themes,
    evolutionGranularity: dto.evolution_granularity,
    evolutionTitle: evolutionTitleFor(dto.evolution_granularity),
    evolution,
  };
}

export function debugActCopy(kind: ReportDebugActKind): { stepLabel: string; title: string } {
  switch (kind) {
    case "setup":
      return { stepLabel: t("第一幕"), title: t("起因") };
    case "twist":
      return { stepLabel: t("第二幕"), title: t("转折") };
    case "resolution":
      return { stepLabel: t("第三幕"), title: t("破局") };
    default: {
      const exhausted: never = kind;
      return exhausted;
    }
  }
}

export function debugVerdictCopy(id: ReportDebugVerdictId): { title: string; summary: string } {
  switch (id) {
    case "marathon_debug":
      return {
        title: t("马拉松攻坚"),
        summary: t("历经多轮拉锯仍死磕到底，把难啃的硬骨头一点点拆解干净。"),
      };
    case "root_cause_hunter":
      return {
        title: t("根因猎手"),
        summary: t("没有止步于表面绕过，顺着日志与线索一路逼近真正根因。"),
      };
    case "clean_breakthrough":
      return {
        title: t("利落破局"),
        summary: t("从异常暴露到转向修正一气呵成，快速完成闭环验证。"),
      };
    case "late_night_rescue":
      return {
        title: t("深夜急诊室"),
        summary: t("在万籁俱寂的深夜稳住心态，亲手把现场救了回来。"),
      };
    default: {
      const exhausted: never = id;
      return exhausted;
    }
  }
}

/** 将 Stage 2 `debug_story` 映射为前端卡片 ViewModel；零正则 0ms 切换隐私打码字段。 */
export function buildDebugStoryViewModel(
  semantic: ReportSemanticDto | null | undefined,
  privacyMask: boolean,
): WrappedDebugStoryViewModel | null {
  if (!semantic?.debug_story) {
    return null;
  }
  const enabled = semantic.cards_manifest.some((item) => item.id === "debug_story" && item.enabled);
  const story = semantic.debug_story;
  if (!enabled || story.acts.length < 3) {
    return null;
  }

  const verdict = debugVerdictCopy(story.verdict_id);
  const projectLabel = story.project
    ? privacyMask
      ? story.project.privacy
      : story.project.baseline
    : null;

  return {
    title: t("硬核排障三幕剧"),
    subtitle: t("从多轮报错与定位对话中自动蒸馏出的本周期代表性排障实录。"),
    date: story.date,
    sourceLabel: sourceLabel(story.source),
    projectLabel,
    statsLabel: t("共 {turns} 轮对话 · {errors} 次报错信号", {
      turns: story.turn_count,
      errors: story.error_signal_count,
    }),
    candidateNote: t("本周期共识别 {count} 场排障会话", { count: story.candidate_count }),
    verdict: {
      id: story.verdict_id,
      title: verdict.title,
      summary: verdict.summary,
    },
    acts: story.acts.slice(0, 3).map((act) => {
      const copy = debugActCopy(act.kind);
      return {
        kind: act.kind,
        stepLabel: copy.stepLabel,
        title: copy.title,
        turnBadge: t("第 {turn} 轮", { turn: act.turn_index }),
        excerpt: privacyMask ? act.excerpt.privacy : act.excerpt.baseline,
      };
    }),
  };
}

export function humanMomentTagCopy(tag: ReportHumanMomentTagId): { badge: string; note: string } {
  switch (tag) {
    case "eureka":
      return {
        badge: t("破案狂喜"),
        note: t("苦尽甘来的那一秒，快乐隔着屏幕都能溢出来。"),
      };
    case "plot_twist":
      return {
        badge: t("剧情反转"),
        note: t("以为走到了死胡同，结果真相就在转身处。"),
      };
    case "soul_question":
      return {
        badge: t("灵魂发问"),
        note: t("一句直击本质的追问，往往比十轮试错更管用。"),
      };
    case "strict_constraint":
      return {
        badge: t("铁律护栏"),
        note: t("底线划得清清楚楚，绝不给 AI 自由发挥埋雷的机会。"),
      };
    case "humorous_banter":
      return {
        badge: t("人类吐槽"),
        note: t("真实情绪拉满，证明键盘背后坐着活生生的工程师。"),
      };
    case "meltdown":
      return {
        badge: t("破防瞬间"),
        note: t("这句吐槽，值得回头看看当时卡在哪儿。"),
      };
    default: {
      const exhausted: never = tag;
      return exhausted;
    }
  }
}

function mapHumanMomentItem(
  item: ReportHumanMomentItem,
  privacyMask: boolean,
): WrappedHumanMomentCardItem {
  const copy = humanMomentTagCopy(item.tag);
  return {
    id: item.id,
    tag: item.tag,
    badge: copy.badge,
    note: copy.note,
    quote: privacyMask ? item.quote.privacy : item.quote.baseline,
    date: item.date,
    sourceLabel: sourceLabel(item.source),
    projectLabel: item.project
      ? privacyMask
        ? item.project.privacy
        : item.project.baseline
      : null,
  };
}

/** 将 Stage 2 `human_moments` 映射为前端卡片 ViewModel；零正则 0ms 切换隐私打码字段。 */
export function buildHumanMomentsViewModel(
  semantic: ReportSemanticDto | null | undefined,
  privacyMask: boolean,
): WrappedHumanMomentsViewModel | null {
  if (!semantic?.human_moments) {
    return null;
  }
  const enabled = semantic.cards_manifest.some(
    (item) => item.id === "human_moments" && item.enabled,
  );
  const dto = semantic.human_moments;
  const moments = dto.moments.slice(0, 3).map((item) => mapHumanMomentItem(item, privacyMask));
  const meltdowns = (dto.meltdown_moments ?? [])
    .slice(0, 2)
    .map((item) => mapHumanMomentItem(item, privacyMask));
  if (!enabled || (moments.length === 0 && meltdowns.length === 0)) {
    return null;
  }

  const meltdownCount = Math.max(dto.meltdown_count ?? 0, meltdowns.length);
  const meltdownOnly = moments.length === 0 && meltdowns.length > 0;

  return {
    title: meltdownOnly ? t("用户破防瞬间") : t("有趣人类发言录"),
    subtitle: meltdownOnly
      ? t("按措辞筛选并去重，玩笑和反问也可能入选。")
      : t("剔除模板与短确认后，精选本周期最有辨识度的人类原话瞬间。"),
    candidateNote: t("从 {count} 条高光候选中精选", { count: dto.candidate_count }),
    moments,
    meltdowns,
    meltdownCount,
    meltdownCountLabel: meltdownCount > 0 ? t("破防候选 {count} 条", { count: meltdownCount }) : null,
  };
}

/** 单张卡片（9:16 / 1:1 / 16:9）内兼顾通用高光与破防瞬间的精选子集（总计 ≤ 3 条，防止单卡溢出）。 */
export function selectCardHumanMoments(
  humanMoments: WrappedHumanMomentsViewModel,
): WrappedHumanMomentCardItem[] {
  if (humanMoments.meltdowns.length === 0) {
    return humanMoments.moments.slice(0, 3);
  }
  if (humanMoments.moments.length === 0) {
    return humanMoments.meltdowns.slice(0, 2);
  }
  const generalLimit = humanMoments.moments.length <= 1 ? 1 : 2;
  const meltdownLimit = humanMoments.moments.length <= 1 ? 2 : 1;
  return [
    ...humanMoments.moments.slice(0, generalLimit),
    ...humanMoments.meltdowns.slice(0, meltdownLimit),
  ];
}
