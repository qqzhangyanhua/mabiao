import { Icon } from "../icons";
import { t } from "../i18n/index";
import {
  resolveWrappedSkin,
  WRAPPED_SKINS,
  type WrappedSkinId,
} from "../report/wrapped/skinRegistry";

export function WrappedSkinPicker({
  selectedSkinId,
  disabled,
  onSelect,
}: {
  selectedSkinId: WrappedSkinId;
  disabled: boolean;
  onSelect: (skinId: WrappedSkinId) => void;
}) {
  const selectedLabel = t(resolveWrappedSkin(selectedSkinId).label);
  return (
    <section className="report-inspector-section report-dialog-styles">
      <div className="report-section-head">
        <span className="report-section-title">
          <Icon name="palette" size={12} />
          <span>{t("卡片皮肤")}</span>
        </span>
        <span className="report-dialog-styles-current">{selectedLabel}</span>
      </div>
      <div className="report-wrapped-skin-grid" role="radiogroup" aria-label={t("卡片皮肤")}>
        {WRAPPED_SKINS.map((skin) => {
          const active = skin.id === selectedSkinId;
          return (
            <button
              key={skin.id}
              type="button"
              role="radio"
              aria-checked={active}
              aria-label={t(skin.label)}
              title={t(skin.label)}
              data-skin-preview={skin.id}
              className={active ? "report-wrapped-skin is-active" : "report-wrapped-skin"}
              disabled={disabled}
              onClick={() => onSelect(skin.id)}
            >
              <span
                className="report-wrapped-skin-thumb"
                aria-hidden="true"
                style={{
                  background: skin.swatch.background,
                }}
              >
                <span
                  className="report-wrapped-skin-glow"
                  style={{ background: skin.swatch.accent }}
                />
                <span
                  className="report-wrapped-skin-pill"
                  style={{ background: skin.swatch.accent }}
                />
                <span className="report-wrapped-skin-bars">
                  <span
                    className="report-wrapped-skin-bar is-lg"
                    style={{ background: skin.swatch.accent }}
                  />
                  <span className="report-wrapped-skin-bar is-sm" />
                </span>
              </span>
              <span className="report-wrapped-skin-foot">
                <span className="report-wrapped-skin-name">{t(skin.label)}</span>
                {active ? (
                  <span className="report-wrapped-skin-check" aria-hidden="true">
                    <Icon name="check" size={10} />
                  </span>
                ) : null}
              </span>
            </button>
          );
        })}
      </div>
    </section>
  );
}
