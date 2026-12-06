import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, memo, type KeyboardEvent } from "react";
import { Icon, type IconName } from "../icons";
import type { ResolvedTheme } from "../hooks/useTheme";
import {
  buildBreakdownExport,
  filterAndSortBreakdownRows,
  nextBreakdownSort,
  type BreakdownChartMetric,
  type BreakdownSortKey,
} from "../lib/breakdownTable";
import { breakdownBarOption } from "../lib/chartTheme";
import { chartClickDataIndex } from "../lib/chartClick";
import { canExpandProjectSessions } from "../lib/filterChips";
import { formatTokens, formatUsdKpi, projectLabel } from "../lib/format";
import type { InlinePriceTarget } from "../lib/inlinePrice";
import { unpricedKpiLink } from "../lib/unpricedKpi";
import { displayedTokens } from "../lib/tokenDisplayBasis";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";
import type { Filter, ModelLatencyBenchmark, NamedAmount, SortDir } from "../types";
import { BreakdownDrawers, BreakdownListRow, BreakdownTableHead, BreakdownTopRankPanel, type BreakdownMode } from "./BreakdownTableParts";
import { EmptyState } from "./EmptyState";
import { ExportableChart } from "./ExportableChart";
import { ExportButton } from "./ExportButton";
import { KpiCard } from "./Kpi";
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
  const [benchmarks, setBenchmarks] = useState<ModelLatencyBenchmark[]>([]);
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

  const option = useMemo(() => {
    const labels = visibleRows.map(label).reverse();
    const values = visibleRows
      .map((row) => (chartMetric === "cost" ? (row.cost ?? 0) : displayedTokens(row, basis)))
      .reverse();
    return breakdownBarOption(labels, values, theme, chartMetric);
  }, [visibleRows, label, theme, chartMetric, basis]);

  const stats = useMemo(() => {
    const totalTokens = rows.reduce((sum, row) => sum + displayedTokens(row, basis), 0);
    const unpricedCount = rows.filter((row) => row.unpriced).length;
    const totalCost = rows.reduce((sum, row) => sum + (row.cost ?? 0), 0);
    const hasCost = rows.some((row) => row.cost != null);
    const totalCacheSavings = rows.reduce((sum, row) => sum + (row.cache_savings_usd ?? 0), 0);
    const hasCacheSavings = rows.some((row) => row.cache_savings_usd != null);
    return { totalTokens, unpricedCount, totalCost, hasCost, totalCacheSavings, hasCacheSavings };
  }, [rows, basis]);

  const costKpi = formatUsdKpi(stats.hasCost ? stats.totalCost : null, !stats.hasCost);
  const savingsKpi = formatUsdKpi(
    stats.hasCacheSavings ? stats.totalCacheSavings : null,
    !stats.hasCacheSavings,
  );
  const top = rows.slice(0, 6);
  const maxTotal = Math.max(1, ...rows.map((row) => displayedTokens(row, basis)));
  const unpricedLink =
    onOpenUnpricedDiagnosis != null ? unpricedKpiLink(stats.unpricedCount) : null;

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
    const index = onFilterItem ? chartClickDataIndex(params) : null;
    const row = index == null ? undefined : visibleRows[visibleRows.length - 1 - index];
    if (row && (isModelView || canExpandProjectSessions(row.name))) {
      onFilterItem?.(row.name, "chart");
    }
  }

  const exportData = useMemo(
    () => buildBreakdownExport(visibleRows, isModelView, latencyByModel),
    [visibleRows, isModelView, latencyByModel, locale],
  );

  return (
    <div className="stack">
      <section className={isModelView ? "kpi-row" : "kpi-row kpi-row-4"}>
        <KpiCard icon={icon} tone="purple" label={t("覆盖条目")} value={formatTokens(rows.length)} />
        <KpiCard
          icon="tokens"
          tone="cyan"
          label={t("合计 Token")}
          value={formatTokens(stats.totalTokens)}
        />
        <KpiCard
          icon="cost"
          tone="orange"
          label={t("合计费用")}
          value={costKpi.value}
          title={costKpi.title}
        />
        {isModelView ? (
          <KpiCard
            icon="share"
            tone="cyan"
            label={t("缓存省钱估算")}
            value={savingsKpi.value}
            title={savingsKpi.title}
          />
        ) : null}
        <KpiCard
          icon="filter"
          tone="blue"
          label={t("单价未配置")}
          value={t("{v0} 项", { v0: stats.unpricedCount })}
          hint={unpricedLink?.hint ? t(unpricedLink.hint) : undefined}
          actionLabel={unpricedLink?.actionLabel}
          onClick={unpricedLink ? onOpenUnpricedDiagnosis : undefined}
        />
      </section>

      <BreakdownTopRankPanel
        mode={mode}
        top={top}
        maxTotal={maxTotal}
        showVendorBadge={showVendorBadge}
        label={label}
        onFilterItem={onFilterItem}
        onSetPrice={onSetPrice}
      />

      <div className="panel">
        <div className="panel-head">
          <div>
            <h2>{title}</h2>
            {isProjectView ? (
              <p className="panel-note">{t("Cursor 为账号用量，无项目路径，单独成一行。")}</p>
            ) : null}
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
          style={{ height: 360 }}
          filename={t("{v0}图", { v0: title })}
          onEvents={onFilterItem ? { click: handleChartClick } : undefined}
        />
      </div>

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
            <tbody>
              {visibleRows.map((row) => (
                <BreakdownListRow
                  key={row.name}
                  row={row}
                  mode={mode}
                  showVendorBadge={showVendorBadge}
                  filter={filter}
                  latency={isModelView ? latencyByModel.get(row.name) : undefined}
                  selectedName={selectedRow?.name ?? null}
                  rowRef={(node) => {
                    if (node) {
                      rowRefs.current.set(row.name, node);
                    } else {
                      rowRefs.current.delete(row.name);
                    }
                  }}
                  onSelectRow={selectRow}
                  onRowKeyDown={onRowKeyDown}
                  onSetPrice={onSetPrice}
                />
              ))}
              {visibleRows.length === 0 ? (
                <tr>
                  <td colSpan={isModelView ? 7 : 4} className="analytics-empty">
                    <EmptyState
                      icon={icon}
                      title={
                        rows.length > 0 && search.trim()
                          ? t("未找到匹配的条目")
                          : t("当前筛选条件下暂无数据")
                      }
                    />
                  </td>
                </tr>
              ) : null}
            </tbody>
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
