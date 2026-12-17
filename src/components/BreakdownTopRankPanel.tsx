import { openDimensionColor } from "../lib/chartColors";
import { canExpandProjectSessions } from "../lib/filterChips";
import { formatTokens } from "../lib/format";
import { canInlinePriceModel, type InlinePriceTarget } from "../lib/inlinePrice";
import { displayedTokens } from "../lib/tokenDisplayBasis";
import type { NamedAmount } from "../types";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";
import { ModelLabel } from "./VendorIcon";
import { t } from "../i18n/index";

export function BreakdownTopRankPanel({
  mode,
  top,
  maxTotal,
  showVendorBadge,
  label,
  selectedName,
  onSelectRow,
  onFilterItem,
  onSetPrice,
}: {
  mode: "model" | "project";
  top: NamedAmount[];
  maxTotal: number;
  showVendorBadge: boolean;
  label: (row: NamedAmount) => string;
  selectedName?: string | null;
  onSelectRow?: (name: string) => void;
  onFilterItem?: (name: string, origin: "chart" | "rank") => void;
  onSetPrice?: (target: InlinePriceTarget) => void;
}) {
  const basis = useTokenDisplayBasis();
  if (top.length === 0) {
    return null;
  }
  const isModelView = mode === "model";
  const hasInlinePrice =
    isModelView && onSetPrice != null && top.some((row) => canInlinePriceModel(row.name));
  return (
    <div className="panel breakdown-rank-panel">
      <div className="panel-head">
        <h2>Top {top.length}</h2>
        <span className="muted">{t("按 Token 用量排序")}</span>
      </div>
      <ol className={hasInlinePrice ? "rank-list has-price-action" : "rank-list"}>
        {top.map((row, index) => {
          const shownTokens = displayedTokens(row, basis);
          const canFilter =
            onFilterItem != null && (isModelView || canExpandProjectSessions(row.name));
          const selected = selectedName === row.name;
          const display = showVendorBadge ? (
            <ModelLabel name={row.name} fallback={label(row)} />
          ) : (
            label(row)
          );
          return (
            <li key={row.name}>
              <span className="rank">{index + 1}</span>
              {canFilter ? (
                <button
                  type="button"
                  className={selected ? "rank-name rank-link is-selected" : "rank-name rank-link"}
                  title={t("临时筛选 {v0}", { v0: label(row) })}
                  onClick={() => onFilterItem(row.name, "rank")}
                >
                  {display}
                </button>
              ) : onSelectRow ? (
                <button
                  type="button"
                  className={selected ? "rank-name rank-link is-selected" : "rank-name rank-link"}
                  onClick={() => onSelectRow(row.name)}
                >
                  {display}
                </button>
              ) : (
                <span className="rank-name" title={row.name}>
                  {display}
                </span>
              )}
              <span className="rank-bar">
                <i
                  style={{
                    width: `${(shownTokens / maxTotal) * 100}%`,
                    background: openDimensionColor(mode, row.name),
                  }}
                />
              </span>
              <span className="rank-val">{formatTokens(shownTokens)}</span>
              {isModelView && onSetPrice && canInlinePriceModel(row.name) ? (
                <button
                  type="button"
                  className={row.unpriced ? "inline-price-btn is-unpriced" : "inline-price-btn"}
                  onClick={() => onSetPrice({ model: row.name })}
                >
                  {t("设置单价…")}
                </button>
              ) : null}
            </li>
          );
        })}
      </ol>
    </div>
  );
}
