import { Icon } from "../icons";
import { t } from "../i18n/index";
import { wrappedCardLabel, type WrappedViewModel } from "../lib/wrappedCopy";
import { compactLongExcluded, isSameCardExclusion } from "../lib/wrappedLongSections";
import type { ReportCardId } from "../types";

type ReportLongToolbarProps = {
  data: WrappedViewModel;
  excluded: readonly ReportCardId[];
  disabled: boolean;
  onChangeExcluded: (next: ReportCardId[]) => void;
};

export function ReportLongToolbar({
  data,
  excluded,
  disabled,
  onChangeExcluded,
}: ReportLongToolbarProps) {
  const allCards = data.enabledCards;
  const optionalCards = allCards.filter((id) => id !== "cover");
  if (optionalCards.length === 0) {
    return null;
  }
  const excludedSet = new Set(excluded);
  const compactExcluded = compactLongExcluded(allCards);
  const isAllPreset = isSameCardExclusion(allCards, excluded, []);
  const isCompactPreset =
    compactExcluded.length > 0 && isSameCardExclusion(allCards, excluded, compactExcluded);
  const visibleCount = 1 + optionalCards.filter((id) => !excludedSet.has(id)).length;

  function toggleCard(id: ReportCardId) {
    if (excludedSet.has(id)) {
      onChangeExcluded(excluded.filter((item) => item !== id));
    } else {
      onChangeExcluded([...excluded, id]);
    }
  }

  return (
    <div className="report-long-toolbar" data-long-toolbar="true">
      <div className="report-long-toolbar-row">
        <div className="report-long-presets" role="group" aria-label={t("长图板块预设")}>
          <span className="report-long-toolbar-icon" aria-hidden="true">
            <Icon name="layers" size={13} />
          </span>
          <button
            type="button"
            className={isAllPreset ? "report-long-preset is-active" : "report-long-preset"}
            aria-pressed={isAllPreset}
            disabled={disabled}
            onClick={() => onChangeExcluded([])}
          >
            {t("全部板块")}
          </button>
          {compactExcluded.length > 0 ? (
            <button
              type="button"
              className={isCompactPreset ? "report-long-preset is-active" : "report-long-preset"}
              aria-pressed={isCompactPreset}
              disabled={disabled}
              onClick={() => onChangeExcluded(compactExcluded)}
            >
              {t("精简分享")}
            </button>
          ) : null}
        </div>
        <span className="report-gallery-count">
          {t("已选 {selected} / {total} 板块", {
            selected: visibleCount,
            total: allCards.length,
          })}
        </span>
      </div>
      <div className="report-long-chips" role="group" aria-label={t("选择长图板块")}>
        {optionalCards.map((id) => {
          const active = !excludedSet.has(id);
          return (
            <button
              key={id}
              type="button"
              className={active ? "report-long-chip is-active" : "report-long-chip"}
              aria-pressed={active}
              data-long-section-toggle={id}
              disabled={disabled}
              onClick={() => toggleCard(id)}
            >
              <span className="report-long-chip-dot" aria-hidden="true" />
              <span>{wrappedCardLabel(id, data)}</span>
            </button>
          );
        })}
      </div>
    </div>
  );
}
