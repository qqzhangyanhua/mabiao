import { t } from "../i18n/index";
import type { OverviewDto } from "../types";

const EPS = 1e-9;
const NATIVE_COLOR = "#94a3b8";

export type CostSliceKey =
  | "input"
  | "output"
  | "cache_read"
  | "cache_creation"
  | "speed_premium"
  | "native";

export type CostSlice = {
  key: CostSliceKey;
  label: string;
  amount: number;
  color: string;
};

export type CostComposition =
  | { kind: "empty" }
  | { kind: "native_only"; amount: number; label: string; color: string }
  | { kind: "slices"; slices: CostSlice[]; total: number };

type Palette = {
  input: string;
  output: string;
  cacheRead: string;
  cacheCreation: string;
  reasoning: string;
};

function amount(value: number | null | undefined): number {
  return value != null && Number.isFinite(value) ? value : 0;
}

function present(value: number): boolean {
  return Math.abs(value) > EPS;
}

/** 费用构成。标准四档按基准价，溢价仅在大于 0 时单列，整笔原生不拆成四档。 */
export function costComposition(data: OverviewDto, palette: Palette): CostComposition {
  const input = amount(data.cost_breakdown.input);
  const output = amount(data.cost_breakdown.output);
  const cacheRead = amount(data.cost_breakdown.cache_read);
  const cacheWrite = amount(data.cost_breakdown.cache_creation);
  const premium = amount(data.speed_premium_usd);
  const native = amount(data.cost_sources.native);
  const buckets = input + output + cacheRead + cacheWrite;
  const total = buckets + premium + native;
  if (!present(total)) {
    return { kind: "empty" };
  }
  if (!present(buckets) && !present(premium) && native > EPS) {
    return {
      kind: "native_only",
      amount: native,
      label: t("原生整笔费用（未拆口径）"),
      color: NATIVE_COLOR,
    };
  }
  const slices: CostSlice[] = [
    { key: "input", label: t("输入"), amount: input, color: palette.input },
    { key: "output", label: t("输出"), amount: output, color: palette.output },
    { key: "cache_read", label: t("缓存读"), amount: cacheRead, color: palette.cacheRead },
    { key: "cache_creation", label: t("缓存写"), amount: cacheWrite, color: palette.cacheCreation },
  ];
  if (premium > EPS) {
    slices.push({
      key: "speed_premium",
      label: t("加速溢价"),
      amount: premium,
      color: palette.reasoning,
    });
  }
  if (native > EPS) {
    slices.push({
      key: "native",
      label: t("原生整笔费用（未拆口径）"),
      amount: native,
      color: NATIVE_COLOR,
    });
  }
  return { kind: "slices", slices, total };
}
