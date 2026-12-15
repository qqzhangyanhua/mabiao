import type { ReactNode } from "react";
import { Icon } from "../icons";
import { t } from "../i18n/index";

/** 环图图例中可展开的「其他（N 项）」折叠组；保证展开后子项具备完整无障碍列表语义。 */
export function DonutOtherLegend({
  color,
  count,
  open,
  value,
  extra,
  expandLabel,
  collapseLabel,
  onToggle,
  children,
}: {
  color: string;
  count: number;
  open: boolean;
  value: string;
  extra?: string;
  expandLabel: string;
  collapseLabel: string;
  onToggle: () => void;
  children: ReactNode;
}) {
  return (
    <div className="legend-other-group">
      <button
        type="button"
        className="legend-row has-icon is-clickable"
        aria-expanded={open}
        aria-label={open ? collapseLabel : expandLabel}
        onClick={onToggle}
      >
        <i style={{ background: color }} />
        <Icon name="chevron" size={12} className={open ? "tail-caret is-open" : "tail-caret"} />
        <span className="legend-label">{t("其他（{v0} 项）", { v0: count })}</span>
        <span className="legend-nums">
          <strong>{value}</strong>
          {extra ? <em>{extra}</em> : null}
        </span>
      </button>
      {open ? (
        <div className="legend-other-sublist" role="list">
          {children}
        </div>
      ) : null}
    </div>
  );
}
