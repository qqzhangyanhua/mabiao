import { useState } from "react";
import { Icon } from "../icons";
import {
  conversationSourceLabel,
  conversationSourceOptions,
} from "../lib/conversationDisplay";
import {
  sourceLabel,
  sourceFilterOptions,
  customRangeFilter,
  projectLabel,
  providerChannel,
} from "../lib/format";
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
  MAX_PINNED_RANGES,
  createPinnedCustomRange,
  isRangePinned,
  type PinnedRangeItem,
} from "../lib/pinnedRanges";
import type { Filter, FilterOptions, View } from "../types";
import type { TokenDisplayBasis } from "../lib/tokenDisplayBasis";
import { FilterChipsBar } from "./FilterChipsBar";
import { FilterPresetMenu } from "./FilterPresetMenu";
import { TokenDisplayBasisSwitch } from "./TokenDisplayBasis";
import { viewTitle } from "./Sidebar";
import { RangeBackButton } from "./RangeBackButton";
import { PinnedRangeBar, TimeRangePicker } from "./TimeRangePicker";
import { Button } from "./ui/Button";
import { DatePicker } from "./ui/DatePicker";
import { MultiSelect } from "./ui/MultiSelect";
import { SourceIcon } from "./SourceIcon";
import { VendorIcon } from "./VendorIcon";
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
  const sourceOptions =
    view === "conversations"
      ? conversationSourceOptions(options.sources)
      : view === "application" || view === "trend" || view === "project"
        ? sourceFilterOptions(options.sources)
        : options.sources;
  const renderSourceLabel = view === "conversations" ? conversationSourceLabel : sourceLabel;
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

  return (
    <header className="topbar">
      <div className="topbar-main">
        <div>
          <h1>{title}</h1>
          <p>{subtitle}</p>
        </div>
        {showSharedDimensionFilters ? (
          <div className="topbar-actions">
            {onTokenBasisChange ? (
              <TokenDisplayBasisSwitch
                basis={tokenBasis}
                disabled={disabled}
                onChange={onTokenBasisChange}
              />
            ) : null}
            {onRangeBack ? <RangeBackButton disabled={disabled} onClick={onRangeBack} /> : null}
            <FilterPresetMenu
              presets={filterPresets}
              currentPreset={preset}
              currentFilter={filter}
              disabled={disabled}
              onApply={(item) => onApplyFilterPreset?.(item)}
              onSave={onSaveFilterPreset}
              onDelete={(id) => onDeleteFilterPreset?.(id)}
            />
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
                  {t("应用")}</Button>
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
            <Button
              variant="icon"
              disabled={disabled || refreshDisabled}
              onClick={onRefresh}
              title={t("刷新（R）")}
              aria-label={t("刷新数据")}
            >
              <Icon name="refresh" size={15} />
            </Button>
            <MultiSelect
              label={t("全部项目")}
              options={options.projects}
              selected={filter.projects}
              renderLabel={projectLabel}
              disabled={disabled}
              onChange={(projects) => handleDimensionChange("project", projects)}
            />
            <MultiSelect
              label={t("全部来源")}
              icon="filter"
              options={sourceOptions}
              selected={filter.sources}
              renderLabel={renderSourceLabel}
              renderIcon={(source) => <SourceIcon source={source} size={14} />}
              disabled={disabled}
              onChange={(sources) => handleDimensionChange("source", sources)}
            />
            <MultiSelect
              label={t("全部模型")}
              options={options.models}
              selected={filter.models}
              disabled={disabled}
              renderIcon={(model) => <VendorIcon name={model} size={14} />}
              onChange={(models) => handleDimensionChange("model", models)}
            />
            <MultiSelect
              label={t("全部接口")}
              options={options.providers}
              selected={filter.providers}
              disabled={disabled}
              renderLabel={(name) => t("{v0}（{v1}）", { v0: name, v1: providerChannel(name) })}
              onChange={(providers) => handleDimensionChange("provider", providers)}
            />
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
          onClearDimensions={() => {
            if (onClearDimensions) {
              onClearDimensions();
            } else {
              onChange(clearDimensionFilters(filter));
            }
          }}
        />
      ) : null}
    </header>
  );
}
