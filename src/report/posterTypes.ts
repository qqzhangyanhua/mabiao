export type PosterSourceSlice = {
  label: string;
  pct: number;
  color: string;
};

/** 报告来源占比文案：后端仅输出 total_tokens > 0 的来源，整数取整为 0 时展示 `<1%`。 */
export function formatSourceSharePct(pct: number): string {
  return pct > 0 ? `${pct}%` : "<1%";
}

export type PosterDayBar = {
  label: string;
  tokens: number;
};

export type PosterStat =
  | { kind: "busiest_day"; label: string; value: string }
  | { kind: "models"; label: string; value: string; items: string[] }
  | { kind: "top_session"; label: string; value: string; amount: string; project: string | null };

export function findPosterStat<K extends PosterStat["kind"]>(
  stats: readonly PosterStat[],
  kind: K,
): Extract<PosterStat, { kind: K }> | undefined {
  return stats.find((stat): stat is Extract<PosterStat, { kind: K }> => stat.kind === kind);
}

export type PosterCursorAccount = {
  tokensLabel: string;
  costLabel: string | null;
  modelsLabel: string | null;
  note: string;
  line: string;
};

export type PosterViewModel = {
  kicker: string;
  rangeLabel: string;
  signature?: string | null;
  totalTokensLabel: string;
  totalUnit: string;
  totalCostLabel: string | null;
  comments: string[];
  days: PosterDayBar[];
  barsTitle?: string;
  barsAriaLabel?: string;
  sources: PosterSourceSlice[];
  stats: PosterStat[];
  cursorAccount: PosterCursorAccount | null;
};

/** 画布海报把 Cursor 分区收成评语行；没有账号用量时原样返回。 */
export function posterNarrativeLines(data: PosterViewModel): string[] {
  if (data.cursorAccount == null) {
    return data.comments;
  }
  return [...data.comments, data.cursorAccount.line];
}

/** 柱子超过 14 根时稀疏展示横轴刻度，避免窄画布重叠；首尾刻度始终保留。 */
export function shouldShowBarLabel(index: number, total: number, maxLabels = 8): boolean {
  if (total <= 14 || index === 0 || index === total - 1) {
    return true;
  }
  const step = Math.ceil((total - 1) / Math.max(2, maxLabels - 1));
  if (index % step !== 0) {
    return false;
  }
  return total - 1 - index >= Math.ceil(step * 0.6);
}
