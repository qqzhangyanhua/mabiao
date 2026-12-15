import { Icon } from "../icons";
import { t } from "../i18n/index";
import type { FilterChip } from "../lib/filterChips";
import { projectLabel, providerChannel, sourceLabel } from "../lib/format";
import type { AnnotatedFilterChip } from "../lib/lentFilters";
import { SourceIcon } from "./SourceIcon";
import { Button } from "./ui/Button";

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

export function FilterChipsBar({
  chips,
  hasLent,
  lentRangeText,
  disabled,
  onRemoveChip,
  onClearLentRange,
  onClearLentFilters,
  onClearDimensions,
}: {
  chips: readonly AnnotatedFilterChip[];
  hasLent: boolean;
  lentRangeText: string | null;
  disabled: boolean;
  onRemoveChip: (chip: FilterChip, lent: boolean) => void;
  onClearLentRange?: () => void;
  onClearLentFilters?: () => void;
  onClearDimensions: () => void;
}) {
  if (chips.length === 0 && !hasLent) {
    return null;
  }

  return (
    <div className="filter-chips" aria-label={t("已选筛选")}>
      {hasLent ? (
        <span
          className="lent-filter-badge"
          role="status"
          title={t("离开当前视图后自动清除；顶部下拉栏所选条件跨视图持久保留")}
        >
          <Icon name="filter" size={11} />
          <span>{t("临时借用筛选")}</span>
        </span>
      ) : null}
      {lentRangeText ? (
        <button
          type="button"
          className="filter-chip is-lent"
          data-lent="true"
          disabled={disabled}
          title={t("临时借用时间范围（离开当前视图自动清除），点此移除")}
          onClick={() => onClearLentRange?.()}
        >
          <span className="filter-chip-tag">{t("临时")}</span>
          <Icon name="calendar" size={12} />
          <span>{lentRangeText}</span>
          <Icon name="close" size={11} />
        </button>
      ) : null}
      {chips.map((chip) => {
        const plainChip: FilterChip = { id: chip.id, kind: chip.kind, value: chip.value };
        return (
          <button
            key={chip.id}
            type="button"
            className={chip.lent ? "filter-chip is-lent" : "filter-chip"}
            data-lent={chip.lent ? "true" : "false"}
            disabled={disabled}
            title={
              chip.lent
                ? t("临时借用筛选（离开当前视图自动清除），移除 {v0}", { v0: chipLabel(chip) })
                : t("移除 {v0}", { v0: chipLabel(chip) })
            }
            onClick={() => onRemoveChip(plainChip, chip.lent)}
          >
            {chip.lent ? <span className="filter-chip-tag">{t("临时")}</span> : null}
            {chip.kind === "source" ? <SourceIcon source={chip.value} size={14} /> : null}
            <span>{chipLabel(chip)}</span>
            <Icon name="close" size={11} />
          </button>
        );
      })}
      {hasLent && onClearLentFilters ? (
        <Button
          variant="text"
          className="lent-filter-clear"
          disabled={disabled}
          onClick={onClearLentFilters}
        >
          {t("清除临时筛选")}
        </Button>
      ) : null}
      {chips.length > 0 ? (
        <Button variant="text" disabled={disabled} onClick={onClearDimensions}>
          {t("清空筛选")}
        </Button>
      ) : null}
    </div>
  );
}
