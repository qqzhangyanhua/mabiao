import { Icon } from "../icons";
import {
  clampCustomRange,
  customPickerBounds,
  periodSelectionFromDate,
  periodStartFromOffset,
  todayDateValue,
} from "../lib/reportPeriod";
import type { ReportPeriodKind } from "../types";
import { Button } from "./ui/Button";
import { DatePicker } from "./ui/DatePicker";
import { Segmented } from "./ui/Segmented";
import { t } from "../i18n/index";

export type ReportPeriodQuery = {
  kind: ReportPeriodKind;
  offset: number;
  includeCurrent: boolean;
  customFrom: string;
  customTo: string;
};

const PERIOD_KIND_OPTIONS = [
  { value: "week", label: "周报" },
  { value: "month", label: "月报" },
  { value: "year", label: "年报" },
  { value: "custom", label: "区间" },
] as const;

const CURRENT_TOGGLE_LABEL: Record<Exclude<ReportPeriodKind, "custom">, string> = {
  week: "本周至今",
  month: "本月至今",
  year: "今年至今",
};

const NAV_ARIA: Record<
  Exclude<ReportPeriodKind, "custom">,
  { prev: string; picker: string; next: string }
> = {
  week: { prev: "更早一周", picker: "选择周报日期", next: "更近一周" },
  month: { prev: "更早一月", picker: "选择月报日期", next: "更近一月" },
  year: { prev: "更早一年", picker: "选择年报日期", next: "更近一年" },
};

export function ReportPeriodControls({
  query,
  effectiveOffset,
  effectiveIncludeCurrent,
  help,
  disabled,
  onKindChange,
  onQueryChange,
}: {
  query: ReportPeriodQuery;
  effectiveOffset: number;
  effectiveIncludeCurrent: boolean;
  help: string;
  disabled: boolean;
  onKindChange: (kind: ReportPeriodKind) => void;
  onQueryChange: (updater: (prev: ReportPeriodQuery) => ReportPeriodQuery) => void;
}) {
  const customBounds = customPickerBounds(query.customFrom, query.customTo);

  return (
    <section className="report-inspector-section report-dialog-period" title={help}>
      <div className="report-section-head">
        <span className="report-section-title">
          <Icon name="calendar" size={12} />
          <span>{t("周期范围")}</span>
        </span>
      </div>
      <div className="report-dialog-kind">
        <Segmented
          value={query.kind}
          options={PERIOD_KIND_OPTIONS}
          disabled={disabled}
          ariaLabel={t("报告周期")}
          onChange={onKindChange}
        />
      </div>
      {query.kind === "custom" ? (
        <div className="report-dialog-custom-range">
          <DatePicker
            ariaLabel={t("区间起始日")}
            value={query.customFrom}
            min={customBounds.fromMin}
            max={customBounds.fromMax}
            disabled={disabled}
            onChange={(day) => {
              const nextRange = clampCustomRange(day, query.customTo, new Date(), "from");
              onQueryChange((prev) => ({
                ...prev,
                customFrom: nextRange.from,
                customTo: nextRange.to,
              }));
            }}
          />
          <span>{t("至")}</span>
          <DatePicker
            ariaLabel={t("区间结束日")}
            value={query.customTo}
            min={customBounds.toMin}
            max={customBounds.toMax}
            disabled={disabled}
            onChange={(day) => {
              const nextRange = clampCustomRange(query.customFrom, day, new Date(), "to");
              onQueryChange((prev) => ({
                ...prev,
                customFrom: nextRange.from,
                customTo: nextRange.to,
              }));
            }}
          />
        </div>
      ) : (
        <NaturalPeriodControls
          kind={query.kind}
          effectiveOffset={effectiveOffset}
          effectiveIncludeCurrent={effectiveIncludeCurrent}
          disabled={disabled}
          onQueryChange={onQueryChange}
        />
      )}
      <p className="report-dialog-help">{help}</p>
    </section>
  );
}

function NaturalPeriodControls({
  kind,
  effectiveOffset,
  effectiveIncludeCurrent,
  disabled,
  onQueryChange,
}: {
  kind: Exclude<ReportPeriodKind, "custom">;
  effectiveOffset: number;
  effectiveIncludeCurrent: boolean;
  disabled: boolean;
  onQueryChange: (updater: (prev: ReportPeriodQuery) => ReportPeriodQuery) => void;
}) {
  const aria = NAV_ARIA[kind];
  return (
    <>
      <div className="report-dialog-period-nav">
        <Button
          variant="icon"
          aria-label={t(aria.prev)}
          onClick={() =>
            onQueryChange((prev) => ({
              ...prev,
              offset: effectiveIncludeCurrent ? 0 : effectiveOffset + 1,
              includeCurrent: false,
            }))
          }
          disabled={disabled}
        >
          <Icon name="chevron" size={13} />
        </Button>
        <DatePicker
          ariaLabel={t(aria.picker)}
          value={periodStartFromOffset(kind, effectiveOffset, new Date(), effectiveIncludeCurrent)}
          max={todayDateValue()}
          disabled={disabled}
          onChange={(day) => {
            const selection = periodSelectionFromDate(kind, day);
            onQueryChange((prev) => ({ ...prev, ...selection }));
          }}
        />
        <Button
          variant="icon"
          aria-label={t(aria.next)}
          onClick={() =>
            onQueryChange((prev) =>
              effectiveOffset === 0
                ? { ...prev, offset: 0, includeCurrent: true }
                : { ...prev, offset: effectiveOffset - 1, includeCurrent: false },
            )
          }
          disabled={disabled || effectiveIncludeCurrent}
        >
          <Icon name="chevron" size={13} className="flip" />
        </Button>
      </div>
      <button
        type="button"
        className={
          effectiveIncludeCurrent ? "report-current-toggle is-active" : "report-current-toggle"
        }
        aria-pressed={effectiveIncludeCurrent}
        disabled={disabled}
        onClick={() =>
          onQueryChange((prev) =>
            effectiveIncludeCurrent
              ? { ...prev, offset: 0, includeCurrent: false }
              : { ...prev, offset: 0, includeCurrent: true },
          )
        }
      >
        <span className="report-current-dot" aria-hidden="true" />
        <span>{t(CURRENT_TOGGLE_LABEL[kind])}</span>
      </button>
    </>
  );
}
