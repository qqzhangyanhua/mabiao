import { Icon } from "../icons";
import { groupHasRelocatableClaudeProject } from "../lib/claudeRelocate";
import type { ConversationProjectGroup } from "../lib/conversationCatalogGrouping";
import {
  capabilityLabel,
  conversationSourceLabel,
  conversationFileUnavailableLabel,
  conversationRangeLabel,
  conversationRangeTitle,
  conversationStatusLabel,
  conversationWorkNotesSnippet,
  conversationWorkNotesSummaries,
  workNotesGeneratedLabel,
} from "../lib/conversationDisplay";
import { formatClock, formatCost, formatTokens, projectLabel } from "../lib/format";
import { HighlightedSnippet } from "../lib/highlightMatch";
import { ConversationProjectGroupMenu } from "./ConversationProjectGroupMenu";
import { ResponseTimingCells, SortArrow } from "./SessionTableParts";
import { SourceLabel } from "./SourceIcon";
import type { ConversationCatalogRowProps } from "./type";
import type { CatalogSortKey, SortDir } from "../types";
import { Button } from "./ui/Button";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";
import { displayedTokens } from "../lib/tokenDisplayBasis";
import { t } from "../i18n/index";

export function ConversationCatalogRow({
  row,
  maxTotal,
  searching = false,
  highlightQuery = "",
  selectionMode = false,
  selected = false,
  trashEligible = true,
  trashDisabledReason = null,
  onToggleSelect,
  onOpen,
  onSummarize,
  onViewSummary,
}: ConversationCatalogRowProps) {
  const basis = useTokenDisplayBasis();
  const tokens = displayedTokens(row, basis);
  const rangeTitle = conversationRangeTitle(row);
  const workNotesSnippet = conversationWorkNotesSnippet(row);
  const hasSummary = conversationWorkNotesSummaries(row).length > 0;
  const rowClasses = [
    !selectionMode || trashEligible ? "clickable" : "",
    selectionMode && selected ? "conversation-trash-row-selected" : "",
    selectionMode && !trashEligible ? "conversation-trash-row-disabled" : "",
  ]
    .filter(Boolean)
    .join(" ");

  function handleActivate() {
    if (selectionMode) {
      if (trashEligible) {
        onToggleSelect?.(row);
      }
      return;
    }
    onOpen(row);
  }

  return (
    <tr
      className={rowClasses || undefined}
      tabIndex={selectionMode ? undefined : 0}
      aria-label={selectionMode ? undefined : t("打开对话：{v0}", { v0: row.title })}
      onClick={handleActivate}
      onKeyDown={(event) => {
        if (!selectionMode && (event.key === "Enter" || event.key === " ")) {
          event.preventDefault();
          handleActivate();
        }
      }}
    >
      {selectionMode ? (
        <td
          className="conversation-trash-check-col"
          onClick={(event) => event.stopPropagation()}
        >
          <input
            type="checkbox"
            checked={selected && trashEligible}
            disabled={!trashEligible}
            aria-label={t("选择会话：{v0}", { v0: row.title || row.session_id })}
            title={trashDisabledReason ?? undefined}
            onChange={() => {
              if (trashEligible) {
                onToggleSelect?.(row);
              }
            }}
          />
        </td>
      ) : null}
      <td title={row.title}>
        <div className="conversation-title-cell">
          <strong>{row.title}</strong>
          <span className="mono">{row.session_id}</span>
          {row.branch_count || row.subagent_count ? (
            <span className="conversation-family-counts">
              {row.branch_count ? (
                <span className="conversation-family-count is-branch">
                  {t("{v0} 个分支", { v0: row.branch_count })}
                </span>
              ) : null}
              {row.subagent_count ? (
                <span className="conversation-family-count is-subagent">
                  {t("{v0} 个子代理", { v0: row.subagent_count })}
                </span>
              ) : null}
            </span>
          ) : null}
          {selectionMode && !trashEligible && trashDisabledReason ? (
            <span
              className="conversation-trash-disabled-reason"
              title={t("不可移入：{v0}", { v0: trashDisabledReason })}
            >
              {trashDisabledReason}
            </span>
          ) : null}
          {workNotesSnippet ? (
            <span className="conversation-work-notes-snippet" title={workNotesSnippet}>
              {workNotesSnippet}
            </span>
          ) : null}
          {row.match_field === "body" && row.match_snippet ? (
            <HighlightedSnippet
              className="conversation-match-snippet"
              text={row.match_snippet}
              query={highlightQuery}
            />
          ) : null}
        </div>
      </td>
      <td>
        <SourceLabel source={row.source} fallback={conversationSourceLabel(row.source)} />
      </td>
      <td title={row.project}>{projectLabel(row.canonical_project?.trim() || row.project)}</td>
      <td>{row.model || t("未标注")}</td>
      <td>
        <span className="cell-bar">
          <i style={{ width: `${(tokens / maxTotal) * 100}%` }} />
        </span>
        <span className="cell-bar-label">{formatTokens(tokens)}</span>
      </td>
      <td title={row.unpriced ? t("部分轮次单价未配置") : undefined}>
        {row.total_tokens === 0 && row.cost == null ? "—" : formatCost(row.cost, row.unpriced)}
        {row.unpriced && (row.total_tokens > 0 || row.cost != null) ? (
          <span className="muted"> *</span>
        ) : null}
      </td>
      <ResponseTimingCells timing={row} />
      <td title={rangeTitle || undefined}>{conversationRangeLabel(row)}</td>
      <td>
        <div className="conversation-capabilities">
          {row.capabilities.length > 0 ? (
            row.capabilities.map((capability) => (
              <span key={capability}>{capabilityLabel(capability)}</span>
            ))
          ) : (
            <span>{t("仅元数据")}</span>
          )}
        </div>
      </td>
      <td>
        <div className="conversation-row-statuses">
          <span className={`conversation-status status-${row.support_status}`}>
            {conversationStatusLabel(row.support_status)}
          </span>
          {row.generated_by_work_notes ? (
            <span className="conversation-status status-generated">{workNotesGeneratedLabel()}</span>
          ) : null}
          {row.file_available ? null : (
            <span className="conversation-file-unavailable">
              <Icon name="alertTriangle" size={12} />
              {conversationFileUnavailableLabel(row.source)}
            </span>
          )}
          {searching && row.event_index_ready === false ? (
            <span className="conversation-index-pending">{t("正文索引未就绪，当前只搜标题")}</span>
          ) : null}
          {hasSummary ? (
            <Button
              variant="text"
              onClick={(event) => {
                event.stopPropagation();
                onViewSummary(row);
              }}
              onKeyDown={(event) => event.stopPropagation()}
            >
              {t("查看摘要")}</Button>
          ) : null}
          {row.generated_by_work_notes ? null : (
            <Button
              variant="text"
              onClick={(event) => {
                event.stopPropagation();
                onSummarize(row);
              }}
              onKeyDown={(event) => event.stopPropagation()}
            >
              {t("生成摘要")}</Button>
          )}
        </div>
      </td>
    </tr>
  );
}

function projectGroupHeading(group: ConversationProjectGroup): { name: string; sub: string } {
  if (group.kind === "draft") {
    return { name: t("草稿会话"), sub: t("临时草稿工作区") };
  }
  if (group.kind === "other") {
    return { name: t("其他文件夹"), sub: t("临时目录、根目录与隐藏目录") };
  }
  return { name: group.label, sub: group.path };
}

export function CatalogSortableHead({
  label,
  column,
  sortBy,
  sortDir,
  ariaLabel,
  className,
  sortExplicit,
  onSort,
}: {
  label: string;
  column: CatalogSortKey;
  sortBy: CatalogSortKey;
  sortDir: SortDir;
  ariaLabel: string;
  className?: string;
  sortExplicit: boolean;
  onSort: (column: CatalogSortKey) => void;
}) {
  const active = sortExplicit && sortBy === column;
  return (
    <th
      className={className}
      aria-sort={active ? (sortDir === "asc" ? "ascending" : "descending") : "none"}
    >
      <button type="button" className="sort-th" aria-label={ariaLabel} onClick={() => onSort(column)}>
        {label}
        <SortArrow active={active} dir={sortDir} />
      </button>
    </th>
  );
}

export function ConversationProjectGroupRow({
  group,
  expanded,
  colSpan,
  onToggle,
  onRelocateProject,
}: {
  group: ConversationProjectGroup;
  expanded: boolean;
  colSpan: number;
  onToggle: (group: ConversationProjectGroup) => void;
  onRelocateProject?: (group: ConversationProjectGroup) => void;
}) {
  const heading = projectGroupHeading(group);
  const basis = useTokenDisplayBasis();
  const tokens = group.rows.reduce((total, row) => total + displayedTokens(row, basis), 0);
  const canRelocate = Boolean(onRelocateProject) && groupHasRelocatableClaudeProject(group);
  return (
    <tr className={`conversation-project-group-row kind-${group.kind}`}>
      <td colSpan={colSpan}>
        <div className="conversation-project-group-bar">
          <button
            type="button"
            className="conversation-project-group-toggle"
            aria-expanded={expanded}
            onClick={() => onToggle(group)}
          >
            <span className="conversation-project-group-main">
              <Icon name="chevron" size={12} className="conversation-project-group-chevron" />
              <span className="conversation-project-group-name">{heading.name}</span>
              <span className="conversation-project-group-path" title={heading.sub}>
                {heading.sub}
              </span>
            </span>
            <span className="conversation-project-group-meta">
              <span className="conversation-project-group-count">
                {t("{v0} 场会话", { v0: group.rows.length })}
              </span>
              <span>{formatTokens(tokens)} tok</span>
              {group.latestAt ? <span>{formatClock(group.latestAt)}</span> : null}
            </span>
          </button>
          {canRelocate ? (
            <ConversationProjectGroupMenu onRelocate={() => onRelocateProject?.(group)} />
          ) : null}
        </div>
      </td>
    </tr>
  );
}
