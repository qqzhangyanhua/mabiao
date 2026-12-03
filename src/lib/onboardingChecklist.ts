import { SOURCE_SLUGS } from "../generated/displayIdentity";
import type {
  BudgetStatusDto,
  OfficialQuotaDto,
  OverviewDto,
  SourceDiagnostic,
  SourceIngestReport,
} from "../types";
import { resolveBrowserStorage } from "./browserStorage";
import {
  SETTINGS_OFFICIAL_QUOTA_ANCHOR,
  SETTINGS_SCAN_PATHS_ANCHOR,
  SETTINGS_UNPRICED_ANCHOR,
} from "./settingsTabs";
import { sourcePresenceSummary, type SourcePresenceDto, type SourcePresenceRow } from "./sourcePresence";
import { t } from "../i18n/index";

export const ONBOARDING_DISMISSED_STORAGE_KEY = "mabiao:onboarding-dismissed";

export type OnboardingGuidanceMode = "none" | "source-presence" | "onboarding-checklist";

export type OnboardingChecklistItemId = "sources" | "officialQuota" | "pricing";

export type OnboardingChecklistTone = "ok" | "warn" | "neutral";

export type OnboardingChecklistItem = {
  id: OnboardingChecklistItemId;
  label: string;
  summary: string;
  actionLabel: string;
  anchor: string;
  tone: OnboardingChecklistTone;
};

export type OnboardingChecklistModel = {
  items: readonly OnboardingChecklistItem[];
};

export type DetectedUsageSourcesInput = {
  presenceRows: readonly SourcePresenceRow[] | undefined;
  ingestSources: readonly SourceIngestReport[] | undefined;
  optionSources: readonly string[] | undefined;
  diagnostics: readonly SourceDiagnostic[] | undefined;
};

export type OnboardingChecklistInput = {
  presence: SourcePresenceDto | null;
  ingestSources: readonly SourceIngestReport[] | undefined;
  optionSources: readonly string[] | undefined;
  diagnostics: readonly SourceDiagnostic[] | undefined;
  officialQuota: OfficialQuotaDto | null;
  overview: OverviewDto;
  budgetStatus: BudgetStatusDto | null;
};

const KNOWN_USAGE_SOURCES: ReadonlySet<string> = new Set(SOURCE_SLUGS);

export function readOnboardingDismissed(storage?: Storage | null): boolean {
  const target = resolveBrowserStorage(storage);
  if (!target) {
    return false;
  }
  try {
    const raw = target.getItem(ONBOARDING_DISMISSED_STORAGE_KEY);
    return raw === "1" || raw === "true";
  } catch {
    return false;
  }
}

export function writeOnboardingDismissed(dismissed: boolean, storage?: Storage | null): void {
  const target = resolveBrowserStorage(storage);
  if (!target) {
    return;
  }
  try {
    if (dismissed) {
      target.setItem(ONBOARDING_DISMISSED_STORAGE_KEY, "1");
    } else {
      target.removeItem(ONBOARDING_DISMISSED_STORAGE_KEY);
    }
  } catch {
    /* quota / private mode */
  }
}

export function clearOnboardingDismissed(storage?: Storage | null): void {
  writeOnboardingDismissed(false, storage);
}

/**
 * 概览顶部引导卡显隐仲裁：
 * - `presence == null` 探测未就绪时不闪现；
 * - 全库无消耗记录（`!has_usage_records`）始终只显示原有目录探测面板；
 * - 全库已有消耗记录且未关闭时显示快速上手检查卡，不随顶栏筛选为空而回退。
 */
export function resolveOnboardingGuidanceMode(
  presence: SourcePresenceDto | null,
  dismissed: boolean,
): OnboardingGuidanceMode {
  if (!presence) {
    return "none";
  }
  if (!presence.has_usage_records) {
    return "source-presence";
  }
  return dismissed ? "none" : "onboarding-checklist";
}

/**
 * 汇总已检测到的 Usage Source 数量（不含 cursor 等独立维度，总数取自生成的 `SOURCE_SLUGS`）。
 * 首屏概览尚未加载 `diagnostics` 时，依赖默认目录探测、启动摄取报告与库内选项兜底。
 */
export function countDetectedUsageSources(input: DetectedUsageSourcesInput): {
  detected: number;
  total: number;
} {
  const detected = new Set<string>();
  const add = (source: string) => {
    if (KNOWN_USAGE_SOURCES.has(source)) {
      detected.add(source);
    }
  };

  if (input.presenceRows) {
    const { found } = sourcePresenceSummary([...input.presenceRows]);
    for (const row of found) {
      add(row.source);
    }
  }
  if (input.ingestSources) {
    for (const row of input.ingestSources) {
      if (row.detected) {
        add(row.source);
      }
    }
  }
  if (input.optionSources) {
    for (const source of input.optionSources) {
      add(source);
    }
  }
  if (input.diagnostics) {
    for (const row of input.diagnostics) {
      if (row.detected) {
        add(row.source);
      }
    }
  }

  return {
    detected: detected.size,
    total: SOURCE_SLUGS.length,
  };
}

function buildOfficialQuotaRow(quota: OfficialQuotaDto | null): OnboardingChecklistItem {
  if (!quota) {
    return {
      id: "officialQuota",
      label: t("官方额度"),
      summary: t("正在检测本机官方额度…"),
      actionLabel: t("官方额度"),
      anchor: SETTINGS_OFFICIAL_QUOTA_ANCHOR,
      tone: "neutral",
    };
  }

  const totalRows = quota.rows.length;
  if (totalRows === 0) {
    return {
      id: "officialQuota",
      label: t("官方额度"),
      summary: t("未检测到本机官方额度登录态"),
      actionLabel: t("官方额度"),
      anchor: SETTINGS_OFFICIAL_QUOTA_ANCHOR,
      tone: "warn",
    };
  }

  const connectedCount = quota.rows.filter(
    (row) => row.freshness !== "unavailable" || row.windows.length > 0,
  ).length;
  if (connectedCount > 0) {
    return {
      id: "officialQuota",
      label: t("官方额度"),
      summary: t("已连接 {v0} 个账号", { v0: connectedCount }),
      actionLabel: t("官方额度"),
      anchor: SETTINGS_OFFICIAL_QUOTA_ANCHOR,
      tone: "ok",
    };
  }

  const hasFailure = quota.rows.some((row) => Boolean(row.error || row.todo));
  return {
    id: "officialQuota",
    label: t("官方额度"),
    summary: hasFailure
      ? t("已发现 {v0} 个账号，暂未成功取数", { v0: totalRows })
      : t("已发现 {v0} 个账号，等待取数", { v0: totalRows }),
    actionLabel: t("官方额度"),
    anchor: SETTINGS_OFFICIAL_QUOTA_ANCHOR,
    tone: hasFailure ? "warn" : "neutral",
  };
}

function buildPricingRow(
  overview: OverviewDto,
  budgetStatus: BudgetStatusDto | null,
): OnboardingChecklistItem {
  const unpricedCount = overview.cost_sources.unpriced_records;
  if (unpricedCount > 0) {
    return {
      id: "pricing",
      label: t("费用定价"),
      summary: t("当前范围有 {v0} 条未定价消耗记录", { v0: unpricedCount }),
      actionLabel: t("未定价诊断"),
      anchor: SETTINGS_UNPRICED_ANCHOR,
      tone: "warn",
    };
  }
  if (overview.unpriced) {
    return {
      id: "pricing",
      label: t("费用定价"),
      summary: t("存在未定价消耗记录"),
      actionLabel: t("未定价诊断"),
      anchor: SETTINGS_UNPRICED_ANCHOR,
      tone: "warn",
    };
  }
  if (budgetStatus?.unpriced) {
    return {
      id: "pricing",
      label: t("费用定价"),
      summary: t("本月存在未定价消耗记录"),
      actionLabel: t("未定价诊断"),
      anchor: SETTINGS_UNPRICED_ANCHOR,
      tone: "warn",
    };
  }
  return {
    id: "pricing",
    label: t("费用定价"),
    summary: t("已全部匹配单价"),
    actionLabel: t("未定价诊断"),
    anchor: SETTINGS_UNPRICED_ANCHOR,
    tone: "ok",
  };
}

export function buildOnboardingChecklist(input: OnboardingChecklistInput): OnboardingChecklistModel {
  const { detected, total } = countDetectedUsageSources({
    presenceRows: input.presence?.rows,
    ingestSources: input.ingestSources,
    optionSources: input.optionSources,
    diagnostics: input.diagnostics,
  });

  const sourcesRow: OnboardingChecklistItem = {
    id: "sources",
    label: t("来源扫描"),
    summary: t("已检测到 {v0} / {v1} 个来源", { v0: detected, v1: total }),
    actionLabel: t("扫描路径"),
    anchor: SETTINGS_SCAN_PATHS_ANCHOR,
    tone: detected > 0 ? "ok" : "warn",
  };

  return {
    items: [
      sourcesRow,
      buildOfficialQuotaRow(input.officialQuota),
      buildPricingRow(input.overview, input.budgetStatus),
    ],
  };
}
