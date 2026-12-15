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
    <div className="report-dialog-styles">
      <div className="report-dialog-styles-head">
        <span className="report-dialog-styles-kicker">{t("卡片皮肤")}</span>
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
              className={active ? "report-wrapped-skin is-active" : "report-wrapped-skin"}
              disabled={disabled}
              onClick={() => onSelect(skin.id)}
            >
              <span
                className="report-wrapped-skin-swatch"
                aria-hidden="true"
                style={{
                  background: skin.swatch.background,
                  boxShadow: `inset 0 0 0 2px ${skin.swatch.accent}`,
                }}
              />
              <span className="report-wrapped-skin-name">{t(skin.label)}</span>
            </button>
          );
        })}
      </div>
    </div>
  );
}
