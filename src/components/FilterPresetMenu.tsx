import { useState, type FormEvent } from "react";
import { Icon } from "../icons";
import { useAnchoredPanel } from "../hooks/useAnchoredPanel";
import { useDismissible } from "../hooks/useDismissible";
import {
  MAX_FILTER_PRESETS,
  describeFilterPreset,
  findMatchingFilterPreset,
  type FilterPreset,
  type SaveFilterPresetFailureReason,
  type SaveFilterPresetInput,
  type SaveFilterPresetResult,
} from "../lib/filterPresets";
import type { Filter } from "../types";
import { Button } from "./ui/Button";

function failureMessage(reason: SaveFilterPresetFailureReason | undefined): string {
  switch (reason) {
    case "invalid_custom_range":
      return "请先应用有效的自定义起止日期";
    case "limit_reached":
      return `已达 ${MAX_FILTER_PRESETS} 条上限，请先删除或同名覆盖`;
    case "invalid_preset":
      return "当前时间范围暂不支持保存";
    case "empty_name":
    default:
      return "请输入筛选预设名称";
  }
}

export function FilterPresetMenu({
  presets,
  currentPreset,
  currentFilter,
  disabled = false,
  onApply,
  onSave,
  onDelete,
}: {
  presets: readonly FilterPreset[];
  currentPreset: string;
  currentFilter: Filter;
  disabled?: boolean;
  onApply: (item: FilterPreset) => void;
  onSave: (input: SaveFilterPresetInput) => SaveFilterPresetResult;
  onDelete: (id: string) => void;
}) {
  const { open, setOpen, rootRef } = useDismissible();
  const panelStyle = useAnchoredPanel(open, rootRef, "right", 320);
  const [name, setName] = useState("");
  const [error, setError] = useState<string | null>(null);

  const matched = findMatchingFilterPreset(presets, currentPreset, currentFilter);
  const trimmedName = name.trim();
  const willOverwrite =
    trimmedName.length > 0 && presets.some((item) => item.name.trim() === trimmedName);
  const atLimit = presets.length >= MAX_FILTER_PRESETS;
  const canSubmit = !disabled && trimmedName.length > 0 && (!atLimit || willOverwrite);

  function toggleOpen() {
    setError(null);
    setOpen((value) => !value);
  }

  function handleSave(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const result = onSave({
      name,
      preset: currentPreset,
      filter: currentFilter,
    });
    if (!result.saved) {
      setError(failureMessage(result.reason));
      return;
    }
    setName("");
    setError(null);
  }

  const triggerLabel = matched ? matched.name : "筛选预设";
  const triggerAriaLabel = matched ? `筛选预设：${matched.name}` : "筛选预设";

  return (
    <div className="filter-preset-menu" ref={rootRef}>
      <button
        type="button"
        className={
          matched
            ? "chip-field filter-preset-trigger is-active"
            : "chip-field filter-preset-trigger"
        }
        disabled={disabled}
        onClick={toggleOpen}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-label={triggerAriaLabel}
        data-active={matched ? "true" : "false"}
        title={matched ? `当前筛选预设：${matched.name}` : "保存或切换筛选预设"}
      >
        <Icon name="bookmark" size={14} />
        <span className="chip-range">{triggerLabel}</span>
        <Icon name="chevron" size={12} className={open ? "select-caret open" : "select-caret"} />
      </button>
      {open ? (
        <div className="filter-preset-panel" role="dialog" aria-label="筛选预设" style={panelStyle}>
          <div className="filter-preset-head">
            <span className="filter-preset-title">筛选预设</span>
            <span className="filter-preset-count">
              {presets.length}/{MAX_FILTER_PRESETS}
            </span>
          </div>
          <div className="filter-preset-list">
            {presets.length === 0 ? (
              <div className="filter-preset-empty">暂无已保存预设</div>
            ) : (
              presets.map((item) => {
                const isActive = matched?.id === item.id;
                return (
                  <div className="filter-preset-row" key={item.id}>
                    <button
                      type="button"
                      className={isActive ? "filter-preset-item active" : "filter-preset-item"}
                      disabled={disabled}
                      aria-current={isActive ? "true" : undefined}
                      onClick={() => {
                        onApply(item);
                        setOpen(false);
                      }}
                    >
                      <span className="filter-preset-item-head">
                        <span className="filter-preset-item-name">{item.name}</span>
                        {isActive ? <Icon name="check" size={13} /> : null}
                      </span>
                      <span className="filter-preset-item-meta">{describeFilterPreset(item)}</span>
                    </button>
                    <button
                      type="button"
                      className="filter-preset-delete"
                      disabled={disabled}
                      aria-label={`删除预设 ${item.name}`}
                      title="删除预设"
                      onClick={() => {
                        onDelete(item.id);
                        setError(null);
                      }}
                    >
                      <Icon name="trash" size={13} />
                    </button>
                  </div>
                );
              })
            )}
          </div>
          <div className="filter-preset-save">
            <form className="filter-preset-form" onSubmit={handleSave}>
              <input
                className="filter-preset-input"
                type="text"
                placeholder="为当前筛选命名…"
                aria-label="筛选预设名称"
                value={name}
                disabled={disabled}
                onChange={(event) => {
                  setName(event.target.value);
                  setError(null);
                }}
              />
              <Button variant="accent" size="sm" type="submit" disabled={!canSubmit}>
                {willOverwrite ? "覆盖" : "保存"}
              </Button>
            </form>
            {error ? (
              <div className="filter-preset-feedback is-error" role="alert">
                {error}
              </div>
            ) : willOverwrite ? (
              <div className="filter-preset-feedback">将覆盖同名预设</div>
            ) : atLimit ? (
              <div className="filter-preset-feedback">
                已达 {MAX_FILTER_PRESETS} 条上限，可同名覆盖或先删除
              </div>
            ) : null}
          </div>
        </div>
      ) : null}
    </div>
  );
}
