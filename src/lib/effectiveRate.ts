import { t } from "../i18n/index";
import { formatUsdAmount } from "./format";

export type EffectiveRateInput = {
  cost: number | null;
  priced_tokens: number;
  total_tokens: number;
  unpriced: boolean;
};

export type EffectiveRate = {
  rate: number | null;
  text: string;
  title: string | undefined;
};

/** 综合百万均价：cost / priced_tokens × 1_000_000。无已定价 Token 或无费用时没有数字。 */
export function effectiveRate(input: EffectiveRateInput): EffectiveRate {
  const { cost, priced_tokens, total_tokens, unpriced } = input;
  if (cost == null || !Number.isFinite(cost) || priced_tokens <= 0) {
    return { rate: null, text: "—", title: undefined };
  }
  const rate = (cost / priced_tokens) * 1_000_000;
  const partial = unpriced || priced_tokens < total_tokens;
  const coverage = total_tokens > 0 ? (priced_tokens / total_tokens) * 100 : 0;
  return {
    rate,
    text: `${formatUsdAmount(rate)}${partial ? "*" : ""}`,
    title: partial ? t("按已定价 {v0}% Token 计算", { v0: coverage.toFixed(1) }) : undefined,
  };
}
