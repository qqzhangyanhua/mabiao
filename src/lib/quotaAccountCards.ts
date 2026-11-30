import { officialQuotaProviderLabel, type OfficialQuotaProviderId } from "./overviewLayout";
import {
  accountSourceLabel,
  builtinQuotaProviderOf,
  QUOTA_ACCOUNT_PROVIDER_ORDER,
  type QuotaAccountDto,
} from "./quotaAccountMeta";
import type { OfficialQuotaRow } from "../types";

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

export function quotaBarTone(usedPercent: number): QuotaBarTone {
  if (usedPercent >= 90) return "danger";
  if (usedPercent >= 70) return "warn";
  return "ok";
}

function providerRank(provider: string): number {
  const index = (QUOTA_ACCOUNT_PROVIDER_ORDER as readonly string[]).indexOf(provider);
  return index >= 0 ? index : QUOTA_ACCOUNT_PROVIDER_ORDER.length;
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
    const subtitle = account.hint && account.hint !== account.name ? account.hint : null;
    cards.push({
      key: account.id,
      provider: builtin,
      providerLabel: officialQuotaProviderLabel(builtin),
      title: account.name,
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
      title: row.account_label?.trim() || providerLabel,
      subtitle: "本机当前登录",
      sourceLabel: "自动检测",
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
