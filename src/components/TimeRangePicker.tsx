import { useState, type FormEvent } from "react";
import { Icon } from "../icons";
import { useAnchoredPanel } from "../hooks/useAnchoredPanel";
import { useDismissible } from "../hooks/useDismissible";
import { t } from "../i18n/index";
import {
  MAX_ROLLING_HOURS,
  RANGE_PRESET_OPTIONS,
  customRangeFilter,
  formatRangeLabel,
  parseRollingHoursPreset,
  rollingHoursPreset,
} from "../lib/format";
import {
  MAX_PINNED_RANGES,
  QUICK_ROLLING_HOUR_OPTIONS,
  createPinnedPreset,
  isPinnedRangeActive,
  isRangePinned,
  pinnedRangeLabel,
  type PinnedRangeItem,
} from "../lib/pinnedRanges";
import type { Filter } from "../types";
import { Button } from "./ui/Button";

function parsePositiveHours(raw: string): number | null {
  const trimmed = raw.trim();
  if (!/^\d+$/.test(trimmed)) {
    return null;
  }
  const value = Number(trimmed);
  if (!Number.isSafeInteger(value) || value < 1 || value > MAX_ROLLING_HOURS) {
    return null;
  }
  return value;
}

export function TimeRangePicker({
  filter,
  preset,
  customOpen,
  disabled,
  pinnedRanges,
  onSelectPreset,
  onTogglePin,
}: {
  filter: Filter;
  preset: string;
  customOpen: boolean;
  disabled: boolean;
  pinnedRanges: readonly PinnedRangeItem[];
  onSelectPreset: (preset: string) => void;
  onTogglePin?: (item: PinnedRangeItem) => void;
}) {
  const { open, setOpen, rootRef } = useDismissible();
  const panelStyle = useAnchoredPanel(open, rootRef, "right", 300);
  const activeRollingHours = parseRollingHoursPreset(preset);
  const [hoursInput, setHoursInput] = useState(
    activeRollingHours !== null ? String(activeRollingHours) : "24",
  );

  const displayLabel = customOpen ? t("自定义区间") : formatRangeLabel(filter, preset);
  const parsedHours = parsePositiveHours(hoursInput);
  const customHoursPreset = parsedHours !== null ? rollingHoursPreset(parsedHours) : null;
  const customHoursItem = customHoursPreset ? createPinnedPreset(customHoursPreset) : null;
  const customHoursPinned =
    customHoursItem != null && isRangePinned(pinnedRanges, customHoursItem.id);
  const atPinLimit = pinnedRanges.length >= MAX_PINNED_RANGES;

  function handleToggleOpen() {
    const next = !open;
    if (next && activeRollingHours !== null) {
      setHoursInput(String(activeRollingHours));
    }
    setOpen(next);
  }

  function handleApplyRolling(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!customHoursPreset) {
      return;
    }
    onSelectPreset(customHoursPreset);
    setOpen(false);
  }

  return (
    <div className="select time-range-picker" ref={rootRef}>
      <button
        type="button"
        className="chip-field select-trigger"
        disabled={disabled}
        onClick={handleToggleOpen}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-label={t("{label}：{value}", { label: t("时间范围"), value: displayLabel })}
      >
        <Icon name="calendar" size={14} />
        <span className="chip-range">{displayLabel}</span>
        <Icon name="chevron" size={12} className={open ? "select-caret open" : "select-caret"} />
      </button>
      {open ? (
        <div
          className="select-panel time-range-panel"
          role="dialog"
          aria-label={t("时间范围")}
          style={panelStyle}
        >
          <div className="time-range-options" role="listbox" aria-label={t("时间范围")}>
            {RANGE_PRESET_OPTIONS.map((option) => {
              const active = (customOpen ? "custom" : preset) === option.value;
              const optionLabel = t(option.label);
              const pinItem =
                option.value !== "custom" ? createPinnedPreset(option.value) : null;
              const pinned = pinItem != null && isRangePinned(pinnedRanges, pinItem.id);
              return (
                <div className="time-range-option-row" key={option.value}>
                  <button
                    type="button"
                    role="option"
                    aria-selected={active}
                    className={active ? "select-option active" : "select-option"}
                    onClick={() => {
                      onSelectPreset(option.value);
                      setOpen(false);
                    }}
                  >
                    <span>{optionLabel}</span>
                    {active ? <Icon name="check" size={13} /> : null}
                  </button>
                  {pinItem && onTogglePin ? (
                    <button
                      type="button"
                      className={pinned ? "range-pin-btn is-pinned" : "range-pin-btn"}
                      disabled={disabled || (!pinned && atPinLimit)}
                      aria-pressed={pinned}
                      aria-label={
                        pinned
                          ? t("取消固定 {v0}", { v0: optionLabel })
                          : t("固定到快捷栏 {v0}", { v0: optionLabel })
                      }
                      title={
                        pinned
                          ? t("取消固定")
                          : atPinLimit
                            ? t("最多固定 {v0} 个时间预设", { v0: MAX_PINNED_RANGES })
                            : t("固定到顶部快捷栏")
                      }
                      onClick={() => onTogglePin(pinItem)}
                    >
                      <Icon name="pin" size={12} />
                    </button>
                  ) : null}
                </div>
              );
            })}
          </div>
          <div className="time-range-rolling">
            <div className="time-range-rolling-head">
              <span>{t("滚动小时窗口")}</span>
              <code>last:Nh</code>
            </div>
            <div className="time-range-rolling-quick">
              {QUICK_ROLLING_HOUR_OPTIONS.map((hours) => {
                const value = rollingHoursPreset(hours);
                const active = preset === value;
                return (
                  <button
                    key={hours}
                    type="button"
                    className={active ? "rolling-hour-chip is-active" : "rolling-hour-chip"}
                    disabled={disabled}
                    aria-pressed={active}
                    aria-label={t("最近 {v0} 小时", { v0: hours })}
                    onClick={() => {
                      onSelectPreset(value);
                      setOpen(false);
                    }}
                  >
                    {hours}h
                  </button>
                );
              })}
            </div>
            <form className="time-range-rolling-form" onSubmit={handleApplyRolling}>
              <span className="time-range-rolling-prefix">{t("最近")}</span>
              <input
                className="time-range-rolling-input"
                type="number"
                min={1}
                max={MAX_ROLLING_HOURS}
                step={1}
                inputMode="numeric"
                value={hoursInput}
                disabled={disabled}
                aria-label={t("自定义滚动小时数")}
                placeholder="24"
                onChange={(event) => setHoursInput(event.target.value)}
              />
              <span className="time-range-rolling-suffix">{t("小时")}</span>
              <Button variant="accent" size="sm" type="submit" disabled={disabled || parsedHours === null}>
                {t("应用")}
              </Button>
              {onTogglePin ? (
                <button
                  type="button"
                  className={customHoursPinned ? "range-pin-btn is-pinned" : "range-pin-btn"}
                  disabled={
                    disabled || customHoursItem == null || (!customHoursPinned && atPinLimit)
                  }
                  aria-pressed={customHoursPinned}
                  aria-label={
                    customHoursPinned ? t("取消固定滚动小时") : t("固定滚动小时到快捷栏")
                  }
                  title={customHoursPinned ? t("取消固定") : t("固定到顶部快捷栏")}
                  onClick={() => {
                    if (customHoursItem) {
                      onTogglePin(customHoursItem);
                    }
                  }}
                >
                  <Icon name="pin" size={12} />
                </button>
              ) : null}
            </form>
          </div>
        </div>
      ) : null}
    </div>
  );
}

export function PinnedRangeBar({
  pinnedRanges,
  preset,
  filter,
  lentRangeActive,
  disabled,
  onSelectPreset,
  onUnpin,
}: {
  pinnedRanges: readonly PinnedRangeItem[];
  preset: string;
  filter: Filter;
  lentRangeActive: boolean;
  disabled: boolean;
  onSelectPreset: (preset: string, range?: { from: string | null; to: string | null }) => void;
  onUnpin?: (id: string) => void;
}) {
  if (pinnedRanges.length === 0) {
    return null;
  }
  return (
    <div className="pinned-range-bar" role="group" aria-label={t("已固定时间预设")}>
      {pinnedRanges.map((item) => {
        const label = pinnedRangeLabel(item);
        const active = !lentRangeActive && isPinnedRangeActive(item, preset, filter);
        return (
          <span
            key={item.id}
            className={active ? "pinned-range-group is-active" : "pinned-range-group"}
          >
            <button
              type="button"
              className="pinned-range-pill"
              disabled={disabled}
              aria-pressed={active}
              onClick={() => {
                if (item.kind === "custom") {
                  onSelectPreset("custom", customRangeFilter(item.from, item.to));
                } else {
                  onSelectPreset(item.preset);
                }
              }}
            >
              {label}
            </button>
            {onUnpin ? (
              <button
                type="button"
                className="pinned-range-unpin"
                disabled={disabled}
                aria-label={t("取消固定 {v0}", { v0: label })}
                title={t("取消固定")}
                onClick={() => onUnpin(item.id)}
              >
                <Icon name="close" size={10} />
              </button>
            ) : null}
          </span>
        );
      })}
    </div>
  );
}
