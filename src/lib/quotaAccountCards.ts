import {
  acctProviderSlug,
  officialQuotaProviderLabel,
  type OfficialQuotaProviderId,
} from "./overviewLayout";
import {
  accountSourceLabel,
  builtinQuotaProviderOf,
  QUOTA_ACCOUNT_PROVIDER_ORDER,
  supportsInPlaceSwitch,
  supportsIsolatedIdeLaunch,
  type QuotaAccountDto,
} from "./quotaAccountMeta";
import type { OfficialQuotaRow } from "../types";
import { t } from "../i18n/index";

export type QuotaCardItem = {
  key: string;
  provider: OfficialQuotaProviderId;
  providerLabel: string;
  title: string;
  subtitle: string | null;
  sourceLabel: string;
  isCurrent: boolean;
  enabled: boolean;
  plan: string | null;
  profileDir: string | null;
  account: QuotaAccountDto | null;
  row: OfficialQuotaRow | null;
  refreshTarget: string | null;
};

export type QuotaPlatformFacet = {
  provider: OfficialQuotaProviderId;
  label: string;
  count: number;
};

export type QuotaBarTone = "ok" | "warn" | "danger";

export type QuotaCardSortMode = "default" | "headroom_desc" | "used_desc" | "reset_asc";

export type QuotaSwitchRecommendation = {
  provider: OfficialQuotaProviderId;
  providerLabel: string;
  currentCard: QuotaCardItem;
  recommendedCard: QuotaCardItem;
  currentRemaining: number | null;
  recommendedRemaining: number;
  actionKind: "switch" | "launch";
};

const TIGHT_REMAINING_THRESHOLD = 20;
const MIN_RECOMMENDED_REMAINING = 10;
const MIN_HEADROOM_GAIN = 15;

export function quotaBarTone(usedPercent: number): QuotaBarTone {
  if (usedPercent >= 90) return "danger";
  if (usedPercent >= 70) return "warn";
  return "ok";
}

function providerRank(provider: string): number {
  const index = (QUOTA_ACCOUNT_PROVIDER_ORDER as readonly string[]).indexOf(provider);
  return index >= 0 ? index : QUOTA_ACCOUNT_PROVIDER_ORDER.length;
}

const UUID_LABEL = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

/** Grok `user_id` 这类 UUID 不是给人看的账号名。 */
function visibleQuotaAccountLabel(value: string | null | undefined): string | null {
  const text = value?.trim() ?? "";
  if (!text || UUID_LABEL.test(text)) return null;
  return text;
}

/**
 * 把「官方额度快照行」与「已保存的额度账号」合并为统一的账号卡片列表：
 * - 每条已保存的额度账号占一张卡片（即使已停用或尚未拉取到窗口数据）
 * - 尚未导入到额度账号的内置本机检测行也作为「当前」卡片展示，方便一键保存或追加同平台账号
 * - 自定义提供商（`custom:*`）留在下方独立面板，不混入此处
 */
export function buildQuotaAccountCards(
  rows: readonly OfficialQuotaRow[],
  accounts: readonly QuotaAccountDto[],
): QuotaCardItem[] {
  const rowById = new Map<string, OfficialQuotaRow>();
  for (const row of rows) {
    rowById.set(row.provider, row);
  }

  const cards: QuotaCardItem[] = [];
  const coveredAccountIds = new Set<string>();

  for (const account of accounts) {
    const builtin = builtinQuotaProviderOf({ provider: account.provider });
    if (!builtin) continue;
    coveredAccountIds.add(account.id);
    const row = rowById.get(account.id) ?? null;
    const providerLabel = officialQuotaProviderLabel(builtin);
    const name = visibleQuotaAccountLabel(account.name);
    const hint = visibleQuotaAccountLabel(t(account.hint));
    const subtitle = hint && hint !== name ? hint : null;
    cards.push({
      key: account.id,
      provider: builtin,
      providerLabel,
      title: name ?? providerLabel,
      subtitle,
      sourceLabel: accountSourceLabel(account.source, account.provider),
      isCurrent: Boolean(row?.is_active_local),
      enabled: account.enabled,
      plan: row?.plan ?? null,
      profileDir: account.profile_dir ?? null,
      account,
      row,
      refreshTarget: account.enabled ? account.id : null,
    });
  }

  for (const row of rows) {
    if (coveredAccountIds.has(row.provider)) continue;
    const builtin = builtinQuotaProviderOf(row);
    if (!builtin) continue;
    // 只把未纳管的本机默认行（provider 等于内置 slug）合成卡片
    if (row.provider !== builtin) continue;
    const providerLabel = officialQuotaProviderLabel(builtin);
    cards.push({
      key: row.provider,
      provider: builtin,
      providerLabel,
      title: visibleQuotaAccountLabel(row.account_label) ?? providerLabel,
      subtitle: t("本机当前登录"),
      sourceLabel: t("自动检测"),
      isCurrent: true,
      enabled: true,
      plan: row.plan,
      profileDir: null,
      account: null,
      row,
      refreshTarget: row.provider,
    });
  }

  cards.sort((left, right) => {
    const rankDiff = providerRank(left.provider) - providerRank(right.provider);
    if (rankDiff !== 0) return rankDiff;
    if (left.isCurrent !== right.isCurrent) return left.isCurrent ? -1 : 1;
    if (left.enabled !== right.enabled) return left.enabled ? -1 : 1;
    return left.title.localeCompare(right.title, "zh-Hans-CN");
  });

  return cards;
}

export function buildQuotaPlatformFacets(cards: readonly QuotaCardItem[]): QuotaPlatformFacet[] {
  const counts = new Map<OfficialQuotaProviderId, number>();
  for (const card of cards) {
    counts.set(card.provider, (counts.get(card.provider) ?? 0) + 1);
  }
  return QUOTA_ACCOUNT_PROVIDER_ORDER.filter((provider) => counts.has(provider)).map((provider) => ({
    provider,
    label: officialQuotaProviderLabel(provider),
    count: counts.get(provider) ?? 0,
  }));
}

export function filterQuotaAccountCards(
  cards: readonly QuotaCardItem[],
  platform: string,
  query: string,
): QuotaCardItem[] {
  const keyword = query.trim().toLowerCase();
  return cards.filter((card) => {
    if (platform !== "all" && card.provider !== platform) {
      return false;
    }
    if (!keyword) return true;
    const haystack = [
      card.title,
      card.subtitle ?? "",
      card.providerLabel,
      card.provider,
      card.plan ?? "",
      card.profileDir ?? "",
    ]
      .join(" ")
      .toLowerCase();
    return haystack.includes(keyword);
  });
}

/** 取卡片最紧窗口的已用百分比（忽略无百分比的纯金额余额窗）。 */
export function cardTightestUsedPercent(card: QuotaCardItem): number | null {
  const windows = card.row?.windows ?? [];
  let maxUsed: number | null = null;
  for (const window of windows) {
    if (window.used_percent == null || Number.isNaN(window.used_percent)) continue;
    if (maxUsed == null || window.used_percent > maxUsed) {
      maxUsed = window.used_percent;
    }
  }
  return maxUsed;
}

/** 剩余可用余量（按最紧窗口 `100 - used_percent` 估算）。 */
export function cardRemainingPercent(card: QuotaCardItem): number | null {
  const used = cardTightestUsedPercent(card);
  if (used == null) return null;
  return Math.max(0, Math.min(100, 100 - used));
}

/** 所有带重置时刻的窗口中最早一次重置的 epoch 毫秒。 */
export function cardEarliestResetMs(card: QuotaCardItem): number | null {
  const windows = card.row?.windows ?? [];
  let earliest: number | null = null;
  for (const window of windows) {
    if (!window.resets_at) continue;
    const ms = Date.parse(window.resets_at);
    if (Number.isNaN(ms)) continue;
    if (earliest == null || ms < earliest) {
      earliest = ms;
    }
  }
  return earliest;
}

export function sortQuotaAccountCards(
  cards: readonly QuotaCardItem[],
  sortBy: QuotaCardSortMode,
): QuotaCardItem[] {
  if (sortBy === "default") {
    return [...cards];
  }
  return [...cards].sort((left, right) => {
    if (left.enabled !== right.enabled) {
      return left.enabled ? -1 : 1;
    }
    if (sortBy === "headroom_desc") {
      const leftHealthy = !left.row?.error && !left.row?.todo;
      const rightHealthy = !right.row?.error && !right.row?.todo;
      if (leftHealthy !== rightHealthy) return leftHealthy ? -1 : 1;
      const leftRem = cardRemainingPercent(left);
      const rightRem = cardRemainingPercent(right);
      if (leftRem != null && rightRem != null && leftRem !== rightRem) {
        return rightRem - leftRem;
      }
      if (leftRem != null || rightRem != null) {
        return leftRem != null ? -1 : 1;
      }
    } else if (sortBy === "used_desc") {
      const leftUsed = cardTightestUsedPercent(left);
      const rightUsed = cardTightestUsedPercent(right);
      if (leftUsed != null && rightUsed != null && leftUsed !== rightUsed) {
        return rightUsed - leftUsed;
      }
      if (leftUsed != null || rightUsed != null) {
        return leftUsed != null ? -1 : 1;
      }
    } else if (sortBy === "reset_asc") {
      const leftReset = cardEarliestResetMs(left);
      const rightReset = cardEarliestResetMs(right);
      if (leftReset != null && rightReset != null && leftReset !== rightReset) {
        return leftReset - rightReset;
      }
      if (leftReset != null || rightReset != null) {
        return leftReset != null ? -1 : 1;
      }
    }
    if (left.isCurrent !== right.isCurrent) return left.isCurrent ? -1 : 1;
    return left.title.localeCompare(right.title, "zh-Hans-CN");
  });
}

function candidateSwitchAction(card: QuotaCardItem): "switch" | "launch" | null {
  if (!card.account || !card.enabled || card.isCurrent) {
    return null;
  }
  if (card.row?.error || card.row?.todo) {
    return null;
  }
  if (supportsIsolatedIdeLaunch(card.provider) && Boolean(card.profileDir)) {
    return "launch";
  }
  if (supportsInPlaceSwitch(card.provider)) {
    return "switch";
  }
  return null;
}

/**
 * 为当前账号快打满（余量 ≤ 20%）或取数报错的平台计算推荐切换目标。
 * 仅提供高亮推荐与一键手动按钮，绝不在后台静默切号。
 */
export function computeSwitchRecommendations(
  cards: readonly QuotaCardItem[],
): QuotaSwitchRecommendation[] {
  const byProvider = new Map<OfficialQuotaProviderId, QuotaCardItem[]>();
  for (const card of cards) {
    const list = byProvider.get(card.provider);
    if (list) {
      list.push(card);
    } else {
      byProvider.set(card.provider, [card]);
    }
  }

  const recommendations: QuotaSwitchRecommendation[] = [];
  for (const provider of QUOTA_ACCOUNT_PROVIDER_ORDER) {
    const group = byProvider.get(provider);
    if (!group || group.length < 2) continue;
    const currentCard = group.find((card) => card.isCurrent && card.enabled);
    if (!currentCard) continue;

    const currentRemaining = cardRemainingPercent(currentCard);
    const currentErrored = Boolean(currentCard.row?.error);
    const currentTight = currentRemaining != null && currentRemaining <= TIGHT_REMAINING_THRESHOLD;
    if (!currentErrored && !currentTight) continue;

    let best: { card: QuotaCardItem; remaining: number; actionKind: "switch" | "launch" } | null =
      null;
    for (const candidate of group) {
      if (candidate.key === currentCard.key) continue;
      const actionKind = candidateSwitchAction(candidate);
      if (!actionKind) continue;
      const remaining = cardRemainingPercent(candidate);
      if (remaining == null || remaining <= MIN_RECOMMENDED_REMAINING) continue;
      if (!currentErrored && currentRemaining != null) {
        if (remaining < currentRemaining + MIN_HEADROOM_GAIN) continue;
      }
      if (!best || remaining > best.remaining) {
        best = { card: candidate, remaining, actionKind };
      }
    }

    if (best) {
      recommendations.push({
        provider,
        providerLabel: currentCard.providerLabel,
        currentCard,
        recommendedCard: best.card,
        currentRemaining,
        recommendedRemaining: best.remaining,
        actionKind: best.actionKind,
      });
    }
  }
  return recommendations;
}

/**
 * 概览页只持有 `OfficialQuotaRow[]` 时复用同一套推荐切换阈值与排序逻辑。
 * 不额外发 IPC，避免概览页与设置页各自维护一份推荐规则。
 */
export function computeOverviewSwitchRecommendations(
  rows: readonly OfficialQuotaRow[],
): QuotaSwitchRecommendation[] {
  const cards: QuotaCardItem[] = [];
  for (const row of rows) {
    const builtin = builtinQuotaProviderOf(row);
    if (!builtin) continue;
    const providerLabel = officialQuotaProviderLabel(builtin);
    const isManaged = acctProviderSlug(row.provider) !== null;
    const isBuiltinDefault = row.provider === builtin;
    if (!isManaged && !isBuiltinDefault) continue;
    const title =
      visibleQuotaAccountLabel(row.account_label) ??
      (isBuiltinDefault ? providerLabel : row.application);
    const profileDir = isManaged && row.has_profile_dir ? row.provider : null;
    cards.push({
      key: row.provider,
      provider: builtin,
      providerLabel,
      title,
      subtitle: null,
      sourceLabel: "",
      isCurrent: isManaged ? Boolean(row.is_active_local) : true,
      enabled: true,
      plan: row.plan,
      profileDir,
      account: isManaged
        ? {
            id: row.provider,
            provider: builtin,
            name: title,
            hint: title,
            source: row.has_profile_dir ? "profile_dir" : "local_snapshot",
            profile_dir: profileDir,
            enabled: true,
            last_switched_at: row.last_switched_at ?? null,
          }
        : null,
      row,
      refreshTarget: row.provider,
    });
  }
  return computeSwitchRecommendations(cards);
}
