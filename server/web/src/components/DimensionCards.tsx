import { ArrowRight, Bot, FolderKanban, Users } from "lucide-react";
import type { ReactNode } from "react";
import type { Breakdown } from "../api/types";
import { costOf, type CostMode } from "../lib/cost";
import { useI18n } from "../i18n/provider";
import { formatCost, sourceStatLabel } from "../lib/format";
import type { TokenSplit } from "../lib/tokens";
import { splitForRow } from "../lib/usageAgg";
import { TokenComposition } from "./TokenComposition";
import { cn } from "../lib/cn";
import { glassClass } from "./ui/card";
import { CHIP_CYCLE, IconChip } from "./ui/icon-chip";

const innerClass =
  "block rounded-lg border border-border bg-secondary/45 p-3 hover:border-primary/40 hover:bg-secondary/80";

export function DimensionCards({
  title,
  rows,
  mode,
  splits,
  hrefOf,
  labelOf,
  markOf,
  moreHref,
  kind = "project",
  limit = 6,
  columns = 2,
  className,
}: {
  title: string;
  rows: Breakdown[];
  mode: CostMode;
  splits?: Map<string, TokenSplit>;
  hrefOf?: (row: Breakdown) => string | undefined;
  labelOf?: (row: Breakdown) => string;
  markOf?: (row: Breakdown) => ReactNode;
  moreHref?: string;
  kind?: "project" | "member" | "source";
  /** 只展示前几条；`null` 表示全部。 */
  limit?: number | null;
  /** 卡片内部列数。宽卡用 3，避免一行只剩半张。 */
  columns?: 1 | 2 | 3;
  className?: string;
}) {
  const { m, locale } = useI18n();
  const Icon = { member: Users, source: Bot, project: FolderKanban }[kind];
  const shown = limit === null ? rows : rows.slice(0, limit);
  const itemGrid = {
    1: "grid-cols-1",
    2: "grid-cols-1 sm:grid-cols-2",
    3: "grid-cols-1 sm:grid-cols-2 xl:grid-cols-3",
  }[columns];
  return (
    <section className={cn(glassClass, "h-full p-4", className)}>
      <div className="mb-3 flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <IconChip tone="violet" size="sm">
            <Icon size={14} />
          </IconChip>
          <h3 className="text-sm font-semibold">{title}</h3>
        </div>
        {moreHref && (
          <a
            href={moreHref}
            className="inline-flex items-center gap-1 text-xs text-muted-foreground hover:text-primary"
          >
            {m.overview.seeAll}
            <ArrowRight size={13} aria-hidden="true" />
          </a>
        )}
      </div>
      {rows.length === 0 ? (
        <p className="py-4 text-center text-sm text-muted-foreground">{m.common.noData}</p>
      ) : (
        <div className={cn("grid gap-3", itemGrid)}>
          {shown.map((row, index) => {
            const href = hrefOf?.(row);
            const label = labelOf?.(row) ?? row.label;
            const split = splitForRow(splits, row);
            const mark = markOf?.(row);
            const inner = (
              <>
                <div className="flex items-center gap-2.5">
                  {mark ?? (
                    <IconChip tone={CHIP_CYCLE[index % CHIP_CYCLE.length]} size="sm">
                      <Icon size={14} />
                    </IconChip>
                  )}
                  <div className="min-w-0 flex-1">
                    <div className="flex items-baseline justify-between gap-2">
                      <span className="truncate text-sm font-semibold">{label}</span>
                      <span className="shrink-0 text-sm tabular-nums text-muted-foreground">
                        {formatCost(costOf(row, mode))}
                      </span>
                    </div>
                    <div className="text-xs text-muted-foreground">{sourceStatLabel(row, locale)}</div>
                  </div>
                </div>
                {split && (
                  <div className="mt-3">
                    <TokenComposition split={split} />
                  </div>
                )}
              </>
            );
            return href ? (
              <a key={row.key} href={href} className={innerClass}>
                {inner}
              </a>
            ) : (
              <div key={row.key} className={innerClass}>
                {inner}
              </div>
            );
          })}
        </div>
      )}
    </section>
  );
}
