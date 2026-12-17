import { Icon } from "../icons";
import {
  REPORT_POSTER_STYLES,
  resolveReportPosterStyle,
  type ReportPosterStyleId,
} from "../report/posterStyleRegistry";
import { t } from "../i18n/index";

export function SharePosterStyles({
  selectedStyleId,
  disabled,
  onSelect,
}: {
  selectedStyleId: ReportPosterStyleId;
  disabled: boolean;
  onSelect: (styleId: ReportPosterStyleId) => void;
}) {
  const selectedLabel = t(resolveReportPosterStyle(selectedStyleId).label);
  return (
    <section className="report-inspector-section report-dialog-styles">
      <div className="report-section-head">
        <span className="report-section-title">
          <Icon name="palette" size={12} />
          <span>{t("风格")}</span>
        </span>
        <span className="report-dialog-styles-current">{selectedLabel}</span>
      </div>
      <div className="report-dialog-style-grid" role="radiogroup" aria-label={t("周报风格")}>
        {REPORT_POSTER_STYLES.map((style) => {
          const active = style.id === selectedStyleId;
          return (
            <button
              key={style.id}
              type="button"
              role="radio"
              aria-checked={active}
              aria-label={t(style.label)}
              title={t(style.label)}
              data-style-preview={style.id}
              className={active ? "report-dialog-style is-active" : "report-dialog-style"}
              disabled={disabled}
              onClick={() => onSelect(style.id)}
            >
              <span
                className="report-dialog-style-swatch"
                aria-hidden="true"
                style={{
                  background: style.swatch.background,
                }}
              >
                <span
                  className="report-dialog-style-accent"
                  style={{ background: style.swatch.accent }}
                />
                <span className="report-dialog-style-lines" />
              </span>
              <span className="report-dialog-style-name">{t(style.label)}</span>
            </button>
          );
        })}
      </div>
    </section>
  );
}
