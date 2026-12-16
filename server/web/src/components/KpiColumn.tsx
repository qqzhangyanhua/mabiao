import { Coins, MessagesSquare, ShieldCheck, Wallet } from "lucide-react";
import type { ReactNode } from "react";
import { formatCacheHitRate, formatCost, formatTokens } from "../lib/format";
import { useI18n } from "../i18n/provider";
import type { CostMode } from "../lib/cost";
import { cn } from "../lib/cn";
import { Sparkline } from "./Sparkline";
import { Badge } from "./ui/badge";
import { glassClass } from "./ui/card";
import { IconChip, type ChipTone } from "./ui/icon-chip";

export function MetricCard({
  value,
  label,
  hint,
  badge,
  icon,
  tone = "violet",
  trend,
  trendColor = "var(--chart-1)",
}: {
  value: string;
  label: string;
  hint?: ReactNode;
  badge?: ReactNode;
  icon?: ReactNode;
  tone?: ChipTone;
  trend?: number[];
  trendColor?: string;
}) {
  return (
    <div className={cn(glassClass, "flex h-full min-w-0 flex-col justify-center gap-1.5 px-3 py-2.5")}>
      <div className="flex min-w-0 items-center gap-2">
        {icon ? (
          <IconChip tone={tone} size="sm">
            {icon}
          </IconChip>
        ) : null}
        <div className="min-w-0 flex-1">
          <div className="truncate text-[11.5px] font-medium text-muted-foreground" title={label}>
            {label}
          </div>
          <div
            title={value}
            className="truncate text-lg leading-tight font-semibold tracking-tight tabular-nums"
          >
            {value}
          </div>
        </div>
      </div>
      {trend ? <Sparkline values={trend} color={trendColor} height={18} /> : null}
      {badge ? <div>{badge}</div> : null}
      {hint ? (
        <p
          className="line-clamp-1 text-[11px] text-muted-foreground"
          title={typeof hint === "string" ? hint : undefined}
        >
          {hint}
        </p>
      ) : null}
    </div>
  );
}

export function KpiColumn({
  cost,
  tokens,
  sessions,
  cacheHit,
  unpriced,
  onUnpriced,
  mode,
  recordCount,
  costTrend,
  tokenTrend,
}: {
  cost: number;
  tokens: number;
  sessions: number | undefined;
  cacheHit: number | null;
  unpriced: number;
  onUnpriced?: () => void;
  mode: CostMode;
  recordCount: number;
  costTrend?: number[];
  tokenTrend?: number[];
}) {
  const { m } = useI18n();
  const modeLabel = mode === "unified" ? m.cost.unified : m.cost.snapshot;
  return (
    <section className="grid grid-cols-2 gap-3" aria-label={m.overview.totals}>
      <MetricCard
        value={formatCost(cost)}
        label={m.overview.costLabel(modeLabel)}
        icon={<Wallet size={16} />}
        tone="amber"
        trend={costTrend}
        trendColor="var(--chart-3)"
        badge={
          unpriced > 0 ? (
            onUnpriced ? (
              <button type="button" onClick={onUnpriced} className="rounded-md text-left">
                <Badge variant="warning" title={m.common.unpricedHint}>
                  {m.common.unpricedBadge(unpriced)}
                </Badge>
              </button>
            ) : (
              <Badge variant="warning" title={m.common.unpricedOther(unpriced)}>
                {m.common.unpricedBadge(unpriced)}
              </Badge>
            )
          ) : undefined
        }
      />
      <MetricCard
        value={formatTokens(tokens)}
        label="Token"
        hint={m.common.recordHint(recordCount)}
        icon={<Coins size={16} />}
        tone="blue"
        trend={tokenTrend}
        trendColor="var(--chart-4)"
      />
      <MetricCard
        value={sessions === undefined ? "…" : String(sessions)}
        label={m.overview.sessions}
        hint={m.overview.sessionHint}
        icon={<MessagesSquare size={16} />}
        tone="violet"
      />
      {cacheHit !== null && (
        <MetricCard
          value={formatCacheHitRate(cacheHit)}
          label={m.overview.cache}
          hint={m.overview.cacheHint}
          icon={<ShieldCheck size={16} />}
          tone="emerald"
        />
      )}
    </section>
  );
}
