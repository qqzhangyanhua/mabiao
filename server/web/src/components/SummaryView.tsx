import { useState } from "react";
import type { SummaryGrain } from "../api/client";
import type { Breakdown, SummaryResponse } from "../api/types";
import { costOf, type CostMode } from "../lib/cost";
import { formatCost, formatTokens } from "../lib/format";
import { eachDay, type DayRange } from "../lib/range";
import { projectBreakdownLabel } from "../lib/projectLabel";
import { sourceLabel } from "../lib/source";
import type { TokenSplit } from "../lib/tokens";
import { useI18n } from "../i18n/provider";
import { useHref } from "../view";
import { BreakdownTable } from "./BreakdownTable";
import { SourceIcon } from "./SourceIcon";
import { DimensionCards } from "./DimensionCards";
import { KpiColumn } from "./KpiColumn";
import { ModelRanking } from "./ModelRanking";
import { TrendChart } from "./TrendChart";
import { Segmented } from "./ui/segmented";

export function trendPoints(
  rows: { key: string; value: number }[],
  range: DayRange | undefined,
  grain: SummaryGrain,
): { label: string; value: number }[] {
  if (grain !== "day") return rows.map((row) => ({ label: row.key, value: row.value }));
  const days = range ? eachDay(range.fromDay, range.toDay) : [];
  if (days.length === 0) return rows.map((row) => ({ label: row.key, value: row.value }));
  const values = new Map(rows.map((row) => [row.key, row.value]));
  return days.map((label) => ({ label, value: values.get(label) ?? 0 }));
}

function grainWord(grain: SummaryGrain): string {
  if (grain === "hour") return "小时";
  if (grain === "week") return "周";
  if (grain === "month") return "月";
  return "天";
}

type Dimension = "day" | "account" | "source" | "model" | "project";

interface Props {
  summary: SummaryResponse;
  mode: CostMode;
  range?: DayRange;
  grain?: SummaryGrain;
  showAccounts: boolean;
  linkAccounts: boolean;
  showProjects?: boolean;
  sessions?: number;
  cacheHit?: number | null;
  onUnpriced?: () => void;
  modelSplits?: Map<string, TokenSplit>;
  projectSplits?: Map<string, TokenSplit>;
  sourceSplits?: Map<string, TokenSplit>;
}

export function SummaryView({
  summary,
  mode,
  range,
  grain = "day",
  showAccounts,
  linkAccounts,
  showProjects = true,
  sessions,
  cacheHit = null,
  onUnpriced,
  modelSplits,
  projectSplits,
  sourceSplits,
}: Props) {
  const href = useHref();
  const { m } = useI18n();
  const o = m.overview;
  const projectName = (row: Breakdown) => projectBreakdownLabel(row, m.timeline.unassigned);
  const dimensions: { id: Dimension; label: string }[] = [
    { id: "day", label: o.byDay },
    { id: "account", label: o.byAccount },
    { id: "source", label: o.bySource },
    { id: "model", label: o.byModel },
    { id: "project", label: o.byProject },
  ];
  const { totals } = summary;
  const cost = mode === "unified" ? totals.unified_cost_total : totals.cost_snapshot_total;
  const unpriced = mode === "unified" ? totals.unified_unpriced_count : 0;
  const [metric, setMetric] = useState<"tokens" | "cost">("tokens");
  const [dimension, setDimension] = useState<Dimension>(showAccounts ? "account" : "source");
  const word = grainWord(grain);
  const dims = dimensions.filter((item) => {
    if (item.id === "account") return showAccounts;
    if (item.id === "project") return showProjects;
    return true;
  }).map((item) => (item.id === "day" ? { ...item, label: `按${word}` } : item));
  const pointsFor = (valueOf: (row: Breakdown) => number) =>
    trendPoints(
      summary.by_day.map((row) => ({ key: row.key, value: valueOf(row) })),
      range,
      grain,
    );

  const tableRows: Record<Dimension, Breakdown[]> = {
    day: summary.by_day,
    account: summary.by_account,
    source: summary.by_source,
    model: summary.by_model,
    project: summary.by_project,
  };

  return (
    <div className="flex flex-col gap-4">
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-3">
        <div className="lg:col-span-2">
          <TrendChart
            className="h-full"
            title={metric === "tokens" ? `每${word} Token` : `每${word}费用`}
            action={
              <Segmented
                label={o.trend}
                value={metric}
                onChange={setMetric}
                options={[
                  { id: "tokens", label: o.tokens },
                  { id: "cost", label: o.cost },
                ]}
                size="compact"
              />
            }
            points={pointsFor((row) => (metric === "tokens" ? row.total_tokens : costOf(row, mode)))}
            format={metric === "tokens" ? formatTokens : formatCost}
            color={metric === "tokens" ? "var(--chart-1)" : "var(--chart-2)"}
          />
        </div>
        <KpiColumn
          cost={cost}
          tokens={totals.total_tokens}
          sessions={sessions}
          cacheHit={cacheHit}
          unpriced={unpriced}
          onUnpriced={onUnpriced}
          mode={mode}
          recordCount={totals.record_count}
          costTrend={pointsFor((row) => costOf(row, mode)).map((point) => point.value)}
          tokenTrend={pointsFor((row) => row.total_tokens).map((point) => point.value)}
        />
      </div>
      {summary.by_day_truncated && (
        <p className="text-sm text-muted-foreground">趋势只保留最近的桶，更早的已省略。</p>
      )}

      <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        <ModelRanking title={o.byModel} rows={summary.by_model} mode={mode} splits={modelSplits} />
        <DimensionCards
          title={o.bySource}
          kind="source"
          rows={summary.by_source}
          mode={mode}
          splits={sourceSplits}
          labelOf={(row) => sourceLabel(row.label)}
          markOf={(row) => (
            <span className="grid size-7 shrink-0 place-items-center">
              <SourceIcon source={row.key} size={22} />
            </span>
          )}
          moreHref={href({ page: "sources" })}
        />
        {showProjects && (
          <DimensionCards
            title={o.byProject}
            rows={summary.by_project}
            mode={mode}
            splits={projectSplits}
            labelOf={projectName}
            columns={3}
            className="lg:col-span-2"
            moreHref={href({ page: "projects" })}
            hrefOf={(row) =>
              row.id === null ? undefined : href({ page: "project", projectId: row.id })
            }
          />
        )}
        {!showProjects && showAccounts && (
          <DimensionCards
            title={o.byAccount}
            kind="member"
            rows={summary.by_account}
            mode={mode}
            columns={3}
            className="lg:col-span-2"
            hrefOf={
              linkAccounts
                ? (row) =>
                    row.id === null ? undefined : href({ page: "member", accountId: row.id })
                : undefined
            }
          />
        )}
      </div>

      <div>
        <div className="mb-3">
          <Segmented label={o.dimension} value={dimension} onChange={setDimension} options={dims} />
        </div>
        <BreakdownTable
          title={dims.find((item) => item.id === dimension)?.label ?? o.split}
          rows={tableRows[dimension]}
          mode={mode}
          labelOf={
            dimension === "source"
              ? (row) => sourceLabel(row.label)
              : dimension === "project"
                ? projectName
                : undefined
          }
          markOf={
            dimension === "source" ? (row) => <SourceIcon source={row.key} size={16} /> : undefined
          }
          linkOf={
            dimension === "account" && linkAccounts
              ? (row) => (row.id === null ? undefined : href({ page: "member", accountId: row.id }))
              : dimension === "project"
                ? (row) =>
                    row.id === null ? undefined : href({ page: "project", projectId: row.id })
                : undefined
          }
        />
      </div>
    </div>
  );
}
