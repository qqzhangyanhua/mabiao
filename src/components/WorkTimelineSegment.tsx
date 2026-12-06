import { useLayoutEffect, useRef } from "react";
import {
  formatClock,
  formatDuration,
  formatTokens,
  formatTokensPerSecond,
  formatTtft,
  formatUsdAmount,
  projectLabel,
  sourceLabel,
} from "../lib/format";
import { speedDashTitle } from "../lib/speedAbsent";
import { SESSION_ENTRY_COPY } from "../lib/sessionEntryCopy";
import { brandToneClass, resolveSourceIconId } from "../lib/sourceIcon";
import type { HighlightState, ProjectedSegment } from "../lib/workTimeline";
import type { WorkSegment } from "../types";
import { SourceIcon, SourceLabel } from "./SourceIcon";
import { t } from "../i18n/index";

const TOOLTIP_GAP = 8;

export type TimelinePreview = { segment: WorkSegment; anchor: HTMLButtonElement };

export function WorkTimelineSegment({
  projection,
  top,
  highlight,
  tooltipId,
  onPreview,
  onSessionClick,
}: {
  projection: ProjectedSegment;
  top: number;
  highlight: HighlightState;
  tooltipId?: string;
  onPreview: (preview: TimelinePreview | null) => void;
  onSessionClick?: (session: { id: string; source: string }) => void;
}) {
  const { item, leftPct, widthPct, displayMode, clippedLeft, clippedRight } = projection;
  const { segment } = item;
  const project = projectLabel(segment.project);
  const sourceModel = `${sourceLabel(segment.source)}/${segment.model}`;
  const label = `${project} · ${sourceModel}`;
  const brand = resolveSourceIconId(segment.source);
  const tone = brand === "unknown" ? "tone-other" : brandToneClass(brand);
  const className = [
    "worktime-segment",
    tone,
    `is-${displayMode}`,
    clippedLeft && "is-clipped-left",
    clippedRight && "is-clipped-right",
    highlight !== "normal" && `is-${highlight}`,
  ]
    .filter(Boolean)
    .join(" ");

  return (
    <button
      type="button"
      className={className}
      style={{ left: `${leftPct}%`, width: `${widthPct}%`, top }}
      onClick={() => {
        onPreview(null);
        onSessionClick?.({ id: segment.session_id, source: segment.source });
      }}
      onMouseEnter={(event) => onPreview({ segment, anchor: event.currentTarget })}
      onMouseLeave={(event) => {
        if (!event.currentTarget.matches(":focus-visible")) onPreview(null);
      }}
      onFocus={(event) => {
        if (event.currentTarget.matches(":focus-visible")) {
          onPreview({ segment, anchor: event.currentTarget });
        }
      }}
      onBlur={(event) => {
        if (!event.currentTarget.matches(":hover")) onPreview(null);
      }}
      onKeyDown={(event) => {
        if (event.key === "Escape") onPreview(null);
      }}
      aria-label={t("{v0}，点击{v1}", { v0: label, v1: t(SESSION_ENTRY_COPY.openConversationRow) })}
      aria-describedby={tooltipId}
    >
      <SourceIcon source={segment.source} size={14} />
      {displayMode !== "icon" && (
        <span className="worktime-segment-text">
          {project}
          {displayMode === "full" && (
            <span className="worktime-segment-meta">{` · ${sourceModel}`}</span>
          )}
        </span>
      )}
    </button>
  );
}

export function WorkTimelineTooltip({ id, segment, anchor }: TimelinePreview & { id: string }) {
  const tooltipRef = useRef<HTMLDivElement>(null);

  useLayoutEffect(() => {
    const tooltip = tooltipRef.current;
    if (!tooltip) return;

    function place(card: HTMLDivElement) {
      const rect = anchor.getBoundingClientRect();
      const { width, height } = card.getBoundingClientRect();
      const maxLeft = window.innerWidth - width - TOOLTIP_GAP;
      const maxTop = window.innerHeight - height - TOOLTIP_GAP;
      const below = rect.bottom + TOOLTIP_GAP;
      const above = rect.top - TOOLTIP_GAP - height;
      const top = below > maxTop && rect.top > window.innerHeight - rect.bottom ? above : below;
      card.style.left = `${Math.max(TOOLTIP_GAP, Math.min(rect.left, maxLeft))}px`;
      card.style.top = `${Math.max(TOOLTIP_GAP, Math.min(top, maxTop))}px`;
      card.style.visibility =
        rect.bottom < 0 || rect.top >= window.innerHeight ? "hidden" : "visible";
    }

    const reposition = () => place(tooltip);
    reposition();
    window.addEventListener("resize", reposition);
    window.addEventListener("scroll", reposition, true);
    return () => {
      window.removeEventListener("resize", reposition);
      window.removeEventListener("scroll", reposition, true);
    };
  }, [anchor, segment]);

  return (
    <div ref={tooltipRef} className="worktime-tooltip" id={id} role="tooltip">
      <div className="worktime-tooltip-heading">
        <div className="worktime-tooltip-title">{projectLabel(segment.project)}</div>
        {segment.worktree_path ? (
          <div className="worktime-tooltip-model">
            {t("工作树")} {segment.worktree_path}
          </div>
        ) : null}
        <div className="worktime-tooltip-source">
          <SourceLabel source={segment.source} size={14} />
          <span className="worktime-tooltip-model">{segment.model || "—"}</span>
        </div>
      </div>
      <dl className="worktime-tooltip-grid">
        <dt>{t("开始")}</dt>
        <dd>{formatClock(segment.start)}</dd>
        <dt>{t("结束")}</dt>
        <dd>{formatClock(segment.end)}</dd>
      </dl>
      <dl className="worktime-tooltip-metrics">
        <div>
          <dt>{t("时长")}</dt>
          <dd>{formatDuration(segment.start, segment.end) ?? "—"}</dd>
        </div>
        <div>
          <dt>Token</dt>
          <dd>{formatTokens(segment.total_tokens)}</dd>
        </div>
        <div>
          <dt>{segment.cost != null && segment.unpriced ? t("费用（部分）") : t("费用")}</dt>
          <dd>{segment.cost != null ? formatUsdAmount(segment.cost) : "—"}</dd>
        </div>
        <div>
          <dt>{t("平均首字")}</dt>
          <dd>{formatTtft(segment.ttft_ms)}</dd>
        </div>
        <div>
          <dt>{t("平均速度")}</dt>
          <dd
            title={speedDashTitle(
              formatTokensPerSecond(segment.tokens_per_second),
              segment.tokens_per_second,
              segment.speed_absent_reason,
            )}
          >
            {formatTokensPerSecond(segment.tokens_per_second)}
          </dd>
        </div>
      </dl>
    </div>
  );
}
