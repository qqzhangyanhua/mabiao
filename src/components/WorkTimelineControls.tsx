import { useId, useState } from "react";
import { Icon } from "../icons";
import { projectLabel, sourceLabel } from "../lib/format";
import {
  DAY_MINUTES,
  formatMinuteClock,
  FULL_DAY_VIEWPORT,
  MIN_VIEWPORT_SPAN,
  panViewport,
  zoomViewport,
  type TimelineFacet,
  type TimelineFacets,
  type TimelineFilter,
  type TimelineHighlight,
  type TimelineViewport,
} from "../lib/workTimeline";
import { SourceIcon } from "./SourceIcon";
import { t } from "../i18n/index";

const PREVIEW_PROJECTS = 4;

export function WorkTimelineControls({
  facets,
  filter,
  totalCount,
  filteredCount,
  highlight,
  viewport,
  onViewportChange,
  onToggleFilter,
  onHighlight,
  onClearFilter,
}: {
  facets: TimelineFacets;
  filter: TimelineFilter;
  totalCount: number;
  filteredCount: number;
  highlight: TimelineHighlight | null;
  viewport: TimelineViewport;
  onViewportChange: (update: (previous: TimelineViewport) => TimelineViewport) => void;
  onToggleFilter: (kind: keyof TimelineFilter, value: string) => void;
  onHighlight: (highlight: TimelineHighlight | null) => void;
  onClearFilter: () => void;
}) {
  const extraProjectsId = useId();
  const [expanded, setExpanded] = useState(false);
  const span = viewport.endMin - viewport.startMin;
  const isFullDay = span === DAY_MINUTES;
  const isFiltered = filter.source != null || filter.project != null;
  const canZoomIn = span > MIN_VIEWPORT_SPAN;
  const canPanLeft = viewport.startMin > 0;
  const canPanRight = viewport.endMin < DAY_MINUTES;
  const panStep = Math.max(15, Math.round(span * 0.25));

  const visibleProjects = facets.projects.filter(
    (facet, index) => index < PREVIEW_PROJECTS || (!expanded && facet.value === filter.project),
  );
  const extraProjects = facets.projects.filter((facet) => !visibleProjects.includes(facet));
  const projectLabels = new Map<string, number>();
  for (const { value } of facets.projects) {
    const label = projectLabel(value);
    projectLabels.set(label, (projectLabels.get(label) ?? 0) + 1);
  }

  function renderChip(kind: keyof TimelineFilter, facet: TimelineFacet, label: string) {
    const { value, count } = facet;
    const isSource = kind === "source";
    const active = filter[kind] === value;
    const linked = highlight?.kind === "segment" && highlight[kind] === value;
    return (
      <button
        key={value}
        type="button"
        className={`worktime-chip${active ? " is-active" : ""}${linked ? " is-linked" : ""}`}
        aria-pressed={active}
        aria-label={`${isSource ? t("来源") : t("项目")}：${label}（${count}）`}
        title={isSource ? undefined : value || label}
        onClick={() => onToggleFilter(kind, value)}
        onMouseEnter={() => onHighlight({ kind, value })}
        onMouseLeave={() => onHighlight(null)}
      >
        {isSource ? <SourceIcon source={value} size={13} /> : null}
        <span className="worktime-chip-text">{label}</span>
        <span className="worktime-chip-count">{count}</span>
      </button>
    );
  }

  function renderProject(facet: TimelineFacet) {
    const label = projectLabel(facet.value);
    const distinguish = (projectLabels.get(label) ?? 0) > 1;
    const parent = facet.value
      .split(/[/\\]+/)
      .filter(Boolean)
      .at(-2);
    return renderChip("project", facet, distinguish && parent ? `${label} · ${parent}` : label);
  }

  return (
    <div className="worktime-controls">
      <div className="worktime-toolbar">
        <div className="worktime-toolbar-meta">
          <span className="worktime-window-label">
            {`${formatMinuteClock(viewport.startMin)} – ${formatMinuteClock(viewport.endMin)}`}
          </span>
          {isFiltered ? (
            <span className="worktime-filter-status">
              <span>{t("当前显示 {v0} / {v1} 个片段", { v0: filteredCount, v1: totalCount })}</span>
              <button type="button" className="text-btn worktime-clear-btn" onClick={onClearFilter}>
                {t("清除筛选")}</button>
            </span>
          ) : (
            <span className="worktime-toolbar-hint">{t("拖拽标尺框选 · ⌘/Ctrl + 滚轮缩放")}</span>
          )}
        </div>
        <div className="worktime-zoom-actions">
          <button
            type="button"
            className="ghost-btn ghost-btn-sm"
            onClick={() => onViewportChange((prev) => panViewport(prev, -panStep))}
            disabled={!canPanLeft}
            aria-label={t("向左平移")}
            title={t("向左平移")}
          >
            <Icon name="chevron" size={12} />
          </button>
          <button
            type="button"
            className="ghost-btn ghost-btn-sm"
            onClick={() => onViewportChange((prev) => panViewport(prev, panStep))}
            disabled={!canPanRight}
            aria-label={t("向右平移")}
            title={t("向右平移")}
          >
            <Icon name="chevron" size={12} className="flip" />
          </button>
          <button
            type="button"
            className="ghost-btn ghost-btn-sm"
            onClick={() => onViewportChange((prev) => zoomViewport(prev, 2))}
            disabled={isFullDay}
            aria-label={t("缩小")}
          >
            {t("缩小")}</button>
          <button
            type="button"
            className="ghost-btn ghost-btn-sm"
            onClick={() => onViewportChange((prev) => zoomViewport(prev, 0.5))}
            disabled={!canZoomIn}
            aria-label={t("放大")}
          >
            {t("放大")}</button>
          <button
            type="button"
            className="ghost-btn ghost-btn-sm"
            onClick={() => onViewportChange(() => FULL_DAY_VIEWPORT)}
            disabled={isFullDay}
            aria-label={t("重置全天")}
          >
            {t("重置全天")}</button>
        </div>
      </div>
      {facets.sources.length > 0 && (
        <div className="worktime-facet-group" role="group" aria-label={t("来源")}>
          <span className="worktime-facet-label">{t("来源")}</span>
          <div className="worktime-chip-list">
            {facets.sources.map((facet) => renderChip("source", facet, sourceLabel(facet.value)))}
          </div>
        </div>
      )}
      {facets.projects.length > 0 && (
        <div className="worktime-facet-group" role="group" aria-label={t("项目")}>
          <span className="worktime-facet-label">{t("项目")}</span>
          <div className="worktime-projects">
            <div className="worktime-chip-list">
              {visibleProjects.map(renderProject)}
              {extraProjects.length > 0 && (
                <button
                  type="button"
                  className="worktime-chip worktime-more-projects"
                  aria-expanded={expanded}
                  aria-controls={extraProjectsId}
                  onClick={() => setExpanded(!expanded)}
                >
                  {expanded ? t("收起项目") : t("更多项目 ({v0})", { v0: extraProjects.length })}
                  <Icon name="chevron" size={11} />
                </button>
              )}
            </div>
            <div
              id={extraProjectsId}
              className="worktime-extra-projects"
              hidden={!expanded || extraProjects.length === 0}
            >
              <div className="worktime-chip-list">{extraProjects.map(renderProject)}</div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
