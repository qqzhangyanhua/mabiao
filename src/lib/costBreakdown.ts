import type { OverviewCostBreakdown, OverviewCostSources } from "../types";
import { formatUsdAmount } from "./format";
import { t } from "../i18n/index";

const ZERO = 5e-5;

function skipAmount(n: number | null): n is number {
  return n != null && Math.abs(n) >= ZERO;
}

/** 费用卡下的四档金额。来源自带整笔拆不开，单独成句。 */
export function formatCostBucketLine(
  breakdown: OverviewCostBreakdown,
  native: number | null,
): string | null {
  const parts: string[] = [];
  if (skipAmount(native)) {
    parts.push(t("来源自带 {v0}，按口径拆不开", { v0: formatUsdAmount(native) }));
  }
  const buckets: [string, number | null][] = [
    [t("输入"), breakdown.input],
    [t("输出"), breakdown.output],
    [t("缓存读"), breakdown.cache_read],
    [t("缓存写"), breakdown.cache_creation],
  ];
  for (const [label, amount] of buckets) {
    if (!skipAmount(amount)) {
      continue;
    }
    parts.push(`${label} ${formatUsdAmount(amount)}`);
  }
  return parts.length > 0 ? parts.join(" · ") : null;
}

/** 加速溢价金额，以及档位单价缺失时的明示。溢价为 0 或未缺失时不写。 */
export function formatSpeedTierLine(premium: number, unmet: boolean): string | null {
  const parts: string[] = [];
  if (skipAmount(premium)) {
    parts.push(t("加速溢价 {v0}", { v0: formatUsdAmount(premium) }));
  }
  if (unmet) {
    parts.push(t("加速档位未命中溢价单价"));
  }
  return parts.length > 0 ? parts.join(" · ") : null;
}

/** 费用旁一句话：已计价三档按金额占比，未配置按记录数。 */
export function formatCostSourceLine(sources: OverviewCostSources): string | null {
  const priced: [string, number | null][] = [
    [t("来源自带"), sources.native],
    [t("用户单价"), sources.user],
    [t("LiteLLM 快照"), sources.snapshot],
  ];
  const total = priced.reduce((sum, [, amount]) => sum + (amount ?? 0), 0);
  const parts: string[] = [];
  for (const [label, amount] of priced) {
    if (!skipAmount(amount)) {
      continue;
    }
    const pct = total > 0 ? t("（{v0}%）", { v0: ((amount / total) * 100).toFixed(0) }) : "";
    parts.push(`${label} ${formatUsdAmount(amount)}${pct}`);
  }
  if (sources.unpriced_records > 0) {
    parts.push(t("未配置 {v0} 条", { v0: sources.unpriced_records.toLocaleString("zh-CN") }));
  }
  return parts.length > 0 ? parts.join(" · ") : null;
}
