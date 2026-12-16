import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, memo, type KeyboardEvent } from "react";
import { Icon, type IconName } from "../icons";
import type { ResolvedTheme } from "../hooks/useTheme";
import {
  breakdownChartHeight,
  buildBreakdownChartEntries,
  buildBreakdownExport,
  filterAndSortBreakdownRows,
  modelKpiSparks,
  modelSparkGrain,
  nextBreakdownSort,
  summarizeBreakdownRows,
  type BreakdownChartMetric,
  type BreakdownSortKey,
} from "../lib/breakdownTable";
import { chartClickDataIndex } from "../lib/chartClick";
import { breakdownBarOption } from "../lib/chartTheme";
import { canExpandProjectSessions } from "../lib/filterChips";
import { formatCompact, formatTokens, formatUsdKpi, projectLabel } from "../lib/format";
import type { InlinePriceTarget } from "../lib/inlinePrice";
import { foldLongTail, summarizeBreakdownOther } from "../lib/longTail";
import { unpricedKpiLink } from "../lib/unpricedKpi";
import { displayedShare, displayedTokens } from "../lib/tokenDisplayBasis";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";
import type {
  Filter,
  ModelLatencyBenchmark,
  ModelTrendPoint,
  NamedAmount,
  SortDir,
} from "../types";
import { BreakdownTableBody } from "./BreakdownOtherRow";
import {
  BreakdownDrawers,
  BreakdownTableHead,
  BreakdownTopRankPanel,
  BreakdownUnpricedCard,
  type BreakdownMode,
} from "./BreakdownTableParts";
import { KpiCard } from "./Kpi";
import { ExportableChart } from "./ExportableChart";
import { ExportButton } from "./ExportButton";
import { Segmented } from "./ui/Segmented";
import { useI18n, t } from "../i18n/index";

const CHART_METRIC_OPTIONS = [
  { value: "tokens", label: "Token" },
  { value: "cost", label: "费用" },
] as const;

export const Breakdown = memo(function Breakdown({
  title,
  icon,
  dimension,
  rows,
  showVendorIcon,
  projectNames,
  filter,
  revision,
  theme,
  onOpenConversation,
  onOpenUnpricedDiagnosis,
  onFilterItem,
  onSetPrice,
  onError,
}: {
  title: string;
  icon: IconName;
  dimension?: BreakdownMode;
  rows: NamedAmount[];
  showVendorIcon?: boolean;
  projectNames?: boolean;
  filter?: Filter;
  revision?: string;
  theme: ResolvedTheme;
  onOpenConversation?: (session: { id: string; source: string }) => void;
  onOpenUnpricedDiagnosis?: () => void;
  onFilterItem?: (name: string, origin: "chart" | "rank") => void;
  onSetPrice?: (target: InlinePriceTarget) => void;
  onError?: (error: unknown) => void;
}) { const { locale } = useI18n();
  const basis = useTokenDisplayBasis();
  const mode: BreakdownMode = dimension ?? (projectNames ? "project" : "model");
  const isModelView = mode === "model";
  const isProjectView = mode === "project";
  const showVendorBadge = showVendorIcon ?? isModelView;

  const [seenMode, setSeenMode] = useState<BreakdownMode>(mode);
  const [chartMetric, setChartMetric] = useState<BreakdownChartMetric>("tokens");
  const [search, setSearch] = useState("");
  const [sortBy, setSortBy] = useState<BreakdownSortKey>("total_tokens");
  const [sortDir, setSortDir] = useState<SortDir>("desc");
  const [selectedItem, setSelectedItem] = useState<string | null>(null);
  const [otherExpanded, setOtherExpanded] = useState(false);
  const [benchmarks, setBenchmarks] = useState<ModelLatencyBenchmark[]>([]);
  const [modelTrend, setModelTrend] = useState<ModelTrendPoint[]>([]);
  const drawerBodyRef = useRef<HTMLDivElement>(null);
  const rowRefs = useRef(new Map<string, HTMLTableRowElement>());
  const pendingFocusRef = useRef<string | null>(null);
  const latencyGenRef = useRef(0);

  if (seenMode !== mode) {
    setSeenMode(mode);
    setChartMetric("tokens");
    setSearch("");
    setSortBy("total_tokens");
    setSortDir("desc");
    setSelectedItem(null);
    setModelTrend([]);
    setOtherExpanded(false);
  }

  const label = useCallback(
    (row: NamedAmount): string => (isProjectView ? projectLabel(row.name) : row.name),
    [isProjectView],
  );

  useEffect(() => {
    if (!isModelView || !filter) {
      latencyGenRef.current += 1;
      return;
    }
    const generation = ++latencyGenRef.current;
    invoke<ModelLatencyBenchmark[]>("get_model_latency_benchmarks", { filter })
      .then((next) => {
        if (generation === latencyGenRef.current) {
          setBenchmarks(next);
        }
      })
      .catch((error: unknown) => {
        if (generation === latencyGenRef.current) {
          onError?.(error);
        }
      });
    invoke<ModelTrendPoint[]>("get_model_trend", {
      filter,
      grain: modelSparkGrain(filter),
    })
      .then((next) => {
        if (generation === latencyGenRef.current) {
          setModelTrend(Array.isArray(next) ? next : []);
        }
      })
      .catch(() => {
        if (generation === latencyGenRef.current) {
          setModelTrend([]);
        }
      });
    return () => {
      latencyGenRef.current += 1;
    };
  }, [isModelView, filter, revision, onError]);

  const latencyByModel = useMemo(() => {
    const map = new Map<string, ModelLatencyBenchmark>();
    for (const item of benchmarks) {
      map.set(item.model, item);
    }
    return map;
  }, [benchmarks]);

  const visibleRows = useMemo(
    () => filterAndSortBreakdownRows(rows, search, isProjectView, sortBy, sortDir, basis),
    [rows, search, isProjectView, sortBy, sortDir, basis],
  );

  const canFoldTail =
    search.trim().length === 0 &&
    sortDir === "desc" &&
    (sortBy === "total_tokens" || sortBy === "share");
  const folded = useMemo(
    () =>
      canFoldTail
        ? foldLongTail(visibleRows, (row) => displayedShare(row, basis))
        : { head: visibleRows, tail: [] as NamedAmount[] },
    [canFoldTail, visibleRows, basis],
  );
  const otherSummary = useMemo(
    () =>
      folded.tail.length > 0
        ? summarizeBreakdownOther(folded.tail, isModelView ? latencyByModel : undefined, basis)
        : null,
    [folded.tail, isModelView, latencyByModel, basis],
  );

  const chartEntries = useMemo(
    () =>
      buildBreakdownChartEntries(folded.head, otherSummary, isProjectView, chartMetric, basis),
    [folded.head, otherSummary, isProjectView, chartMetric, basis, locale],
  );

  const option = useMemo(() => {
    const reversed = [...chartEntries].reverse();
    return breakdownBarOption(
      reversed.map((item) => item.label),
      reversed.map((item) => item.value),
      theme,
      chartMetric,
      reversed.map((item) => item.color),
    );
  }, [chartEntries, theme, chartMetric]);

  const stats = useMemo(() => summarizeBreakdownRows(rows, basis), [rows, basis]);

  const costKpi = formatUsdKpi(stats.hasCost ? stats.totalCost : null, !stats.hasCost);
  const savingsKpi = formatUsdKpi(
    stats.hasCacheSavings ? stats.totalCacheSavings : null,
    !stats.hasCacheSavings,
  );
  const top = rows.slice(0, 6);
  const maxTotal = Math.max(1, ...rows.map((row) => displayedTokens(row, basis)));
  const unpricedLink =
    onOpenUnpricedDiagnosis != null ? unpricedKpiLink(stats.unpricedCount) : null;
  const sparks = useMemo(() => modelKpiSparks(modelTrend), [modelTrend]);
  const chartHeight = breakdownChartHeight(visibleRows.length);

  const canOpenDrawer = Boolean(filter);
  const selectedIndex =
    canOpenDrawer && selectedItem
      ? visibleRows.findIndex((row) => row.name === selectedItem)
      : -1;
  const selectedRow =
    selectedIndex >= 0
      ? visibleRows[selectedIndex]
      : canOpenDrawer && selectedItem
        ? (rows.find((row) => row.name === selectedItem) ?? null)
        : null;
  const prevItem = selectedIndex > 0 ? visibleRows[selectedIndex - 1].name : null;
  const nextItem =
    selectedIndex >= 0 && selectedIndex < visibleRows.length - 1
      ? visibleRows[selectedIndex + 1].name
      : null;

  function selectRow(name: string) {
    pendingFocusRef.current = null;
    if (folded.tail.some((row) => row.name === name)) {
      setOtherExpanded(true);
    }
    if (name !== selectedRow?.name && drawerBodyRef.current) {
      drawerBodyRef.current.scrollTop = 0;
    }
    setSelectedItem(name);
  }

  function closeDrawer() {
    if (selectedRow) {
      pendingFocusRef.current = selectedRow.name;
    }
    setSelectedItem(null);
  }

  useLayoutEffect(() => {
    const target = pendingFocusRef.current;
    if (!target || selectedRow != null) {
      return;
    }
    rowRefs.current.get(target)?.focus();
    pendingFocusRef.current = null;
  });

  function toggleSort(column: BreakdownSortKey) {
    const next = nextBreakdownSort(sortBy, sortDir, column);
    setSortBy(next.sortBy);
    setSortDir(next.sortDir);
  }

  function onRowKeyDown(event: KeyboardEvent<HTMLTableRowElement>, name: string) {
    if (event.target === event.currentTarget && (event.key === "Enter" || event.key === " ")) {
      event.preventDefault();
      selectRow(name);
    }
  }

  function handleChartClick(params: unknown) {
    const index = chartClickDataIndex(params);
    const entry = index == null ? undefined : chartEntries[chartEntries.length - 1 - index];
    if (!entry) {
      return;
    }
    if (entry.isOther) {
      setOtherExpanded((current) => !current);
      return;
    }
    if (onFilterItem && (isModelView || canExpandProjectSessions(entry.key))) {
      onFilterItem(entry.key, "chart");
    } else if (canOpenDrawer) {
      selectRow(entry.key);
    }
  }

  const exportData = useMemo(
    () => buildBreakdownExport(visibleRows, isModelView, latencyByModel),
    [visibleRows, isModelView, latencyByModel, locale],
  );

  return (
    <div className={isModelView ? "stack breakdown-view is-model" : "stack breakdown-view"}>
      {isModelView ? (
        <section className="breakdown-kpis-model">
          <div className="kpi-row breakdown-kpis-primary">
            <KpiCard
              icon={icon}
              tone="purple"
              label={t("覆盖条目")}
              value={formatTokens(rows.length)}
              spark={sparks.models}
            />
            <KpiCard
              icon="tokens"
              tone="cyan"
              label={t("合计 Token")}
              value={formatCompact(stats.totalTokens)}
              title={formatTokens(stats.totalTokens)}
              spark={sparks.tokens}
            />
          </div>
          <div className="kpi-row breakdown-kpis-secondary">
            <KpiCard
              icon="cost"
              tone="orange"
              label={t("合计费用")}
              value={costKpi.value}
              title={costKpi.title}
              spark={sparks.cost}
            />
            <KpiCard
              icon="share"
              tone="green"
              label={t("缓存省钱估算")}
              value={savingsKpi.value}
              title={savingsKpi.title}
              spark={sparks.savings}
            />
            <BreakdownUnpricedCard
              count={stats.unpricedCount}
              hint={unpricedLink?.hint}
              actionLabel={unpricedLink?.actionLabel}
              onOpen={unpricedLink ? onOpenUnpricedDiagnosis : undefined}
            />
          </div>
        </section>
      ) : (
        <section className="kpi-row breakdown-kpis-project">
          <KpiCard icon={icon} tone="purple" label={t("覆盖条目")} value={formatTokens(rows.length)} />
          <KpiCard
            icon="tokens"
            tone="cyan"
            label={t("合计 Token")}
            value={formatCompact(stats.totalTokens)}
            title={formatTokens(stats.totalTokens)}
          />
          <KpiCard
            icon="cost"
            tone="orange"
            label={t("合计费用")}
            value={costKpi.value}
            title={costKpi.title}
          />
          <BreakdownUnpricedCard
            count={stats.unpricedCount}
            hint={unpricedLink?.hint}
            actionLabel={unpricedLink?.actionLabel}
            onOpen={unpricedLink ? onOpenUnpricedDiagnosis : undefined}
          />
        </section>
      )}

      <BreakdownTopRankPanel
        mode={mode}
        top={top}
        maxTotal={maxTotal}
        showVendorBadge={showVendorBadge}
        label={label}
        selectedName={selectedRow?.name ?? null}
        onSelectRow={canOpenDrawer ? selectRow : undefined}
        onFilterItem={onFilterItem}
        onSetPrice={onSetPrice}
      />

      <section className="panel breakdown-chart-panel">
        <div className="panel-head">
          <div className="breakdown-panel-title">
            <span className="breakdown-title-ico" aria-hidden>
              <Icon name={isModelView ? "source" : "project"} size={15} />
            </span>
            <div>
              <h2>{title}</h2>
              {isProjectView ? (
                <p className="panel-note">{t("Cursor 为账号用量，无项目路径，单独成一行。")}</p>
              ) : null}
            </div>
          </div>
          <Segmented
            value={chartMetric}
            options={CHART_METRIC_OPTIONS}
            ariaLabel={t("切换分布图指标")}
            onChange={setChartMetric}
          />
        </div>
        <ExportableChart
          option={option}
          style={{ height: chartHeight }}
          filename={t("{v0}图", { v0: title })}
          onEvents={
            onFilterItem || otherSummary || canOpenDrawer
              ? { click: handleChartClick }
              : undefined
          }
        />
      </section>

      <div className="panel breakdown-detail-panel">
        <div className="panel-head provider-table-head">
          <div>
            <h2>{t("明细列表")}</h2>
            {visibleRows.length !== rows.length ? (
              <p className="panel-note">
                {t("已筛出")} {visibleRows.length} / {rows.length} {t("项")}</p>
            ) : null}
          </div>
          <div className="provider-table-tools">
            <label className="search-field provider-search">
              <Icon name="search" size={14} />
              <input
                type="search"
                value={search}
                onChange={(event) => setSearch(event.target.value)}
                placeholder={isProjectView ? t("搜项目路径或名称…") : t("搜模型名称…")}
                aria-label={isProjectView ? t("搜索项目") : t("搜索模型")}
              />
            </label>
            <ExportButton
              filename={title}
              headers={exportData.headers}
              rows={exportData.rows}
              ccusageFilter={filter}
            />
          </div>
        </div>
        {isProjectView && visibleRows.length > 0 ? (
          <p className="session-below-bridge" role="note">
            <Icon name="chevron" size={14} className="flip" />
            {t("点下面一行，在右侧抽屉查看该项目的全部会话")}</p>
        ) : isModelView && filter && visibleRows.length > 0 ? (
          <p className="session-below-bridge" role="note">
            <Icon name="chevron" size={14} className="flip" />
            {t("点下面一行，在右侧抽屉查看该模型的会话与调用明细")}</p>
        ) : null}
        <div className="table-scroll">
          <table>
            <BreakdownTableHead mode={mode} sortBy={sortBy} sortDir={sortDir} onSort={toggleSort} />
            <BreakdownTableBody
              mode={mode}
              icon={icon}
              head={folded.head}
              tail={folded.tail}
              otherSummary={otherSummary}
              otherExpanded={otherExpanded}
              onToggleOther={() => setOtherExpanded((current) => !current)}
              totalRowCount={rows.length}
              hasSearch={search.trim().length > 0}
              showVendorBadge={showVendorBadge}
              filter={filter}
              latencyByModel={latencyByModel}
              selectedName={selectedRow?.name ?? null}
              onRowRef={(name, node) => {
                if (node) {
                  rowRefs.current.set(name, node);
                } else {
                  rowRefs.current.delete(name);
                }
              }}
              onSelectRow={selectRow}
              onRowKeyDown={onRowKeyDown}
              onSetPrice={onSetPrice}
            />
          </table>
        </div>
      </div>

      <BreakdownDrawers
        mode={mode}
        filter={filter}
        selectedRow={selectedRow}
        visibleCount={visibleRows.length}
        prevItem={prevItem}
        nextItem={nextItem}
        latency={selectedRow && isModelView ? latencyByModel.get(selectedRow.name) : undefined}
        drawerBodyRef={drawerBodyRef}
        revision={revision ?? ""}
        onSelectRow={selectRow}
        onClose={closeDrawer}
        onOpenConversation={onOpenConversation}
        onSetPrice={onSetPrice}
        onError={onError}
      />
    </div>
  );
});
