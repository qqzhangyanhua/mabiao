import { useState } from "react";
import { Icon } from "../icons";
import { customRangeFilter } from "../lib/format";
import {
  clearDimensionFilters,
  removeFilterChip,
  type FilterChip,
} from "../lib/filterChips";
import {
  localDateFromIso,
  viewHasSharedFilters,
  type FilterPreset,
  type SaveFilterPresetInput,
  type SaveFilterPresetResult,
} from "../lib/filterPresets";
import {
  annotatedFilterChips,
  hasActiveLentFilter,
  lentRangeLabel,
  type LentDimensionKind,
  type LentFilterState,
} from "../lib/lentFilters";
import {
  ANALYTICS_SUBVIEWS,
  CURSOR_SUBVIEWS,
  isAnalyticsView,
  isCursorView,
} from "../lib/nav";
import {
  MAX_PINNED_RANGES,
  createPinnedCustomRange,
  isRangePinned,
  type PinnedRangeItem,
} from "../lib/pinnedRanges";
import type { Filter, FilterOptions, View } from "../types";
import type { TokenDisplayBasis } from "../lib/tokenDisplayBasis";
import { DimensionFilterPopover } from "./DimensionFilterPopover";
import { FilterChipsBar } from "./FilterChipsBar";
import { FilterPresetMenu } from "./FilterPresetMenu";
import { TokenDisplayBasisSwitch } from "./TokenDisplayBasis";
import { viewTitle } from "./Sidebar";
import { RangeBackButton } from "./RangeBackButton";
import { PinnedRangeBar, TimeRangePicker } from "./TimeRangePicker";
import { Button } from "./ui/Button";
import { DatePicker } from "./ui/DatePicker";
import { t } from "../i18n/index";

const EMPTY_FILTER_PRESETS: readonly FilterPreset[] = [];
const EMPTY_PINNED_RANGES: readonly PinnedRangeItem[] = [];
const NOOP_SAVE_PRESET = (_input: SaveFilterPresetInput): SaveFilterPresetResult => ({
  presets: [],
  saved: null,
  overwritten: false,
});

export function Topbar({
  view,
  filter,
  preset,
  lentFilter = null,
  options,
  disabled,
  refreshDisabled = false,
  filterPresets = EMPTY_FILTER_PRESETS,
  pinnedRanges = EMPTY_PINNED_RANGES,
  onNavigate,
  onPreset,
  onChange,
  onExplicitDimensionChange,
  onRemoveChip,
  onClearDimensions,
  onClearLentFilters,
  onClearLentRange,
  onTogglePinRange,
  onUnpinRange,
  onRangeBack,
  onRefresh,
  onApplyFilterPreset,
  onSaveFilterPreset = NOOP_SAVE_PRESET,
  onDeleteFilterPreset,
  tokenBasis = "with_cache",
  onTokenBasisChange,
}: {
  view: View;
  filter: Filter;
  preset: string;
  lentFilter?: LentFilterState | null;
  options: FilterOptions;
  disabled: boolean;
  refreshDisabled?: boolean;
  filterPresets?: readonly FilterPreset[];
  pinnedRanges?: readonly PinnedRangeItem[];
  onNavigate?: (view: View) => void;
  onPreset: (preset: string, range?: { from: string | null; to: string | null }) => void;
  onChange: (filter: Filter) => void;
  onExplicitDimensionChange?: (kind: LentDimensionKind, values: string[]) => void;
  onRemoveChip?: (chip: FilterChip, lent: boolean) => void;
  onClearDimensions?: () => void;
  onClearLentFilters?: () => void;
  onClearLentRange?: () => void;
  onTogglePinRange?: (item: PinnedRangeItem) => void;
  onUnpinRange?: (id: string) => void;
  onRangeBack?: () => void;
  onRefresh: () => void;
  onApplyFilterPreset?: (item: FilterPreset) => void;
  onSaveFilterPreset?: (input: SaveFilterPresetInput) => SaveFilterPresetResult;
  onDeleteFilterPreset?: (id: string) => void;
  tokenBasis?: TokenDisplayBasis;
  onTokenBasisChange?: (basis: TokenDisplayBasis) => void;
}) {
  const { title, subtitle } = viewTitle(view);
  const showSharedDimensionFilters = viewHasSharedFilters(view);
  const inAnalytics = isAnalyticsView(view);
  const inCursor = isCursorView(view);
  const committedFrom = localDateFromIso(filter.from) ?? "";
  const committedTo = localDateFromIso(filter.to) ?? "";
  const rangeKey = `${preset}:${filter.from ?? ""}:${filter.to ?? ""}`;
  const [draft, setDraft] = useState({
    key: rangeKey,
    from: committedFrom,
    to: committedTo,
  });
  if (draft.key !== rangeKey) {
    setDraft({ key: rangeKey, from: committedFrom, to: committedTo });
  }
  const lentRangeText = lentRangeLabel(lentFilter, view);
  const hasLent = hasActiveLentFilter(lentFilter, view);
  const customOpen = preset === "custom" && lentRangeText === null;
  const customFrom = draft.key === rangeKey ? draft.from : committedFrom;
  const customTo = draft.key === rangeKey ? draft.to : committedTo;
  const customPinItem = createPinnedCustomRange(customFrom, customTo);
  const customRangePinned = customPinItem != null && isRangePinned(pinnedRanges, customPinItem.id);
  const atPinLimit = pinnedRanges.length >= MAX_PINNED_RANGES;
  const chips = annotatedFilterChips(filter, view, lentFilter);

  function selectPreset(value: string) {
    if (value === "custom") {
      if (preset !== "custom" || lentRangeText !== null) {
        onPreset("custom", { from: filter.from, to: filter.to });
      }
      return;
    }
    onPreset(value);
  }

  function applyCustomRange() {
    if (!customFrom || !customTo) {
      return;
    }
    onPreset("custom", customRangeFilter(customFrom, customTo));
  }

  function handleDimensionChange(kind: LentDimensionKind, values: string[]) {
    if (onExplicitDimensionChange) {
      onExplicitDimensionChange(kind, values);
      return;
    }
    if (kind === "project") onChange({ ...filter, projects: values });
    else if (kind === "source") onChange({ ...filter, sources: values });
    else if (kind === "model") onChange({ ...filter, models: values });
    else onChange({ ...filter, providers: values });
  }

  function handleClearDimensions() {
    if (onClearDimensions) {
      onClearDimensions();
    } else {
      onChange(clearDimensionFilters(filter));
    }
  }

  const subviews = inAnalytics ? ANALYTICS_SUBVIEWS : inCursor ? CURSOR_SUBVIEWS : null;

  return (
    <header className="topbar" data-tauri-drag-region>
      <div className="topbar-main" data-tauri-drag-region>
        <div className="topbar-title-block" data-tauri-drag-region>
          <div className="topbar-heading-line">
            <h1>{inAnalytics ? t("深度分析") : inCursor ? t("Cursor 专区") : title}</h1>
            <span className="topbar-subtitle" title={subtitle}>
              {subtitle}
            </span>
          </div>
          {subviews && onNavigate ? (
            <div
              className="topbar-subtabs"
              role="tablist"
              aria-label={inAnalytics ? t("深度分析") : t("Cursor 专区")}
            >
              {subviews.map((tab) => {
                const active = tab.id === view;
                return (
                  <button
                    key={tab.id}
                    type="button"
                    role="tab"
                    aria-selected={active}
                    className={active ? "topbar-subtab is-active" : "topbar-subtab"}
                    onClick={() => onNavigate(tab.id)}
                  >
                    <Icon name={tab.icon} size={13} />
                    <span>{t(tab.label)}</span>
                  </button>
                );
              })}
            </div>
          ) : null}
        </div>
        {showSharedDimensionFilters ? (
          <div className="topbar-actions">
            {onRangeBack ? <RangeBackButton disabled={disabled} onClick={onRangeBack} /> : null}
            <PinnedRangeBar
              pinnedRanges={pinnedRanges}
              preset={preset}
              filter={filter}
              lentRangeActive={lentRangeText !== null}
              disabled={disabled}
              onSelectPreset={onPreset}
              onUnpin={onUnpinRange}
            />
            <TimeRangePicker
              filter={filter}
              preset={preset}
              customOpen={customOpen}
              disabled={disabled}
              pinnedRanges={pinnedRanges}
              onSelectPreset={selectPreset}
              onTogglePin={onTogglePinRange}
            />
            {customOpen ? (
              <div className="custom-range">
                <DatePicker
                  ariaLabel={t("开始日期")}
                  disabled={disabled}
                  value={customFrom}
                  max={customTo || undefined}
                  onChange={(from) => setDraft({ key: rangeKey, from, to: customTo })}
                />
                <span>{t("至")}</span>
                <DatePicker
                  ariaLabel={t("结束日期")}
                  disabled={disabled}
                  value={customTo}
                  min={customFrom || undefined}
                  onChange={(to) => setDraft({ key: rangeKey, from: customFrom, to })}
                />
                <Button
                  variant="text"
                  disabled={disabled || !customFrom || !customTo}
                  onClick={applyCustomRange}
                >
                  {t("应用")}
                </Button>
                {onTogglePinRange ? (
                  <button
                    type="button"
                    className={customRangePinned ? "range-pin-btn is-pinned" : "range-pin-btn"}
                    disabled={disabled || customPinItem == null || (!customRangePinned && atPinLimit)}
                    aria-pressed={customRangePinned}
                    aria-label={
                      customRangePinned
                        ? t("取消固定当前自定义区间")
                        : t("固定当前自定义区间到快捷栏")
                    }
                    title={customRangePinned ? t("取消固定") : t("固定到顶部快捷栏")}
                    onClick={() => {
                      if (customPinItem) {
                        onTogglePinRange(customPinItem);
                      }
                    }}
                  >
                    <Icon name="pin" size={12} />
                  </button>
                ) : null}
              </div>
            ) : null}
            <DimensionFilterPopover
              view={view}
              filter={filter}
              options={options}
              disabled={disabled}
              onDimensionChange={handleDimensionChange}
              onClearAll={handleClearDimensions}
            />
            <FilterPresetMenu
              presets={filterPresets}
              currentPreset={preset}
              currentFilter={filter}
              disabled={disabled}
              onApply={(item) => onApplyFilterPreset?.(item)}
              onSave={onSaveFilterPreset}
              onDelete={(id) => onDeleteFilterPreset?.(id)}
            />
            {onTokenBasisChange ? (
              <TokenDisplayBasisSwitch
                basis={tokenBasis}
                disabled={disabled}
                onChange={onTokenBasisChange}
              />
            ) : null}
            <Button
              variant="icon"
              disabled={disabled || refreshDisabled}
              onClick={onRefresh}
              title={t("刷新（R）")}
              aria-label={t("刷新数据")}
            >
              <Icon name="refresh" size={14} />
            </Button>
          </div>
        ) : null}
      </div>
      {showSharedDimensionFilters ? (
        <FilterChipsBar
          chips={chips}
          hasLent={hasLent}
          lentRangeText={lentRangeText}
          disabled={disabled}
          onRemoveChip={(chip, lent) => {
            if (onRemoveChip) {
              onRemoveChip(chip, lent);
            } else {
              onChange(removeFilterChip(filter, chip));
            }
          }}
          onClearLentRange={onClearLentRange}
          onClearLentFilters={onClearLentFilters}
          onClearDimensions={handleClearDimensions}
        />
      ) : null}
    </header>
  );
}
