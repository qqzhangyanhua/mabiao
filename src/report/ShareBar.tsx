import { formatSourceSharePct, type PosterSourceSlice } from "./posterTypes";
import { t } from "../i18n/index";

export function ShareBar({ sources }: { sources: PosterSourceSlice[] }) {
  return (
    <div>
      <div className="rp-share" role="img" aria-label={t("来源占比")}>
        {sources
          .filter((source) => source.pct > 0)
          .map((source) => (
            <span
              key={t(source.label)}
              className="rp-share-seg"
              style={{ width: `${source.pct}%`, background: source.color }}
            />
          ))}
      </div>
      <ul className="rp-share-legend">
        {sources.map((source) => (
          <li key={t(source.label)}>
            <i className="rp-swatch" style={{ background: source.color }} />
            {t(source.label)} {formatSourceSharePct(source.pct)}
          </li>
        ))}
      </ul>
    </div>
  );
}
