import {
  memo,
  useCallback,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
} from "react";
import { Icon, type IconName } from "../icons";
import { breakdownBarOption } from "../lib/chartTheme";
import type { ResolvedTheme } from "../hooks/useTheme";
import { canExpandProjectSessions } from "../lib/filterChips";
import { formatCost, formatTokens, formatUsdKpi, projectLabel } from "../lib/format";
import { unpricedKpiLink } from "../lib/unpricedKpi";
import type { Filter, NamedAmount } from "../types";
import { BreakdownProjectSessions } from "./BreakdownProjectSessions";
import { EmptyState } from "./EmptyState";
import { ExportableChart } from "./ExportableChart";
import { ExportButton } from "./ExportButton";
import { KpiCard } from "./Kpi";
import { SideDrawer, SideDrawerToolbar } from "./ui/SideDrawer";
import { ModelLabel } from "./VendorIcon";

const PROJECT_DRAWER_TITLE_ID = "project-session-drawer-title";

function rowClassName(selected: boolean, clickable: boolean): string | undefined {
  if (clickable) {
    return selected ? "clickable selected" : "clickable";
  }
  return selected ? "selected" : undefined;
}

function projectRowTitle(name: string, selected: boolean): string {
  if (!canExpandProjectSessions(name)) {
    return "账号用量无项目路径，点此查看说明";
  }
  return selected ? "会话明细已在抽屉中打开" : "在右侧抽屉查看该项目会话";
}

export const Breakdown = memo(function Breakdown({
  title,
  icon,
  rows,
  showVendorIcon,
  projectNames,
  filter,
  revision,
  theme,
  onOpenConversation,
  onOpenUnpricedDiagnosis,
  onError,
}: {
  title: string;
  icon: IconName;
  rows: NamedAmount[];
  showVendorIcon?: boolean;
  projectNames?: boolean;
  filter?: Filter;
  revision?: string;
  theme: ResolvedTheme;
  onOpenConversation?: (session: { id: string; source: string }) => void;
  onOpenUnpricedDiagnosis?: () => void;
  onError?: (error: unknown) => void;
}) {
  const [selectedProject, setSelectedProject] = useState<string | null>(null);
  const drawerBodyRef = useRef<HTMLDivElement>(null);
  const rowRefs = useRef(new Map<string, HTMLTableRowElement>());
  const pendingFocusRef = useRef<string | null>(null);
  const label = useCallback(
    (row: NamedAmount): string => (projectNames ? projectLabel(row.name) : row.name),
    [projectNames],
  );

  const option = useMemo(() => {
    const labels = rows.map(label).reverse();
    const values = rows.map((row) => row.total_tokens).reverse();
    return breakdownBarOption(labels, values, theme);
  }, [rows, label, theme]);

  const stats = useMemo(() => {
    const totalTokens = rows.reduce((sum, row) => sum + row.total_tokens, 0);
    const unpricedCount = rows.filter((row) => row.unpriced).length;
    const totalCost = rows.reduce((sum, row) => sum + (row.cost ?? 0), 0);
    const hasCost = rows.some((row) => row.cost != null);
    return { totalTokens, unpricedCount, totalCost, hasCost };
  }, [rows]);

  const costKpi = formatUsdKpi(stats.hasCost ? stats.totalCost : null, !stats.hasCost);
  const top = rows.slice(0, 6);
  const maxTotal = Math.max(1, ...rows.map((row) => row.total_tokens));
  const unpricedLink =
    onOpenUnpricedDiagnosis != null ? unpricedKpiLink(stats.unpricedCount) : null;
  const selectedProjectIndex =
    projectNames && filter && selectedProject
      ? rows.findIndex((row) => row.name === selectedProject)
      : -1;
  const selectedProjectName = selectedProjectIndex >= 0 ? rows[selectedProjectIndex].name : null;
  const prevProject = selectedProjectIndex > 0 ? rows[selectedProjectIndex - 1].name : null;
  const nextProject =
    selectedProjectIndex >= 0 && selectedProjectIndex < rows.length - 1
      ? rows[selectedProjectIndex + 1].name
      : null;

  function selectProject(name: string) {
    pendingFocusRef.current = null;
    if (name !== selectedProjectName && drawerBodyRef.current) {
      drawerBodyRef.current.scrollTop = 0;
    }
    setSelectedProject(name);
  }

  function closeProjectDrawer() {
    if (selectedProjectName) {
      pendingFocusRef.current = selectedProjectName;
    }
    setSelectedProject(null);
  }

  useLayoutEffect(() => {
    const target = pendingFocusRef.current;
    if (!target || selectedProjectName != null) {
      return;
    }
    rowRefs.current.get(target)?.focus();
    pendingFocusRef.current = null;
  });

  function onProjectRowKeyDown(event: KeyboardEvent<HTMLTableRowElement>, name: string) {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      selectProject(name);
    }
  }

  return (
    <div className="stack">
      <section className="kpi-row">
        <KpiCard icon={icon} tone="purple" label="覆盖条目" value={formatTokens(rows.length)} />
        <KpiCard
          icon="tokens"
          tone="cyan"
          label="合计 Token"
          value={formatTokens(stats.totalTokens)}
        />
        <KpiCard
          icon="cost"
          tone="orange"
          label="合计费用"
          value={costKpi.value}
          title={costKpi.title}
        />
        <KpiCard
          icon="filter"
          tone="blue"
          label="单价未配置"
          value={`${stats.unpricedCount} 项`}
          hint={unpricedLink?.hint}
          actionLabel={unpricedLink?.actionLabel}
          onClick={unpricedLink ? onOpenUnpricedDiagnosis : undefined}
        />
      </section>

      {top.length > 0 ? (
        <div className="panel">
          <div className="panel-head">
            <h2>Top {top.length}</h2>
            <span className="muted">按 Token 用量排序</span>
          </div>
          <ol className="rank-list">
            {top.map((row, index) => (
              <li key={row.name}>
                <span className="rank">{index + 1}</span>
                <span className="rank-name" title={row.name}>
                  {showVendorIcon ? (
                    <ModelLabel name={row.name} fallback={label(row)} />
                  ) : (
                    label(row)
                  )}
                </span>
                <span className="rank-bar">
                  <i style={{ width: `${(row.total_tokens / maxTotal) * 100}%` }} />
                </span>
                <span className="rank-val">{formatTokens(row.total_tokens)}</span>
              </li>
            ))}
          </ol>
        </div>
      ) : null}

      <div className="panel">
        <div className="panel-head">
          <div>
            <h2>{title}</h2>
            {projectNames ? (
              <p className="panel-note">Cursor 为账号用量，无项目路径，单独成一行。</p>
            ) : null}
          </div>
        </div>
        <ExportableChart option={option} style={{ height: 360 }} filename={`${title}图`} />
      </div>
      <div className="panel">
        <div className="panel-head">
          <div>
            <h2>明细列表</h2>
          </div>
          <ExportButton
            filename={title}
            headers={["名称", "占比", "Token", "费用"]}
            rows={rows.map((row) => [
              projectNames ? projectLabel(row.name) : row.name,
              `${(row.share * 100).toFixed(1)}%`,
              row.total_tokens,
              row.cost ?? "",
            ])}
            ccusageFilter={filter}
          />
        </div>
        {projectNames && rows.length > 0 ? (
          <p className="session-below-bridge" role="note">
            <Icon name="chevron" size={14} className="flip" />
            点下面一行，在右侧抽屉查看该项目的全部会话
          </p>
        ) : null}
        <div className="table-scroll">
          <table>
            <thead>
              <tr>
                <th>名称</th>
                <th>占比</th>
                <th>Token</th>
                <th>费用</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((row) => (
                <BreakdownListRow
                  key={row.name}
                  row={row}
                  projectNames={projectNames}
                  showVendorIcon={showVendorIcon}
                  filter={filter}
                  selectedProjectName={selectedProjectName}
                  rowRef={(node) => {
                    if (node) {
                      rowRefs.current.set(row.name, node);
                    } else {
                      rowRefs.current.delete(row.name);
                    }
                  }}
                  onSelectProject={selectProject}
                  onProjectRowKeyDown={onProjectRowKeyDown}
                />
              ))}
              {rows.length === 0 ? (
                <tr>
                  <td colSpan={4} className="analytics-empty">
                    <EmptyState icon={icon} title="当前筛选条件下暂无数据" />
                  </td>
                </tr>
              ) : null}
            </tbody>
          </table>
        </div>
      </div>
      {projectNames && filter && selectedProjectName ? (
        <SideDrawer
          titleId={PROJECT_DRAWER_TITLE_ID}
          backdropTestId="project-session-backdrop"
          onClose={closeProjectDrawer}
        >
          <BreakdownProjectSessions
            titleId={PROJECT_DRAWER_TITLE_ID}
            bodyRef={drawerBodyRef}
            headerActions={
              <SideDrawerToolbar
                nav={
                  rows.length > 1
                    ? {
                        groupLabel: "切换项目",
                        prevLabel: "上一项目",
                        nextLabel: "下一项目",
                        canPrev: prevProject != null,
                        canNext: nextProject != null,
                        onPrev: () => {
                          if (prevProject) {
                            selectProject(prevProject);
                          }
                        },
                        onNext: () => {
                          if (nextProject) {
                            selectProject(nextProject);
                          }
                        },
                      }
                    : undefined
                }
                closeLabel="关闭项目会话"
                onClose={closeProjectDrawer}
              />
            }
            filter={filter}
            project={selectedProjectName}
            revision={revision ?? ""}
            onOpenConversation={onOpenConversation}
            onError={onError}
          />
        </SideDrawer>
      ) : null}
    </div>
  );
});

function BreakdownListRow({
  row,
  projectNames,
  showVendorIcon,
  filter,
  selectedProjectName,
  rowRef,
  onSelectProject,
  onProjectRowKeyDown,
}: {
  row: NamedAmount;
  projectNames?: boolean;
  showVendorIcon?: boolean;
  filter?: Filter;
  selectedProjectName: string | null;
  rowRef?: (node: HTMLTableRowElement | null) => void;
  onSelectProject: (name: string) => void;
  onProjectRowKeyDown: (event: KeyboardEvent<HTMLTableRowElement>, name: string) => void;
}) {
  const displayName = projectNames ? projectLabel(row.name) : row.name;
  const projectClickable = Boolean(projectNames && filter);
  const selected = projectClickable && selectedProjectName === row.name;
  const nameCell = showVendorIcon ? (
    <ModelLabel name={row.name} fallback={displayName} />
  ) : (
    displayName
  );
  return (
    <tr
      ref={projectClickable ? rowRef : undefined}
      className={rowClassName(selected, projectClickable)}
      tabIndex={projectClickable ? 0 : undefined}
      aria-expanded={projectClickable ? selected : undefined}
      aria-selected={projectClickable ? selected : undefined}
      title={projectClickable ? projectRowTitle(row.name, selected) : undefined}
      onClick={projectClickable ? () => onSelectProject(row.name) : undefined}
      onKeyDown={projectClickable ? (event) => onProjectRowKeyDown(event, row.name) : undefined}
    >
      <td title={row.name}>
        {projectClickable ? (
          <span className="breakdown-expand-toggle">
            <Icon name="chevron" size={12} className="breakdown-expand-caret" />
            {nameCell}
          </span>
        ) : (
          nameCell
        )}
      </td>
      <td>
        <span className="cell-bar">
          <i style={{ width: `${row.share * 100}%` }} />
        </span>
        <span className="cell-bar-label">{(row.share * 100).toFixed(1)}%</span>
      </td>
      <td>{formatTokens(row.total_tokens)}</td>
      <td>
        {formatCost(row.cost, row.unpriced)}
        {row.unpriced ? " · 单价未配置" : ""}
      </td>
    </tr>
  );
}
