import type { OfficialQuotaRow, OfficialQuotaWindow } from "../types";
import { officialQuotaRowTitle } from "./officialQuotaDisplay";
import { officialQuotaProviderLabel, type OfficialQuotaProviderId } from "./overviewLayout";
import type { QuotaCardItem } from "./quotaAccountCards";
import { builtinQuotaProviderOf } from "./quotaAccountMeta";

export type QuotaSummarySegment = {
  accountKey: string;
  accountLabel: string;
  usedPercent: number;
  stale: boolean;
};

export type QuotaSummaryKind = {
  kind: string;
  label: string;
  segments: QuotaSummarySegment[];
};

export type QuotaSummary = {
  provider: OfficialQuotaProviderId;
  providerLabel: string;
  included: number;
  total: number;
  kinds: QuotaSummaryKind[];
};

export type QuotaSummarySurface = "home" | "board";

export function quotaSummarySectionId(surface: QuotaSummarySurface, provider: string): string {
  return `quota-summary:${surface}:${provider}`;
}

export type QuotaSummaryAccount = {
  key: string;
  provider: string;
  baseProvider?: string | null;
  label: string;
  freshness: "official" | "stale" | "unavailable" | null;
  todo: string | null;
  windows: readonly OfficialQuotaWindow[];
};

export type OfficialQuotaBlock = {
  key: string;
  rows: OfficialQuotaRow[];
  summary: QuotaSummary | null;
};

export type QuotaCardGroup = {
  provider: OfficialQuotaProviderId;
  cards: QuotaCardItem[];
  summary: QuotaSummary | null;
};

/** 有效快照是 official 或 stale。待办、unavailable 和还没有快照的账号排除在外。 */
export function isEffectiveQuotaSnapshot(
  account: Pick<QuotaSummaryAccount, "freshness" | "todo">,
): boolean {
  if (account.todo?.trim()) return false;
  return account.freshness === "official" || account.freshness === "stale";
}

function finitePercent(value: number | null | undefined): number | null {
  if (value == null || !Number.isFinite(value)) return null;
  return value;
}

function summaryFor(
  provider: OfficialQuotaProviderId,
  accounts: readonly QuotaSummaryAccount[],
): QuotaSummary | null {
  const included = accounts.filter(isEffectiveQuotaSnapshot);
  if (included.length < 2) return null;
  const kinds: QuotaSummaryKind[] = [];
  const byKind = new Map<string, QuotaSummaryKind>();
  for (const account of included) {
    const seen = new Set<string>();
    for (const window of account.windows) {
      if (seen.has(window.kind)) continue;
      const usedPercent = finitePercent(window.used_percent);
      if (usedPercent == null) continue;
      seen.add(window.kind);
      let kind = byKind.get(window.kind);
      if (!kind) {
        kind = { kind: window.kind, label: window.label, segments: [] };
        byKind.set(window.kind, kind);
        kinds.push(kind);
      }
      kind.segments.push({
        accountKey: account.key,
        accountLabel: account.label,
        usedPercent,
        stale: account.freshness === "stale",
      });
    }
  }
  return {
    provider,
    providerLabel: officialQuotaProviderLabel(provider),
    included: included.length,
    total: accounts.length,
    kinds,
  };
}

export function quotaSummaries(accounts: readonly QuotaSummaryAccount[]): QuotaSummary[] {
  const groups = new Map<OfficialQuotaProviderId, QuotaSummaryAccount[]>();
  const order: OfficialQuotaProviderId[] = [];
  for (const account of accounts) {
    const builtin = builtinQuotaProviderOf({
      provider: account.provider,
      base_provider: account.baseProvider,
    });
    if (!builtin) continue;
    const list = groups.get(builtin);
    if (list) {
      list.push(account);
    } else {
      groups.set(builtin, [account]);
      order.push(builtin);
    }
  }
  const summaries: QuotaSummary[] = [];
  for (const provider of order) {
    const summary = summaryFor(provider, groups.get(provider) ?? []);
    if (summary) summaries.push(summary);
  }
  return summaries;
}

function rowAccount(row: OfficialQuotaRow): QuotaSummaryAccount {
  return {
    key: row.provider,
    provider: row.provider,
    baseProvider: row.base_provider,
    label: officialQuotaRowTitle(row),
    freshness: row.freshness,
    todo: row.todo,
    windows: row.windows,
  };
}

export function groupOfficialQuotaRows(rows: readonly OfficialQuotaRow[]): OfficialQuotaBlock[] {
  const blocks: { key: string; rows: OfficialQuotaRow[] }[] = [];
  const index = new Map<string, number>();
  for (const row of rows) {
    const builtin = builtinQuotaProviderOf(row);
    if (!builtin) {
      blocks.push({ key: row.provider, rows: [row] });
      continue;
    }
    const existing = index.get(builtin);
    if (existing == null) {
      index.set(builtin, blocks.length);
      blocks.push({ key: builtin, rows: [row] });
    } else {
      blocks[existing]?.rows.push(row);
    }
  }
  return blocks.map((block) => ({
    key: block.key,
    rows: block.rows,
    summary: quotaSummaries(block.rows.map(rowAccount))[0] ?? null,
  }));
}

function cardAccount(card: QuotaCardItem): QuotaSummaryAccount {
  return {
    key: card.key,
    provider: card.row?.provider ?? card.provider,
    baseProvider: card.row?.base_provider ?? card.provider,
    label: card.title,
    freshness: card.row?.freshness ?? null,
    todo: card.row?.todo ?? null,
    windows: card.row?.windows ?? [],
  };
}

export function groupQuotaCards(cards: readonly QuotaCardItem[]): QuotaCardGroup[] {
  const groups: { provider: OfficialQuotaProviderId; cards: QuotaCardItem[] }[] = [];
  const index = new Map<string, number>();
  for (const card of cards) {
    const existing = index.get(card.provider);
    if (existing == null) {
      index.set(card.provider, groups.length);
      groups.push({ provider: card.provider, cards: [card] });
    } else {
      groups[existing]?.cards.push(card);
    }
  }
  return groups.map((group) => ({
    provider: group.provider,
    cards: group.cards,
    summary: quotaSummaries(group.cards.map(cardAccount))[0] ?? null,
  }));
}
