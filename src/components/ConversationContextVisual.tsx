import { useMemo, useState } from "react";
import { t } from "../i18n/index";
import {
  CONTEXT_GRID_CELL_COUNT,
  contextAllocationCategoryLabel,
  layoutContextTreemap,
  type ContextAllocation,
  type ContextAllocationItem,
} from "../lib/contextAllocation";
import { formatContextVolume } from "../lib/conversationContext";
import { formatTokens } from "../lib/format";
import { Segmented, type SegmentedOption } from "./ui/Segmented";

type ContextVisualMode = "grid" | "treemap";

const VIEW_MODES: readonly SegmentedOption<ContextVisualMode>[] = [
  { value: "grid", label: "400 格方块图" },
  { value: "treemap", label: "面积树图" },
];

export function ConversationContextVisual({
  allocation,
  hoveredItemKey,
  selectedItemKey,
  canClearSelection = false,
  onHoverItem,
  onSelectItem,
  onClearSelection,
}: {
  allocation: ContextAllocation;
  hoveredItemKey: string | null;
  selectedItemKey: string | null;
  canClearSelection?: boolean;
  onHoverItem: (itemKey: string | null) => void;
  onSelectItem: (itemKey: string) => void;
  onClearSelection: () => void;
}) {
  const [mode, setMode] = useState<ContextVisualMode>("grid");

  const itemByKey = useMemo(() => {
    const map = new Map<string, ContextAllocationItem>();
    for (const entry of allocation.items) {
      map.set(entry.itemKey, entry);
    }
    return map;
  }, [allocation.items]);

  const firstCellIndexByKey = useMemo(() => {
    const map = new Map<string, number>();
    for (const cell of allocation.cells) {
      if (!map.has(cell.itemKey)) {
        map.set(cell.itemKey, cell.index);
      }
    }
    return map;
  }, [allocation.cells]);

  const treemapRects = useMemo(
    () => (mode === "treemap" ? layoutContextTreemap(allocation) : []),
    [allocation, mode],
  );

  const activeItemKey = hoveredItemKey ?? selectedItemKey;
  const activeEntry = activeItemKey ? (itemByKey.get(activeItemKey) ?? null) : null;
  const totalVolume = formatContextVolume(allocation.totalChars, allocation.volumeIsEstimate);

  return (
    <section
      className="conversation-context-visual"
      aria-label={t("已注入上下文构成")}
    >
      <header className="conversation-context-visual-head">
        <div className="conversation-context-visual-title">
          <h4>{t("已注入上下文构成")}</h4>
          {allocation.fromCache ? (
            <span className="conversation-context-visual-tag is-cache">{t("缓存度量")}</span>
          ) : null}
          <span className="conversation-context-visual-total muted">
            {totalVolume} · {t("{v0} 字符", { v0: formatTokens(allocation.totalChars) })}
          </span>
        </div>
        <Segmented
          value={mode}
          options={VIEW_MODES}
          ariaLabel="上下文分布视图"
          onChange={setMode}
        />
      </header>

      <div className="conversation-context-visual-legend">
        {allocation.categories.map((summary) => (
          <span key={summary.category} className="conversation-context-legend-item">
            <span
              className={`conversation-context-swatch cat-${summary.category}`}
              aria-hidden="true"
            />
            <span>{contextAllocationCategoryLabel(summary.category)}</span>
            <span className="muted">{formatSharePercent(summary.share)}</span>
          </span>
        ))}
      </div>

      {mode === "grid" ? (
        <div
          className="conversation-context-grid"
          role="group"
          aria-label={t("400 格上下文方块图")}
          onMouseLeave={() => onHoverItem(null)}
        >
          {allocation.cells.map((cell) => {
            const entry = itemByKey.get(cell.itemKey);
            const active = activeItemKey === cell.itemKey;
            const selected = selectedItemKey === cell.itemKey;
            const dimmed = activeItemKey !== null && !active;
            const label = entry ? formatItemTooltip(entry, allocation.volumeIsEstimate) : cell.itemKey;
            const isFirstCell = firstCellIndexByKey.get(cell.itemKey) === cell.index;
            return (
              <button
                key={cell.index}
                type="button"
                tabIndex={isFirstCell ? 0 : -1}
                className={cellClasses({
                  base: "conversation-context-cell",
                  category: cell.category,
                  ordinal: cell.categoryOrdinal,
                  isNoise: cell.isNoise,
                  active,
                  selected,
                  dimmed,
                })}
                data-context-cell-index={cell.index}
                data-context-item-key={cell.itemKey}
                aria-label={label}
                aria-pressed={selected}
                title={label}
                onMouseEnter={() => onHoverItem(cell.itemKey)}
                onFocus={() => onHoverItem(cell.itemKey)}
                onBlur={() => onHoverItem(null)}
                onClick={() => onSelectItem(cell.itemKey)}
              />
            );
          })}
        </div>
      ) : (
        <div
          className="conversation-context-treemap"
          role="group"
          aria-label={t("上下文面积树图")}
          onMouseLeave={() => onHoverItem(null)}
        >
          {treemapRects.map((rect) => {
            const entry = itemByKey.get(rect.itemKey);
            const active = activeItemKey === rect.itemKey;
            const selected = selectedItemKey === rect.itemKey;
            const dimmed = activeItemKey !== null && !active;
            const label = entry ? formatItemTooltip(entry, allocation.volumeIsEstimate) : rect.label;
            const showTitle = rect.width >= 10 && rect.height >= 16;
            const showShare = rect.width >= 14 && rect.height >= 26;
            return (
              <button
                key={rect.itemKey}
                type="button"
                className={cellClasses({
                  base: "conversation-context-treemap-tile",
                  category: rect.category,
                  ordinal: rect.categoryOrdinal,
                  isNoise: rect.isNoise,
                  active,
                  selected,
                  dimmed,
                })}
                style={{
                  left: `${rect.left}%`,
                  top: `${rect.top}%`,
                  width: `${rect.width}%`,
                  height: `${rect.height}%`,
                }}
                data-context-item-key={rect.itemKey}
                aria-label={label}
                aria-pressed={selected}
                title={label}
                onMouseEnter={() => onHoverItem(rect.itemKey)}
                onFocus={() => onHoverItem(rect.itemKey)}
                onBlur={() => onHoverItem(null)}
                onClick={() => onSelectItem(rect.itemKey)}
              >
                {showTitle ? (
                  <span className="conversation-context-treemap-label">{t(rect.label)}</span>
                ) : null}
                {showShare ? (
                  <span className="conversation-context-treemap-share">
                    {formatSharePercent(rect.share)}
                  </span>
                ) : null}
              </button>
            );
          })}
        </div>
      )}

      <div className="conversation-context-visual-inspector">
        {activeEntry ? (
          <>
            <span
              className={`conversation-context-swatch cat-${activeEntry.category}`}
              aria-hidden="true"
            />
            <span className="conversation-context-inspector-cat muted">
              {contextAllocationCategoryLabel(activeEntry.category)}
            </span>
            <strong className="conversation-context-inspector-label">
              {t(activeEntry.item.label)}
            </strong>
            <span className="muted">{formatSharePercent(activeEntry.share)}</span>
            <span className="muted">
              {formatContextVolume(activeEntry.charCount, allocation.volumeIsEstimate)}
            </span>
            <span className="muted">
              {t("{v0} 字符", { v0: formatTokens(activeEntry.charCount) })}
            </span>
            <span className="muted">
              {t("{v0} / {v1} 格", { v0: activeEntry.cellCount, v1: CONTEXT_GRID_CELL_COUNT })}
            </span>
            {activeEntry.isNoise ? (
              <span className="conversation-context-visual-tag is-noise">{t("噪音")}</span>
            ) : null}
            {canClearSelection && selectedItemKey === activeEntry.itemKey ? (
              <button
                type="button"
                className="conversation-context-inspector-clear"
                onClick={onClearSelection}
              >
                {t("清除锁定")}
              </button>
            ) : null}
          </>
        ) : (
          <span className="muted">
            {t("悬浮或点击色块与下方条目双向联动；仅统计真实已注入分段。")}
          </span>
        )}
      </div>
    </section>
  );
}

function cellClasses({
  base,
  category,
  ordinal,
  isNoise,
  active,
  selected,
  dimmed,
}: {
  base: string;
  category: string;
  ordinal: number;
  isNoise: boolean;
  active: boolean;
  selected: boolean;
  dimmed: boolean;
}): string {
  const parts = [base, `cat-${category}`, `shade-${ordinal % 3}`];
  if (isNoise) parts.push("is-noise");
  if (active) parts.push("is-active");
  if (selected) parts.push("is-selected");
  if (dimmed) parts.push("is-dimmed");
  return parts.join(" ");
}

function formatSharePercent(share: number): string {
  const pct = share * 100;
  return pct < 0.1 && pct > 0 ? "<0.1%" : `${pct.toFixed(1)}%`;
}

function formatItemTooltip(entry: ContextAllocationItem, volumeIsEstimate: boolean): string {
  const parts = [
    contextAllocationCategoryLabel(entry.category),
    t(entry.item.label),
    formatSharePercent(entry.share),
    formatContextVolume(entry.charCount, volumeIsEstimate),
    t("{v0} / {v1} 格", { v0: entry.cellCount, v1: CONTEXT_GRID_CELL_COUNT }),
  ];
  if (entry.isNoise) {
    parts.push(t("噪音"));
  }
  return parts.join(" · ");
}
