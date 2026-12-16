import { Icon } from "../icons";
import { useAnchoredPanel } from "../hooks/useAnchoredPanel";
import { useDismissible } from "../hooks/useDismissible";
import {
  conversationSourceLabel,
  conversationSourceOptions,
} from "../lib/conversationDisplay";
import { projectLabel, providerChannel, sourceFilterOptions, sourceLabel } from "../lib/format";
import type { LentDimensionKind } from "../lib/lentFilters";
import type { Filter, FilterOptions, View } from "../types";
import { SourceIcon } from "./SourceIcon";
import { VendorIcon } from "./VendorIcon";
import { Button } from "./ui/Button";
import { MultiSelect } from "./ui/MultiSelect";
import { t } from "../i18n/index";

export function DimensionFilterPopover({
  view,
  filter,
  options,
  disabled,
  onDimensionChange,
  onClearAll,
}: {
  view: View;
  filter: Filter;
  options: FilterOptions;
  disabled: boolean;
  onDimensionChange: (kind: LentDimensionKind, values: string[]) => void;
  onClearAll: () => void;
}) {
  const { open, setOpen, rootRef } = useDismissible();
  const panelStyle = useAnchoredPanel(open, rootRef, "right", 320);

  const sourceOptions =
    view === "conversations"
      ? conversationSourceOptions(options.sources)
      : view === "application" || view === "trend" || view === "project"
        ? sourceFilterOptions(options.sources)
        : options.sources;
  const renderSourceLabel = view === "conversations" ? conversationSourceLabel : sourceLabel;

  const activeCount =
    filter.projects.length +
    filter.sources.length +
    filter.models.length +
    filter.providers.length;

  return (
    <div className="dim-filter-popover" ref={rootRef}>
      <button
        type="button"
        className={
          activeCount > 0 ? "chip-field dim-filter-trigger is-active" : "chip-field dim-filter-trigger"
        }
        disabled={disabled}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-label={t("筛选条件")}
        onClick={() => setOpen((value) => !value)}
      >
        <Icon name="sliders" size={14} />
        <span className="chip-range">{t("筛选")}</span>
        {activeCount > 0 ? <span className="dim-filter-count">{activeCount}</span> : null}
        <Icon name="chevron" size={12} className={open ? "select-caret open" : "select-caret"} />
      </button>

      {open ? (
        <div
          className="dim-filter-panel"
          role="dialog"
          aria-label={t("筛选条件")}
          style={panelStyle}
        >
          <div className="dim-filter-head">
            <span className="dim-filter-title">{t("筛选条件")}</span>
            {activeCount > 0 ? (
              <Button variant="text" onClick={onClearAll}>
                {t("清空全部筛选")}
              </Button>
            ) : null}
          </div>
          <div className="dim-filter-grid">
            <div className="dim-filter-row">
              <span className="dim-filter-label">{t("项目")}</span>
              <MultiSelect
                label={t("全部项目")}
                options={options.projects}
                selected={filter.projects}
                renderLabel={projectLabel}
                disabled={disabled}
                onChange={(projects) => onDimensionChange("project", projects)}
              />
            </div>
            <div className="dim-filter-row">
              <span className="dim-filter-label">{t("来源")}</span>
              <MultiSelect
                label={t("全部来源")}
                icon="filter"
                options={sourceOptions}
                selected={filter.sources}
                renderLabel={renderSourceLabel}
                renderIcon={(source) => <SourceIcon source={source} size={14} />}
                disabled={disabled}
                onChange={(sources) => onDimensionChange("source", sources)}
              />
            </div>
            <div className="dim-filter-row">
              <span className="dim-filter-label">{t("模型")}</span>
              <MultiSelect
                label={t("全部模型")}
                options={options.models}
                selected={filter.models}
                disabled={disabled}
                renderIcon={(model) => <VendorIcon name={model} size={14} />}
                onChange={(models) => onDimensionChange("model", models)}
              />
            </div>
            <div className="dim-filter-row">
              <span className="dim-filter-label">{t("接口")}</span>
              <MultiSelect
                label={t("全部接口")}
                options={options.providers}
                selected={filter.providers}
                disabled={disabled}
                renderLabel={(name) => t("{v0}（{v1}）", { v0: name, v1: providerChannel(name) })}
                onChange={(providers) => onDimensionChange("provider", providers)}
              />
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}
