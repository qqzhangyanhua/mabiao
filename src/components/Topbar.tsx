import { useState, type ReactNode } from "react";
import { Icon, type IconName } from "../icons";
import { useAnchoredPanel } from "../hooks/useAnchoredPanel";
import { useDismissible } from "../hooks/useDismissible";
import {
  conversationSourceLabel,
  conversationSourceOptions,
} from "../lib/conversationDisplay";
import {
  RANGE_PRESET_OPTIONS,
  sourceLabel,
  sourceFilterOptions,
  customRangeFilter,
  formatRangeLabel,
  projectLabel,
  providerChannel,
} from "../lib/format";
import {
  clearDimensionFilters,
  filterChips,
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
import type { Filter, FilterOptions, View } from "../types";
import type { TokenDisplayBasis } from "../lib/tokenDisplayBasis";
import { FilterPresetMenu } from "./FilterPresetMenu";
import { TokenDisplayBasisSwitch } from "./TokenDisplayBasis";
import { viewTitle } from "./Sidebar";
import { RangeBackButton } from "./RangeBackButton";
import { Button } from "./ui/Button";
import { DatePicker } from "./ui/DatePicker";
import { Select } from "./ui/Select";
import { SourceIcon } from "./SourceIcon";
import { VendorIcon } from "./VendorIcon";
import { t } from "../i18n/index";

const RANGE_OPTIONS = [...RANGE_PRESET_OPTIONS];

function chipLabel(chip: FilterChip): string {
  if (chip.kind === "project") {
    return projectLabel(chip.value);
  }
  if (chip.kind === "source") {
    return sourceLabel(chip.value);
  }
  if (chip.kind === "provider") {
    const name = chip.value || t("（未标注）");
    return t("{v0}（{v1}）", { v0: name, v1: providerChannel(chip.value) });
  }
  return chip.value;
}

const EMPTY_FILTER_PRESETS: readonly FilterPreset[] = [];
const NOOP_SAVE_PRESET = (_input: SaveFilterPresetInput): SaveFilterPresetResult => ({
  presets: [],
  saved: null,
  overwritten: false,
});

export function Topbar({
  view,
  filter,
  preset,
  options,
  disabled,
  refreshDisabled = false,
  filterPresets = EMPTY_FILTER_PRESETS,
  onPreset,
  onChange,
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
  options: FilterOptions;
  disabled: boolean;
  refreshDisabled?: boolean;
  filterPresets?: readonly FilterPreset[];
  onPreset: (preset: string, range?: { from: string | null; to: string | null }) => void;
  onChange: (filter: Filter) => void;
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
  const customOpen = preset === "custom";
  const customFrom = draft.key === rangeKey ? draft.from : committedFrom;
  const customTo = draft.key === rangeKey ? draft.to : committedTo;
  const chips = filterChips(filter);

  function selectPreset(value: string) {
    if (value === "custom") {
      if (preset !== "custom") {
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
            <Select
              icon="calendar"
              ariaLabel={t("时间范围")}
              disabled={disabled}
              value={customOpen ? "custom" : preset}
              displayLabel={customOpen ? t("自定义区间") : formatRangeLabel(filter, preset)}
              options={RANGE_OPTIONS}
              onChange={selectPreset}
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
              onChange={(projects) => onChange({ ...filter, projects })}
            />
            <MultiSelect
              label={t("全部来源")}
              icon="filter"
              options={sourceOptions}
              selected={filter.sources}
              renderLabel={renderSourceLabel}
              renderIcon={(source) => <SourceIcon source={source} size={14} />}
              disabled={disabled}
              onChange={(sources) => onChange({ ...filter, sources })}
            />
            <MultiSelect
              label={t("全部模型")}
              options={options.models}
              selected={filter.models}
              disabled={disabled}
              renderIcon={(model) => <VendorIcon name={model} size={14} />}
              onChange={(models) => onChange({ ...filter, models })}
            />
            <MultiSelect
              label={t("全部接口")}
              options={options.providers}
              selected={filter.providers}
              disabled={disabled}
              renderLabel={(name) => t("{v0}（{v1}）", { v0: name, v1: providerChannel(name) })}
              onChange={(providers) => onChange({ ...filter, providers })}
            />
          </div>
        ) : null}
      </div>
      {showSharedDimensionFilters && chips.length > 0 ? (
        <div className="filter-chips" aria-label={t("已选筛选")}>
          {chips.map((chip) => (
            <button
              key={chip.id}
              type="button"
              className="filter-chip"
              disabled={disabled}
              title={t("移除 {v0}", { v0: chipLabel(chip) })}
              onClick={() => onChange(removeFilterChip(filter, chip))}
            >
              {chip.kind === "source" ? <SourceIcon source={chip.value} size={14} /> : null}
              <span>{chipLabel(chip)}</span>
              <Icon name="close" size={11} />
            </button>
          ))}
          <Button
            variant="text"
            disabled={disabled}
            onClick={() => onChange(clearDimensionFilters(filter))}
          >
            {t("清空筛选")}</Button>
        </div>
      ) : null}
    </header>
  );
}

function MultiSelect({
  label,
  icon,
  options,
  selected,
  renderLabel,
  renderIcon,
  disabled,
  onChange,
}: {
  label: string;
  icon?: IconName;
  options: string[];
  selected: string[];
  renderLabel?: (value: string) => string;
  renderIcon?: (value: string) => ReactNode;
  disabled?: boolean;
  onChange: (values: string[]) => void;
}) {
  const { open, setOpen, rootRef } = useDismissible();
  const panelStyle = useAnchoredPanel(open, rootRef);
  const [query, setQuery] = useState("");
  const q = query.trim().toLowerCase();
  const visible = options.filter((option) => {
    const text = (renderLabel ? renderLabel(option) : option).toLowerCase();
    return q === "" || text.includes(q) || option.toLowerCase().includes(q);
  });

  function toggleValue(value: string) {
    if (selected.includes(value)) {
      onChange(selected.filter((item) => item !== value));
    } else {
      onChange([...selected, value]);
    }
  }

  const summary =
    selected.length === 0
      ? label
      : selected.length === 1
        ? renderLabel
          ? renderLabel(selected[0] ?? "")
          : (selected[0] ?? label)
        : t("已选 {v0} 项", { v0: selected.length });

  return (
    <div className="multi-select" ref={rootRef}>
      <button
        type="button"
        className="chip-field multi-select-trigger"
        disabled={disabled}
        onClick={() => setOpen((value) => !value)}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-label={`${label}：${summary}`}
      >
        {selected.length === 1 && selected[0] && renderIcon ? renderIcon(selected[0]) : null}
        {icon ? <Icon name={icon} size={14} /> : null}
        <span className="chip-range">{summary}</span>
        <Icon name="chevron" size={12} className={open ? "select-caret open" : "select-caret"} />
      </button>
      {open ? (
        <div className="multi-select-panel" role="listbox" aria-label={label} style={panelStyle}>
          <input
            className="multi-select-search"
            type="search"
            placeholder={t("搜索…")}
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            aria-label={t("{v0}搜索", { v0: label })}
          />
          <div className="multi-select-actions">
            <Button variant="text" onClick={() => onChange([])}>
              {t("清空")}</Button>
            <Button variant="text" onClick={() => onChange(options)}>
              {t("全选")}</Button>
          </div>
          <div className="multi-select-list">
            {visible.map((option) => (
              <label className="multi-select-item" key={option}>
                <input
                  type="checkbox"
                  checked={selected.includes(option)}
                  onChange={() => toggleValue(option)}
                />
                {renderIcon ? renderIcon(option) : null}
                <span>{renderLabel ? renderLabel(option) : option}</span>
              </label>
            ))}
            {visible.length === 0 ? <div className="multi-select-empty">{t("无匹配项")}</div> : null}
          </div>
        </div>
      ) : null}
    </div>
  );
}
